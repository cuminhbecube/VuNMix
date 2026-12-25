use crate::{
    runtime::{Audio, Bus, Device},
    updates,
};
use anyhow::{ensure, Result};
use chrono::{Local, Timelike};
use std::{
    collections::VecDeque,
    sync::{atomic::Ordering, mpsc::Receiver, Arc},
    thread,
    time::{Duration, Instant},
};
use vunmix_core::{
    config::atomic,
    mixer::{Row, Selection},
    wire::*,
};
use vunmix_windows::{
    device::{self, Usb},
    host,
};

// Firmware 0.5.3 ignores volume writes for 500 ms after knob motion.
const DEVICE_SETTLE_MS: u64 = 550;
trait Link {
    fn stats(&self) -> String {
        String::new()
    }
    fn port(&self) -> &device::Port;
    fn send(&mut self, p: Packet) -> Result<()>;
    fn poll(&mut self) -> Result<Vec<Packet>>;
}
impl Link for Usb {
    fn stats(&self) -> String {
        Usb::stats(self)
    }
    fn port(&self) -> &device::Port {
        &self.port
    }
    fn send(&mut self, p: Packet) -> Result<()> {
        Usb::send(self, p)
    }
    fn poll(&mut self) -> Result<Vec<Packet>> {
        Usb::poll(self)
    }
}

