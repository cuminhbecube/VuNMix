use crate::{host, policy};
use anyhow::{ensure, Context, Result};
use std::{
    collections::HashMap,
    ptr::null,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use vunmix_core::mixer::{Action, Ids, Row};
use windows::{
    core::{implement, Interface, PWSTR},
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::{Endpoints::*, *},
        System::Com::*,
    },
};

unsafe fn owned(s: PWSTR) -> String {
    if s.is_null() {
        return String::new();
    }
    let v = s.to_string().unwrap_or_default();
    CoTaskMemFree(Some(s.0.cast()));
    v
}
#[implement(IAudioSessionNotification)]
struct Change(Arc<AtomicBool>);
impl IAudioSessionNotification_Impl for Change_Impl {
    fn OnSessionCreated(&self, _: Option<&IAudioSessionControl>) -> windows::core::Result<()> {
        self.0.store(true, Ordering::Release);
        Ok(())
    }
}
struct Watch(IAudioSessionManager2, IAudioSessionNotification);
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.UnregisterSessionNotification(&self.1);
        }
    }
}
enum Gain {
    Endpoint(IAudioEndpointVolume),
    Application(ISimpleAudioVolume, IAudioSessionControl2),
}
struct Source {
    gain: Gain,
    meter: Option<IAudioMeterInformation>,
}
impl Source {
    unsafe fn read(&self, r: &mut Row) -> Result<()> {
        let (v, m) = match &self.gain {
            Gain::Endpoint(e) => (e.GetMasterVolumeLevelScalar()?, e.GetMute()?),
            Gain::Application(a, _) => (a.GetMasterVolume()?, a.GetMute()?),
        };
        r.volume = (v.clamp(0., 1.) * 100.).round() as u8;
        r.muted = m.as_bool();
        r.peak = self
            .meter
            .as_ref()
            .map(|m| {
                let n = m.GetMeteringChannelCount().unwrap_or(0) as usize;
                let mut values = [0.; 32];
                if (2..=32).contains(&n) && m.GetChannelsPeakValues(&mut values[..n]).is_ok() {
                    [values[0], values[1]]
                } else {
                    [m.GetPeakValue().unwrap_or_default(); 2]
                }
            })
            .unwrap_or_default();
        Ok(())
    }
    unsafe fn write(&self, v: Option<u8>, m: Option<bool>) -> Result<()> {
        let volume = v.map(|n| n.min(100) as f32 / 100.);
        match &self.gain {
            Gain::Endpoint(e) => {
                if let Some(x) = volume {
                    e.SetMasterVolumeLevelScalar(x, null())?
                }
                if let Some(x) = m {
                    e.SetMute(x, null())?
                }
            }
            Gain::Application(a, session) => {
                ensure!(
                    session.GetState()? != AudioSessionStateExpired,
                    "Session closed"
                );
                if let Some(x) = volume {
                    a.SetMasterVolume(x, null())?
                }
                if let Some(x) = m {
                    a.SetMute(x, null())?
                }
            }
        }
        Ok(())
    }
}
// Only keep a shared capture client open while the board is showing Input.
// Drain packets for the meter without persisting microphone audio.
struct Input(String, IAudioClient, IAudioCaptureClient);
impl Input {
    unsafe fn open(dev: &IMMDevice, key: String) -> Result<Self> {
        let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
        let fmt = client.GetMixFormat()?;
        let result = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 2_000_000, 0, fmt, None);
        CoTaskMemFree(Some(fmt.cast()));
        result?;
        let cap = client.GetService::<IAudioCaptureClient>()?;
        client.Start()?;
        Ok(Self(key, client, cap))
    }
    unsafe fn drain(&self) -> Result<()> {
        for _ in 0..64 {
            if self.2.GetNextPacketSize()? == 0 {
                break;
            }
            let (mut ptr, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
            self.2
                .GetBuffer(&mut ptr, &mut frames, &mut flags, None, None)?;
            self.2.ReleaseBuffer(frames)?
        }
        Ok(())
    }
}
impl Drop for Input {
    fn drop(&mut self) {
        unsafe {
            let _ = self.1.Stop();
        }
    }
}

