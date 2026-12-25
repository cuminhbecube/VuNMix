use crate::{obs, transport, updates};
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant},
};
use vunmix_core::{automation::*, config::*, mixer::*};
use vunmix_windows::{
    audio::Mixer,
    device::Port,
    host,
    media::{self, Track},
};

pub enum Audio {
    Apply(Action, Option<u64>),
    Profile(String),
    Next,
    Capture(String),
    Reload,
    Refresh,
}
pub enum Device {
    Reconnect,
    Settings,
    QueryTheme,
    Led(u64, Vec<u8>),
    Flash(updates::Image),
}
#[derive(Default, Clone)]
pub struct Data {
    pub cfg: Config,
    pub profiles: Value,
    pub rules: Value,
    pub rows: Vec<Row>,
    pub track: Track,
    pub stats: Vec<u8>,
    pub mode: u8,
    pub selected: Option<String>,
    pub second: Option<String>,
    pub fw: Option<[u32; 3]>,
    pub port: Option<Port>,
    pub link: String,
    pub theme: String,
    pub theme_id: Option<u8>,
    pub notice: String,
    pub obs: obs::Status,
    pub update: updates::State,
    pub weather: String,
    pub ports: Vec<String>,
    pub audio_error: String,
    pub routing_error: String,
    pub recovery_warning: String,
    pub serial_stats: String,
}
#[derive(Clone)]
pub struct Bus {
    state: Arc<Mutex<Data>>,
    stop: Arc<AtomicBool>,
    pub generation: Arc<AtomicU64>,
    pub selection: Arc<AtomicU64>,
    pub store: Store,
    pub audio: Sender<Audio>,
    pub device: Sender<Device>,
    pub media: Sender<u8>,
    pub obs: Sender<String>,
}
impl Bus {
    pub fn get(&self) -> MutexGuard<'_, Data> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn quit(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release)
    }
    pub fn epoch(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }
    pub fn note(&self, s: impl Into<String>) {
        let s = s.into();
        log::info!("{s}");
        self.get().notice = s
    }
    pub fn save(&self, cfg: Config) -> Result<()> {
        cfg.validate()?;
        anyhow::ensure!(
            self.get().recovery_warning.is_empty(),
            "Confirm recovered settings first"
        );
        let prev = self.get().cfg.clone();
        if cfg.run_on_startup != prev.run_on_startup {
            host::startup(cfg.run_on_startup)?
        }
        if let Err(e) = atomic(&self.store.path("config.json"), &cfg) {
            if cfg.run_on_startup != prev.run_on_startup {
                let _ = host::startup(prev.run_on_startup);
            }
            return Err(e);
        }
        let reconnect = prev.com_port != cfg.com_port;
        self.get().cfg = cfg;
        self.audio.send(Audio::Refresh)?;
        self.device.send(if reconnect {
            Device::Reconnect
        } else {
            Device::Settings
        })?;
        self.note("Settings saved on PC");
        Ok(())
    }
    pub fn accept_recovery(&self) -> Result<()> {
        let mut d = self.get();
        if d.recovery_warning.is_empty() {
            return Ok(());
        }
        atomic(&self.store.path("config.json"), &d.cfg)?;
        atomic(&self.store.path("profiles.json"), &d.profiles)?;
        atomic(&self.store.path("audio_automation.json"), &d.rules)?;
        d.recovery_warning.clear();
        d.notice = "Recovered settings saved · originals in backups".into();
        let _ = self.device.send(Device::Settings);
        Ok(())
    }
    pub fn toggle(&self, key: &str) -> Result<()> {
        let mut state = self.get();
        anyhow::ensure!(
            state.recovery_warning.is_empty(),
            "Confirm recovered settings first"
        );
        let (doc, name) = if matches!(key, "routing_enabled" | "ducking_enabled") {
            (&mut state.rules, "audio_automation.json")
        } else {
            (&mut state.profiles, "profiles.json")
        };
        let mut next = doc.clone();
        next[key] = json!(next[key] != true);
        atomic(&self.store.path(name), &next)?;
        *doc = next;
        Ok(())
    }
    pub fn report(&self) -> String {
        let d = self.get();
        format!("VuNMix Desktop {} • Protocol 1\nUSB {} • {:?} • FW {:?}\nMode {} • {} sources • {} MiB RSS\nTheme {} • {}\nAudio {} • Routing {}\nOBS {} • Updates {}",
 env!("CARGO_PKG_VERSION"),format_args!("{} · {} · build {} · {}",d.link,d.serial_stats,option_env!("GITHUB_SHA").unwrap_or("local"),host::resource_stats()),d.port.as_ref().map(|p|&p.name),d.fw,d.mode,d.rows.len(),host::mem_mb(),d.theme,d.cfg.desktop_palette,d.audio_error,d.routing_error,d.obs.label(),d.update.status)
    }
}
pub struct Runtime {
    pub bus: Bus,
    workers: Vec<thread::JoinHandle<()>>,
}
impl Runtime {
    pub fn start(store: Store, offline: bool) -> Result<Self> {
        let mut errors = Vec::new();
        let mut recover = |name: &str, e: anyhow::Error| {
            log::error!("{name}: {e:#}");
            let backup = store.backup(name)?;
            errors.push(format!("{name} · original saved in {}", backup.display()));
            Ok::<(), anyhow::Error>(())
        };
        let mut cfg = match store.config() {
            Ok(c) => c,
            Err(e) => {
                recover("config.json", e)?;
                Config::default()
            }
        };
        let mut profiles = match store.doc("profiles.json", PROFILES, "profiles") {
            Ok(p) => p,
            Err(e) => {
                recover("profiles.json", e)?;
                serde_json::from_str(PROFILES)?
            }
        };
        let mut rules = match store.doc("audio_automation.json", RULES, "routing_rules") {
            Ok(r) => r,
            Err(e) => {
                recover("audio_automation.json", e)?;
                serde_json::from_str(RULES)?
            }
        };
        if !errors.is_empty() {
            cfg.auto_firmware_update_enabled = false;
            profiles["auto_switch_enabled"] = false.into();
            profiles["hardware_mode_switch_enabled"] = false.into();
            rules["routing_enabled"] = false.into();
            rules["ducking_enabled"] = false.into();
            rules["recovery"] = json!({});
        }
        if !offline {
            if let Some(enabled) = host::registered_startup() {
                cfg.run_on_startup = enabled
            }
        }
        let recovery_warning = errors.join("\n");
        let (audio, ar) = mpsc::channel();
        let (device, dr) = mpsc::channel();
        let (media, mr) = mpsc::channel();
        let (obs, or) = mpsc::channel();
        let data = Data {
            recovery_warning,
            cfg,
            profiles,
            rules,
            link: "Waiting for device".into(),
            theme: "Saved on PC · waiting for device".into(),
            ..Default::default()
        };
        let bus = Bus {
            state: Arc::new(Mutex::new(data)),
            stop: Arc::default(),
            generation: Arc::default(),
            selection: Arc::default(),
            store,
            audio,
            device,
            media,
            obs,
        };
        if !bus.get().recovery_warning.is_empty() {
            log::warn!("Review recovery copies before enabling automatic actions");
        }
        let mut workers = vec![];
        if !offline {
            let b = bus.clone();
            workers.push(thread::spawn(move || {
                if let Err(e) = audio_worker(&b, ar) {
                    b.get().audio_error = format!("{e:#}")
                }
            }));
            let b = bus.clone();
            workers.push(thread::spawn(move || transport::run(b, dr)));
            let b = bus.clone();
            thread::spawn(move || media_worker(b, mr));
            let b = bus.clone();
            thread::spawn(move || telemetry(b));
            let b = bus.clone();
            thread::spawn(move || obs::run(b, or));
            let b = bus.clone();
            thread::spawn(move || updates::background(b));
        }
        Ok(Self { bus, workers })
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        self.bus.stop();
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}
fn command(b: &Bus, m: &mut Mixer, cmd: Audio) -> Result<()> {
    match cmd {
        Audio::Apply(action, epoch) => {
            if epoch.is_none_or(|e| e == b.selection.load(Ordering::Acquire)) {
                m.apply(action)?
            }
        }
        Audio::Next => {
            let p = b.get().profiles.clone();
            let names: Vec<_> = p["profiles"]
                .as_object()
                .context("Missing profiles")?
                .keys()
                .collect();
            if !names.is_empty() {
                let i = names
                    .iter()
                    .position(|s| p["active_profile"].as_str() == Some(s.as_str()))
                    .map_or(0, |i| (i + 1) % names.len());
                command(b, m, Audio::Profile(names[i].clone()))?
            }
        }
        Audio::Profile(name) => {
            anyhow::ensure!(
                b.get().recovery_warning.is_empty(),
                "Confirm recovered settings first"
            );
            let p = b.get().profiles["profiles"]
                .get(&name)
                .context("Profile missing")?
                .clone();
            for action in profile(&p, &m.rows) {
                m.apply(action)?
            }
            let mut d = b.get();
            d.profiles["active_profile"] = json!(name);
            atomic(&b.store.path("profiles.json"), &d.profiles)?;
            d.notice = format!("Profile applied · {name}")
        }
        Audio::Capture(name) => {
            anyhow::ensure!(
                b.get().recovery_warning.is_empty(),
                "Confirm recovered settings first"
            );
            let mut d = b.get();
            let mut captured = capture(&m.rows);
            if let Some(t) = d.profiles["profiles"]
                .get(&name)
                .and_then(|p| p.get("triggers"))
            {
                captured["triggers"] = t.clone()
            }
            d.profiles["profiles"][&name] = captured;
            atomic(&b.store.path("profiles.json"), &d.profiles)?;
            d.notice = format!("Profile saved · {name}")
        }
        Audio::Reload => {
            anyhow::ensure!(
                b.get().recovery_warning.is_empty(),
                "Confirm recovered settings first or restart after editing the original"
            );
            let p = b.store.doc("profiles.json", PROFILES, "profiles")?;
            let r = b
                .store
                .doc("audio_automation.json", RULES, "routing_rules")?;
            let mut d = b.get();
            d.profiles = p;
            d.rules = r;
            d.notice = "Rules reloaded".into()
        }
        Audio::Refresh => {
            let f = b.get().cfg.favorite_apps.clone();
            m.scan(&f)?
        }
    }
    Ok(())
}
fn apply_duck(b: &Bus, mixer: &mut Mixer, duck: &mut Duck, now: u64, stop: bool) -> Result<()> {
    let actions = duck.update(&mixer.rows, &mut b.get().rules, now, &b.store, stop)?;
    let mut results = vec![];
    for a in actions {
        let Action::Level(ref key, Some(target), _) = a else {
            continue;
        };
        let id = key.clone();
        let applied = match mixer.apply(a) {
            Ok(()) => mixer
                .rows
                .iter()
                .find(|r| r.key == id && r.volume.abs_diff(target) <= 1)
                .map(|r| r.volume),
            Err(e) => {
                b.note(e.to_string());
                None
            }
        };
        results.push((id, applied));
    }
    if !results.is_empty() {
        duck.confirm(&mut b.get().rules, &b.store, &results)?
    }
    Ok(())
}
fn audio_worker(b: &Bus, rx: Receiver<Audio>) -> Result<()> {
    let _com = host::Apartment::enter()?;
    let mut mixer = Mixer::default();
    let mut duck = Duck::default();
    let mut routed: HashMap<u32, vunmix_windows::policy::Override> = HashMap::new();
    let mut scan = 0;
    let mut tick = 0;
    let mut context_at = 0;
    let mut last_mode = 0;
    let mut switch_after = 0;
    let mut candidate = None;
    let mut since = 0;
    let start = Instant::now();
    let mut processes = sysinfo::System::new();
    while !b.quit() {
        let ms = start.elapsed().as_millis() as u64;
        if ms >= scan || mixer.changed() {
            let cfg = b.get().cfg.clone();
            let result = mixer.scan(&cfg.favorite_apps);
            b.get().audio_error = result.err().map(|e| format!("{e:#}")).unwrap_or_default();
            scan = ms + cfg.update_interval_ms.clamp(500, 5000);
        }
        for msg in rx.try_iter().take(128) {
            if let Err(e) = command(b, &mut mixer, msg) {
                b.note(format!("{e:#}"));
                scan = 0
            }
        }
        if ms >= tick {
            tick = ms + 64;
            let (mode, input) = {
                let d = b.get();
                (
                    d.mode,
                    if d.mode == 2 && d.fw.is_some() {
                        d.selected.clone()
                    } else {
                        None
                    },
                )
            };
            mixer.sample(input.as_deref());
            if last_mode != mode {
                last_mode = mode;
                let next = context(&b.get().profiles, "", &[], false, Some(mode));
                if let Some(name) =
                    next.filter(|n| b.get().profiles["active_profile"].as_str() != Some(n.as_str()))
                {
                    switch_after = ms + 3000;
                    let _ = b.audio.send(Audio::Profile(name));
                }
            }
            if ms >= context_at {
                context_at = ms + 1000;
                let (profiles, rules, live) = {
                    let d = b.get();
                    (d.profiles.clone(), d.rules.clone(), d.obs.streaming)
                };
                if profiles["auto_switch_enabled"] == true {
                    processes.refresh_processes_specifics(
                        sysinfo::ProcessesToUpdate::All,
                        true,
                        sysinfo::ProcessRefreshKind::nothing(),
                    );
                    let names: Vec<_> = processes
                        .processes()
                        .values()
                        .map(|p| p.name().to_string_lossy().into_owned())
                        .collect();
                    let found = context(&profiles, &host::foreground(), &names, live, None);
                    if found != candidate {
                        candidate = found;
                        since = ms
                    } else if ms - since >= 1500 && ms >= switch_after {
                        if let Some(ref name) = candidate {
                            if profiles["active_profile"].as_str() != Some(name) {
                                switch_after = ms + 3000;
                                let _ = b.audio.send(Audio::Profile(name.clone()));
                            }
                        }
                    }
                } else {
                    candidate = None
                }
                let mut wanted = HashMap::new();
                for action in routes(&rules, &mixer.rows) {
                    if let Action::Route(k, d) = action {
                        if let Some(row) = mixer.rows.iter().find(|r| r.key == k) {
                            wanted.entry(row.pid).or_insert((k, d));
                        }
                    }
                }
                let mut error = String::new();
                routed.retain(|pid, owner| {
                    if !owner.owns_process(*pid) {
                        return false;
                    }
                    if wanted
                        .get(pid)
                        .is_some_and(|(_, device)| device == &owner.endpoint)
                    {
                        return true;
                    }
                    if let Err(e) = owner.restore(*pid) {
                        error = e.to_string();
                        return true;
                    }
                    false
                });
                for (pid, (k, d)) in wanted {
                    if let std::collections::hash_map::Entry::Vacant(slot) = routed.entry(pid) {
                        match mixer.set_route(&k, &d) {
                            Ok(owner) => {
                                slot.insert(owner);
                            }
                            Err(e) => error = e.to_string(),
                        }
                    }
                }
                b.get().routing_error = error;
            }
            if let Err(e) = apply_duck(b, &mut mixer, &mut duck, ms, false) {
                b.note(e.to_string())
            }
            b.get().rows = mixer.rows.clone();
        }
        if let Ok(cmd) = rx.recv_timeout(Duration::from_millis(14)) {
            if let Err(e) = command(b, &mut mixer, cmd) {
                b.note(format!("{e:#}"));
                scan = 0
            }
        }
    }
    for (pid, owner) in routed {
        if let Err(e) = owner.restore(pid) {
            log::warn!("Restore output for {pid}: {e}")
        }
    }
    mixer.sample(None);
    apply_duck(
        b,
        &mut mixer,
        &mut duck,
        start.elapsed().as_millis() as u64,
        true,
    )
}
fn media_worker(b: Bus, rx: Receiver<u8>) {
    let Ok(_com) = host::Apartment::enter() else {
        return;
    };
    while !b.quit() {
        let prev = b.get().track.clone();
        let track = media::current(&prev).unwrap_or_else(|_| media::legacy());
        b.get().track = track;
        if let Ok(id) = rx.recv_timeout(Duration::from_millis(800)) {
            media::control(id)
        }
    }
}
fn telemetry(b: Bus) {
    let mut sys = sysinfo::System::new();
    let mut nets = sysinfo::Networks::new_with_refreshed_list();
    let nv = nvml_wrapper::Nvml::init().ok();
    let mut last = Instant::now();
    let mut log_at = last;
    while !b.quit() {
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        nets.refresh(true);
        let mut gpu = 0;
        let mut temp = 0;
        if let Some(g) = nv.as_ref().and_then(|n| n.device_by_index(0).ok()) {
            gpu = g
                .utilization_rates()
                .map(|r| r.gpu as u8)
                .unwrap_or_default();
            temp = g
                .temperature(nvml_wrapper::enum_wrappers::device::TemperatureSensor::Gpu)
                .unwrap_or_default() as u8;
        }
        let dt = last.elapsed().as_secs_f64().max(0.1);
        last = Instant::now();
        let mut stats = vec![
            sys.global_cpu_usage().round() as u8,
            0,
            gpu,
            temp,
            (sys.used_memory() * 100 / sys.total_memory().max(1)) as u8,
        ];
        let down = nets.values().map(|n| n.received()).sum::<u64>();
        let up = nets.values().map(|n| n.transmitted()).sum::<u64>();
        for v in [
            sys.used_memory() / 1048576,
            sys.total_memory() / 1048576,
            (down as f64 / dt / 1024.) as u64,
            (up as f64 / dt / 1024.) as u64,
        ] {
            stats.extend((v.min(65535) as u16).to_le_bytes())
        }
        b.get().stats = stats;
        if log_at.elapsed().as_secs() >= 300 {
            log::info!("{}", b.report());
            log_at = last
        }
        thread::sleep(Duration::from_secs(1));
    }
}