fn time() -> Packet {
    let now = Local::now();
    Packet(
        TIME,
        vec![now.hour() as u8, now.minute() as u8, now.second() as u8],
    )
}
fn batch(usb: &mut impl Link, packets: Vec<Packet>) -> Result<()> {
    for p in packets {
        usb.send(p)?
    }
    Ok(())
}
fn identity(b: &Bus) -> (String, String) {
    let path = b.store.path("device_identity.json");
    let old = b.store.0.parent().unwrap().join("device_identity.json");
    let data = std::fs::read(path)
        .or_else(|_| std::fs::read(old))
        .unwrap_or_default();
    let v = serde_json::from_slice::<serde_json::Value>(&data).unwrap_or_default();
    (
        v["serial_number"].as_str().unwrap_or_default().into(),
        v["location"].as_str().unwrap_or_default().into(),
    )
}
#[derive(Debug)]
struct Incompatible([u32; 3]);
impl std::fmt::Display for Incompatible {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Unsupported protocol · firmware {}",
            updates::display(self.0)
        )
    }
}
impl std::error::Error for Incompatible {}
fn update_only(
    b: &Bus,
    port: &device::Port,
    fw: [u32; 3],
    rx: &Receiver<Device>,
) -> Result<Option<updates::Image>> {
    {
        let mut d = b.get();
        d.port = Some(port.clone());
        d.link = format!(
            "{} · {} · firmware update only",
            port.name,
            updates::display(fw)
        );
        if d.update.expected.take().is_some() {
            d.update.finish("Unsupported protocol after reboot")
        }
    }
    while !b.quit() && device::ports().contains(port) {
        match rx.recv_timeout(Duration::from_millis(450)) {
            Ok(Device::Reconnect) => break,
            Ok(Device::Flash(img)) if &img.port == port => return Ok(Some(img)),
            Ok(Device::Flash(_)) => b.get().update.finish("Board changed"),
            _ => (),
        }
    }
    Ok(None)
}
fn handshake(b: &Bus, usb: &mut impl Link) -> Result<[u32; 3]> {
    let start = Instant::now();
    for _ in 0..4 {
        usb.send(Packet(TEST, vec![]))?;
        let t = Instant::now();
        while t.elapsed().as_millis() < 850 && !b.quit() {
            for p in usb.poll()? {
                if p.0 == TEST {
                    if let Some(v) = greeting(&p.1) {
                        return Ok(v);
                    }
                    if let Ok(s) = std::str::from_utf8(&p.1) {
                        if let Some(v) = vunmix_core::version(
                            s.trim_end_matches(char::from(0))
                                .split(';')
                                .next()
                                .unwrap_or(""),
                        ) {
                            return Err(Incompatible(v).into());
                        }
                    }
                    anyhow::bail!("Firmware protocol mismatch");
                }
            }
            thread::sleep(Duration::from_millis(15))
        }
    }
    anyhow::bail!("No v1 handshake after {} ms", start.elapsed().as_millis())
}
fn configure(b: &Bus, usb: &mut impl Link, fw: [u32; 3], theme: &mut Theme) -> Result<()> {
    let cfg = b.get().cfg.clone();
    if !b.get().recovery_warning.is_empty() {
        theme.sync(fw, None);
        return Ok(());
    }
    usb.send(Packet(SETTINGS, cfg.settings.pack(fw)))?;
    theme.sync(fw, cfg.device_theme_id);
    Ok(())
}
type Icons = VecDeque<(u8, Arc<Vec<u8>>)>;
fn icons(
    usb: &mut impl Link,
    rows: &[Row],
    s: &Selection,
    cache: &mut Icons,
    track: &vunmix_windows::media::Track,
) -> Result<()> {
    if !matches!(s.mode, 3 | 4) {
        return Ok(());
    }
    let apps: Vec<_> = rows.iter().filter(|r| r.kind == 3 && r.id != 0).collect();
    if apps.is_empty() {
        return Ok(());
    }
    for i in [
        s.index,
        (s.index + 1) % apps.len(),
        (s.index + apps.len() - 1) % apps.len(),
    ] {
        let Some(r) = apps.get(i) else { continue };
        let art = if track.app.to_lowercase().contains(&r.name.to_lowercase()) {
            track.artwork.as_ref()
        } else {
            None
        };
        let Some(img) = art.or(r.image.as_ref()) else {
            continue;
        };
        if cache.iter().any(|(id, old)| *id == r.id && old == img) {
            continue;
        }
        batch(usb, icon(r.id, img))?;
        cache.retain(|(id, _)| *id != r.id);
        cache.push_back((r.id, img.clone()));
        if cache.len() > 8 {
            cache.pop_front();
        }
    }
    Ok(())
}
fn connected(
    b: &Bus,
    usb: &mut impl Link,
    fw: [u32; 3],
    rx: &Receiver<Device>,
) -> Result<Option<updates::Image>> {
    let mut sel = Selection::begin();
    let mut theme = Theme::default();
    let mut cache = Icons::new();
    usb.send(Packet(OK, vec![]))?;
    thread::sleep(Duration::from_millis(20));
    configure(b, usb, fw, &mut theme)?;
    thread::sleep(Duration::from_millis(50));
    usb.send(time())?;
    let mut rows = b.get().rows.clone();
    batch(usb, sel.sync(&rows, None, true))?;
    let epoch = b.generation.fetch_add(1, Ordering::AcqRel) + 1;
    let mut selection = b.selection.fetch_add(1, Ordering::AcqRel) + 1;
    {
        let mut d = b.get();
        d.fw = Some(fw);
        d.port = Some(usb.port().clone());
        d.link = format!("{} · connected", usb.port().name);
        if let Some(expected) = d.update.expected.take() {
            d.update.finish(if expected == [0, 0, 0] {
                "Manual image · board reconnected, check version"
            } else if expected == fw {
                "Firmware verified after restart"
            } else {
                "Version did not match after restart · verify device"
            })
        }
    }
    let start = Instant::now();
    let mut ack = 0;
    let mut heartbeat = 2000;
    let mut meter = 0;
    let mut next_time = 30000;
    let mut stats = 0;
    let mut guard = 0;
    let mut packets = Vec::new();
    let mut suspended = false;
    let mut next_icons = 0;
    loop {
        if b.quit() {
            return Ok(None);
        }
        if host::ASLEEP.load(Ordering::Acquire) {
            if !suspended {
                usb.send(Packet(SLEEP, vec![]))?;
                suspended = true
            }
            thread::sleep(Duration::from_millis(40));
            continue;
        }
        if host::RESUME.swap(false, Ordering::AcqRel) || suspended {
            return Ok(None);
        }
        let ms = start.elapsed().as_millis() as u64;
        ensure!(ms - ack < 8000, "Lost heartbeat");
        if ms >= heartbeat {
            b.get().serial_stats = usb.stats();
            usb.send(Packet(OK, vec![]))?;
            heartbeat = ms + 2000
        }
        for msg in rx.try_iter().take(24) {
            match msg {
                Device::Reconnect => return Ok(None),
                Device::QueryTheme => theme.sync(fw, None),
                Device::Settings => configure(b, usb, fw, &mut theme)?,
                Device::Led(e, data) if fw >= [0, 5, 1] && e == epoch => {
                    usb.send(Packet(LED, data))?
                }
                Device::Flash(img) => {
                    if usb.port() != &img.port {
                        b.get().update.finish("Connected device changed");
                        continue;
                    }
                    return Ok(Some(img));
                }
                _ => (),
            }
        }
        let next = b.get().rows.clone();
        let changed = next.len() != rows.len()
            || next.iter().zip(&rows).any(|(a, c)| {
                (&a.key, a.id, a.default, &a.name) != (&c.key, c.id, c.default, &c.name)
            });
        rows = next;
        if changed {
            selection = b.selection.fetch_add(1, Ordering::AcqRel) + 1;
            // Mirror a changed Windows default while editing an endpoint. Keep
            // the navigation cursor intact while the user is browsing.
            if sel.mode <= 2 && sel.states[sel.mode as usize] == 1 {
                if let Some(r) = rows.iter().find(|r| r.kind == sel.mode && r.default) {
                    sel.current = Some(r.key.clone())
                }
            }
            batch(usb, sel.sync(&rows, None, false))?;
            next_icons = 0
        }
        for Packet(cmd, data) in usb.poll()? {
            match cmd {
                OK => ack = ms,
                INFO if data.len() == 5 => {
                    selection = b.selection.fetch_add(1, Ordering::AcqRel) + 1;
                    batch(
                        usb,
                        sel.sync(&rows, Some((data[0], data[1] as usize)), false),
                    )?;
                    next_icons = 0
                }
                ALTERNATE => {
                    selection = b.selection.fetch_add(1, Ordering::AcqRel) + 1;
                    sel.alternate(&rows, &data)
                }
                STATES if data.len() == 6 => sel.states.copy_from_slice(&data),
                VOLUME | VOLUME_ALT => {
                    if let Some(a) = sel.intent(&rows, cmd, &data) {
                        b.audio.send(Audio::Apply(a, Some(selection)))?;
                        guard = ms + DEVICE_SETTLE_MS
                    }
                }
                CONTROL if data.len() == 1 => {
                    if data[0] == 10 {
                        let _ = b.audio.send(Audio::Next);
                    } else {
                        let _ = b.media.send(data[0]);
                    }
                }
                THEME | EXT => theme.ack(cmd, &data),
                _ => (),
            }
        }
        if let Some(p) = theme.poll(ms) {
            usb.send(p)?
        }
        if ms >= next_time {
            usb.send(time())?;
            next_time = ms + 30000
        }
        if ms >= meter {
            if ms >= guard {
                batch(usb, sel.changes(&rows))?
            }
            if sel.mode != 5 {
                usb.send(sel.meter(&rows))?
            }
            let mut d = b.get();
            d.mode = sel.mode;
            d.selected = sel.current.clone();
            d.second = sel.alt.clone();
            d.theme.clone_from(&theme.status);
            d.theme_id = theme.confirmed;
            meter = ms + 67;
        }
        if ms >= stats {
            let (pc, t) = {
                let d = b.get();
                (d.stats.clone(), d.track.clone())
            };
            if pc.len() == 13 {
                packets.push(Packet(STATS, pc))
            }
            packets.push(media(t.playing, t.pos, t.duration, &t.title, &t.artist));
            batch(usb, std::mem::take(&mut packets))?;
            stats = ms + 1000;
        }
        if ms >= next_icons {
            let track = b.get().track.clone();
            icons(usb, &rows, &sel, &mut cache, &track)?;
            next_icons = ms + 1000
        }
        thread::sleep(Duration::from_millis(10));
    }
}
fn expire_verification(b: &Bus, deadline: &mut Option<Instant>) {
    let mut d = b.get();
    if d.update.expected.is_none() {
        *deadline = None;
        return;
    }
    if deadline.is_some_and(|t| Instant::now() >= t) {
        d.update.expected = None;
        d.update
            .finish("Verification timed out · check cable and device");
        *deadline = None;
    }
}
pub fn run(b: Bus, rx: Receiver<Device>) {
    let (mut serial, mut location) = identity(&b);
    let mut prefer = b.get().cfg.com_port.clone();
    let mut deadline = None;
    while !b.quit() {
        expire_verification(&b, &mut deadline);
        let cfg = b.get().cfg.clone();
        if prefer != cfg.com_port {
            serial.clear();
            location.clear();
            prefer = cfg.com_port.clone()
        }
        let ports = device::ports();
        b.get().ports = ports.iter().map(|p| p.name.clone()).collect();
        let result = (|| -> Result<Option<updates::Image>> {
            let mut usb = Usb::connect(&prefer, &serial, &location)?;
            let fw = match handshake(&b, &mut usb) {
                Ok(fw) => fw,
                Err(e) => {
                    if let Some(v) = e.downcast_ref::<Incompatible>() {
                        if usb.port.known
                            && !usb.port.serial.is_empty()
                            && (usb.port.serial == serial
                                || usb.port.name.eq_ignore_ascii_case(&prefer))
                        {
                            return update_only(&b, &usb.port, v.0, &rx);
                        }
                    }
                    return Err(e);
                }
            };
            location = device::location(&usb.port).unwrap_or_default();
            if !usb.port.serial.is_empty() {
                serial = usb.port.serial.clone()
            }
            let _ = atomic(
                &b.store.path("device_identity.json"),
                &serde_json::json!({"serial_number":serial,"location":location,"port":usb.port.name}),
            );
            log::info!("Verified {} firmware {:?}", usb.port.name, fw);
            connected(&b, &mut usb, fw, &rx)
        })();
        b.selection.fetch_add(1, Ordering::AcqRel);
        b.generation.fetch_add(1, Ordering::AcqRel);
        {
            let mut d = b.get();
            d.mode = 0;
            d.fw = None;
            d.port = None;
            d.theme_id = None;
            d.theme = "Saved on PC · waiting for device".into();
            d.link = result
                .as_ref()
                .err()
                .map(|e| e.to_string())
                .unwrap_or("Reconnecting…".into());
        }
        if let Ok(Some(img)) = result {
            let result = updates::flash(&b, img);
            if let Err(e) = result {
                b.get().update.finish(&format!("Flash failed · {e:#}"))
            } else {
                deadline = Some(Instant::now() + Duration::from_secs(30))
            }
        }
        expire_verification(&b, &mut deadline);
        for _ in 0..15 {
            expire_verification(&b, &mut deadline);
            if b.quit() {
                break;
            }
            if let Ok(msg) = rx.recv_timeout(Duration::from_millis(100)) {
                match msg {
                    Device::Reconnect => {
                        serial.clear();
                        location.clear();
                        break;
                    }
                    Device::Flash(img) if img.recovery => {
                        match updates::flash(&b, img) {
                            Ok(()) => deadline = Some(Instant::now() + Duration::from_secs(30)),
                            Err(e) => b.get().update.finish(&format!("Recovery failed · {e:#}")),
                        }
                        break;
                    }
                    Device::Flash(_) => b
                        .get()
                        .update
                        .finish("USB link changed · reconnect before flashing"),
                    _ => (),
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::Runtime;
    use std::sync::mpsc;
    use vunmix_core::{config::Store, mixer::Action};
    struct Board {
        port: device::Port,
        tx: Vec<Packet>,
        step: usize,
    }
    impl Link for Board {
        fn port(&self) -> &device::Port {
            &self.port
        }
        fn send(&mut self, p: Packet) -> Result<()> {
            let encoded = p.encode()?;
            assert_eq!(Parser::default().feed(&encoded), vec![p.clone()]);
            self.tx.push(p);
            Ok(())
        }
        fn poll(&mut self) -> Result<Vec<Packet>> {
            self.step += 1;
            match self.step {
                1 => Ok(vec![Packet(TEST, b"0.5.3;P=1".to_vec())]),
                2 => Ok(vec![
                    Packet(OK, vec![]),
                    Packet(INFO, vec![3, 0, 1, 1, 1]),
                    Packet(VOLUME, vec![1, 100]),
                    Packet(VOLUME, vec![3, 81]),
                ]),
                3 => Ok(vec![Packet(EXT, vec![1, 0, 0, 0, 255, 255, 2])]),
                _ => anyhow::bail!("USB cable pulled"),
            }
        }
    }
    #[test]
    fn replay_one_hundred_sessions() {
        let dir = std::env::temp_dir().join(format!("vunmix-wire-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rt = Runtime::start(Store(dir.clone()), true).unwrap();
        let mut b = rt.bus.clone();
        let (audio, ar) = mpsc::channel();
        b.audio = audio;
        let (_device, dr) = mpsc::channel();
        {
            let mut d = b.get();
            d.cfg.device_theme_id = Some(15);
            d.cfg.settings.clock_style = 15;
            d.rows = (1..=3)
                .map(|id| Row {
                    kind: id,
                    key: format!("key-{id}"),
                    name: format!("source-{id}"),
                    default: id == 1,
                    id,
                    ..Row::default()
                })
                .collect();
        }
        for i in 0..100 {
            let mut usb = Board {
                port: device::Port {
                    name: format!("COM{}", i + 1),
                    known: true,
                    serial: "123".into(),
                },
                tx: vec![],
                step: 0,
            };
            let fw = handshake(&b, &mut usb).unwrap();
            assert_eq!(fw, [0, 5, 3]);
            assert!(connected(&b, &mut usb, fw, &dr).is_err());
            assert_eq!(usb.tx[0].0, TEST);
            assert_eq!(usb.tx[1].0, OK);
            assert_eq!(usb.tx[2].0, SETTINGS);
            assert_eq!(usb.tx[2].1.len(), 19);
            assert!(usb.tx.iter().any(|p| p == &Packet(EXT, vec![1, 15, 2, 0])));
            let Audio::Apply(Action::Level(key, level, mute), Some(epoch)) = ar.try_recv().unwrap()
            else {
                panic!("expected audio action")
            };
            assert_eq!(
                (key.as_str(), level, mute, epoch),
                (
                    "key-3",
                    Some(81),
                    Some(false),
                    b.selection.load(Ordering::Acquire)
                )
            );
            assert!(ar.try_recv().is_err());
            b.selection.fetch_add(1, Ordering::AcqRel);
            b.generation.fetch_add(1, Ordering::AcqRel);
        }
        std::fs::remove_dir_all(dir).unwrap()
    }
}

#[cfg(test)]
#[path = "transport_regression.rs"]
mod regression;
