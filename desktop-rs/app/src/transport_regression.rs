use super::*;
use crate::runtime::Runtime;
use anyhow::Context;
use std::sync::mpsc;
use vunmix_core::config::Store;
struct Peer {
    port: device::Port,
    inbox: VecDeque<Vec<Packet>>,
    log: Vec<Packet>,
    reject_config: bool,
}
impl Link for Peer {
    fn port(&self) -> &device::Port {
        &self.port
    }
    fn send(&mut self, p: Packet) -> Result<()> {
        if self.reject_config && p.0 == SETTINGS {
            anyhow::bail!("unplugged before settings");
        }
        self.log.push(p);
        Ok(())
    }
    fn poll(&mut self) -> Result<Vec<Packet>> {
        self.inbox.pop_front().context("end of replay")
    }
}
fn start(case: &str) -> (Runtime, Peer) {
    let root = std::env::temp_dir()
        .join(format!("vu-qa-{case}-{}", std::process::id()))
        .join("test");
    std::fs::create_dir_all(&root).unwrap();
    let rt = Runtime::start(Store(root), true).unwrap();
    let peer = Peer {
        port: device::Port {
            name: "COM7".into(),
            serial: "qa".into(),
            known: true,
        },
        log: vec![],
        inbox: VecDeque::new(),
        reject_config: false,
    };
    (rt, peer)
}
#[test]
fn regression_handshake_failed_after_flash() {
    let (rt, mut peer) = start("handshake");
    let b = &rt.bus;
    {
        let mut d = b.get();
        d.update.busy = true;
        d.update.expected = Some([0, 5, 3]);
    }
    peer.inbox
        .push_back(vec![Packet(TEST, b"0.5.3;P=1".to_vec())]);
    let fw = handshake(b, &mut peer).unwrap();
    peer.reject_config = true;
    let (_tx, rx) = mpsc::channel();
    assert!(connected(b, &mut peer, fw, &rx).is_err());
    let d = b.get();
    println!(
        "QA10 after TEST succeeded and SETTINGS failed, busy={} expected={:?} publishedFW={:?}",
        d.update.busy, d.update.expected, d.fw
    );
    assert!(d.update.busy && d.fw.is_none());
    drop(d);
    let mut deadline = Some(Instant::now());
    expire_verification(b, &mut deadline);
    let d = b.get();
    assert!(!d.update.busy && d.update.expected.is_none() && deadline.is_none());
}
#[test]
fn regression_hardware_profile_event() {
    let (rt, mut peer) = start("profile");
    let mut b = rt.bus.clone();
    let (media, m) = mpsc::channel();
    b.media = media;
    let (audio, a) = mpsc::channel();
    b.audio = audio;
    let (_tx, rx) = mpsc::channel();
    peer.inbox.push_back(vec![Packet(CONTROL, vec![10])]);
    let _ = connected(&b, &mut peer, [0, 5, 3], &rx);
    assert!(m.try_recv().is_err());
    let cycles = a.try_iter().filter(|v| matches!(v, Audio::Next)).count();

    assert_eq!(cycles, 1);
}
#[test]
fn regression_late_app_group() {
    let (rt, mut peer) = start("epoch");
    let mut b = rt.bus.clone();
    let (audio, a) = mpsc::channel();
    b.audio = audio;
    let (_tx, rx) = mpsc::channel();
    b.get().rows = vec![Row {
        key: "k3".into(),
        name: "Music".into(),
        kind: 3,
        id: 3,
        ..Default::default()
    }];
    peer.inbox.push_back(vec![
        Packet(INFO, vec![3, 0, 1, 1, 1]),
        Packet(VOLUME, vec![3, 70]),
        Packet(INFO, vec![1, 0, 1, 1, 1]),
    ]);
    let _ = connected(&b, &mut peer, [0, 5, 3], &rx);
    let Audio::Apply(_, Some(token)) = a.try_recv().unwrap() else {
        panic!("no packet")
    };
    assert_ne!(token, b.selection.load(Ordering::Acquire));
    println!("QA12 stale write invalidated by newer selection");
}
#[test]
fn regression_verify_wrong_version() {
    let (rt, mut peer) = start("wrong");
    let b = &rt.bus;
    {
        let mut d = b.get();
        d.update.busy = true;
        d.update.expected = Some([0, 5, 3]);
    }
    let (_tx, rx) = mpsc::channel();
    let _ = connected(b, &mut peer, [0, 5, 2], &rx);
    let d = b.get();
    assert!(!d.update.busy && d.update.status.contains("did not match"));
    println!("QA13 wrong firmware after reconnect reported");
}

#[test]
fn post_knob_change_delivered_after_device_suppression() {
    let mut rows = [Row {
        key: "chat".into(),
        name: "chat".into(),
        kind: 3,
        id: 3,
        volume: 50,
        ..Default::default()
    }];
    let mut sel = Selection::begin();
    sel.sync(&rows, Some((3, 0)), false);
    sel.intent(&rows, VOLUME, &[3, 70]).unwrap();
    rows[0].volume = 35;
    let mut emitted = Vec::new();
    for t in [200, 500, 600, 700] {
        if t >= DEVICE_SETTLE_MS {
            for p in sel.changes(&rows) {
                emitted.push((t, p))
            }
        }
    }
    assert_eq!(emitted, vec![(600, Packet(VOLUME, vec![3, 35]))]);
}

#[test]
fn protocol_mismatch_never_sends_settings() {
    let (rt, mut peer) = start("protocol");
    peer.inbox
        .push_back(vec![Packet(TEST, b"0.4.2;P=2".to_vec())]);
    let e = handshake(&rt.bus, &mut peer).unwrap_err();
    assert_eq!(e.downcast_ref::<Incompatible>().unwrap().0, [0, 4, 2]);
    assert!(peer.log.iter().all(|p| p.0 == TEST));
}