#[derive(Default)]
pub struct Mixer {
    pub rows: Vec<Row>,
    sources: HashMap<String, Source>,
    ids: Ids,
    watch: Option<Watch>,
    changed: Arc<AtomicBool>,
    icons: HashMap<String, Arc<Vec<u8>>>,
    input: Option<Input>,
    inputs: HashMap<String, IMMDevice>,
    failed_input: Option<(String, std::time::Instant)>,
}
impl Mixer {
    pub fn changed(&self) -> bool {
        self.changed.swap(false, Ordering::AcqRel)
    }
    pub fn scan(&mut self, favorites: &[String]) -> Result<()> {
        let mut rows = vec![];
        let mut sources = HashMap::new();
        let mut inputs = HashMap::new();
        let mut watch = None;
        unsafe {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            for (kind, flow) in [(1, eRender), (2, eCapture)] {
                let default = en
                    .GetDefaultAudioEndpoint(flow, eMultimedia)
                    .and_then(|d| d.GetId())
                    .map(|s| owned(s))
                    .unwrap_or_default();
                let devices = en.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
                for n in 0..devices.GetCount()? {
                    let Ok(dev) = devices.Item(n) else { continue };
                    let Ok(raw) = dev.GetId() else { continue };
                    let key = owned(raw);
                    let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) else {
                        continue;
                    };
                    let name = dev
                        .OpenPropertyStore(STGM_READ)
                        .and_then(|p| p.GetValue(&PKEY_Device_FriendlyName))
                        .map(|p| p.to_string())
                        .unwrap_or_else(|_| key.clone());
                    let source = Source {
                        gain: Gain::Endpoint(vol),
                        meter: dev.Activate(CLSCTX_ALL, None).ok(),
                    };
                    let mut row = Row {
                        default: key == default,
                        name,
                        key: key.clone(),
                        kind,
                        ..Default::default()
                    };
                    if source.read(&mut row).is_err() {
                        continue;
                    }
                    sources.insert(key.clone(), source);
                    rows.push(row);
                    if kind == 2 {
                        inputs.insert(key, dev);
                        continue;
                    }
                    if key != default {
                        continue;
                    }
                    let Ok(manager) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)
                    else {
                        continue;
                    };
                    let callback: IAudioSessionNotification = Change(self.changed.clone()).into();
                    if manager.RegisterSessionNotification(&callback).is_ok() {
                        watch = Some(Watch(manager.clone(), callback))
                    }
                    let sessions = manager.GetSessionEnumerator()?;
                    for i in 0..sessions.GetCount()? {
                        let Ok(s) = sessions
                            .GetSession(i)
                            .and_then(|s| s.cast::<IAudioSessionControl2>())
                        else {
                            continue;
                        };
                        let pid = s.GetProcessId().unwrap_or_default();
                        if pid == 0 || s.GetState().ok() == Some(AudioSessionStateExpired) {
                            continue;
                        }
                        let Ok(instance) = s.GetSessionInstanceIdentifier() else {
                            continue;
                        };
                        let instance = owned(instance);
                        if instance.is_empty() {
                            continue;
                        }
                        let key = format!("id:{instance}");
                        let path = host::process_path(pid);
                        let name = std::path::Path::new(&path)
                            .file_stem()
                            .map(|p| p.to_string_lossy().into_owned())
                            .unwrap_or_else(|| format!("Process {pid}"));
                        let Ok(gain) = s.cast::<ISimpleAudioVolume>() else {
                            continue;
                        };
                        let source = Source {
                            meter: s.cast().ok(),
                            gain: Gain::Application(gain, s),
                        };
                        if self.icons.len() > 96 {
                            self.icons.clear()
                        }
                        let image = Some(
                            self.icons
                                .entry(path.clone())
                                .or_insert_with(|| Arc::new(host::icon(&path)))
                                .clone(),
                        );
                        let mut row = Row {
                            key: key.clone(),
                            pid,
                            kind: 3,
                            name,
                            image,
                            ..Default::default()
                        };
                        if source.read(&mut row).is_ok() {
                            sources.insert(key, source);
                            rows.push(row)
                        }
                    }
                }
            }
        }
        rows.sort_by_cached_key(|r| {
            (
                r.kind,
                !favorites.iter().any(|f| f.eq_ignore_ascii_case(&r.name)),
                r.name.to_lowercase(),
                r.key.clone(),
            )
        });
        self.ids.assign(&mut rows);
        self.watch = watch;
        self.rows = rows;
        self.sources = sources;
        self.inputs = inputs;
        Ok(())
    }
    pub fn sample(&mut self, input: Option<&str>) {
        unsafe {
            if input.is_none() {
                self.failed_input = None
            }
            if self.input.as_ref().map(|c| c.0.as_str()) != input {
                self.input = None;
                if let Some(k) = input {
                    if !self
                        .failed_input
                        .as_ref()
                        .is_some_and(|(key, when)| key == k && when.elapsed().as_secs() < 2)
                    {
                        self.input = self
                            .inputs
                            .get(k)
                            .and_then(|d| Input::open(d, k.to_owned()).ok());
                        if self.input.is_none() {
                            self.failed_input = Some((k.to_owned(), std::time::Instant::now()))
                        } else {
                            self.failed_input = None
                        }
                    }
                } else {
                    self.failed_input = None
                }
            }
            if let Some(i) = &self.input {
                if i.drain().is_err() {
                    self.input = None
                }
            }
            for r in &mut self.rows {
                if self.sources.get(&r.key).is_some_and(|s| s.read(r).is_err()) {
                    self.changed.store(true, Ordering::Release);
                    r.peak = [0.; 2]
                }
            }
        }
    }
    fn one(&self, key: &str) -> Result<&Row> {
        let mut found = self.rows.iter().filter(|r| r.key == key);
        let r = found.next().context("Audio source gone")?;
        ensure!(found.next().is_none(), "Ambiguous audio session");
        Ok(r)
    }
    pub fn apply(&mut self, a: Action) -> Result<()> {
        match a {
            Action::Level(key, v, m) => {
                self.one(&key)?;
                let source = self.sources.get(&key).context("Source gone")?;
                unsafe {
                    source.write(v, m)?;
                    if let Some(r) = self.rows.iter_mut().find(|r| r.key == key) {
                        source.read(r)?
                    }
                }
            }
            Action::LevelAndDefault(key, volume, mute) => {
                ensure!(self.one(&key)?.kind < 3, "Expected endpoint");
                self.apply(Action::Level(key.clone(), Some(volume), Some(mute)))?;
                self.apply(Action::Default(key))?;
            }
            Action::Default(key) => {
                ensure!(self.one(&key)?.kind < 3, "Expected endpoint");
                policy::set_default(&key)?;
                self.changed.store(true, Ordering::Release)
            }
            Action::Route(_, _) => anyhow::bail!("Routing needs an owner"),
        }
        Ok(())
    }
    pub fn set_route(&self, k: &str, d: &str) -> Result<policy::Override> {
        let r = self.one(k)?;
        ensure!(r.kind == 3 && self.one(d)?.kind == 1, "Invalid route");
        let Some(Source {
            gain: Gain::Application(_, s),
            ..
        }) = self.sources.get(k)
        else {
            anyhow::bail!("Session expired")
        };
        unsafe {
            ensure!(
                s.GetProcessId()? == r.pid && s.GetState()? != AudioSessionStateExpired,
                "Session expired"
            )
        }
        policy::route(r.pid, d)
    }
}
