use serde_json::{json, Value};
use vunmix_core::{automation::*, config::*, mixer::*, wire::*};
fn vectors() -> Value {
    serde_json::from_str(include_str!("wire.json")).unwrap()
}
fn sample(i: usize) -> Vec<u8> {
    serde_json::from_value(vectors()["samples"][i][1].clone()).unwrap()
}
#[test]
fn legacy_packets_every_split() {
    for c in 1..=25 {
        let p = Packet(c, (0..((c as usize * 17) % 65) as u8).collect());
        let raw = p.encode().unwrap();
        assert_eq!(json!(raw), vectors()["frames"][c as usize - 1]);
        for i in 0..=raw.len() {
            let mut decoder = Parser::default();
            let mut out = decoder.feed(&raw[..i]);
            out.extend(decoder.feed(&raw[i..]));
            assert_eq!(out.as_slice(), std::slice::from_ref(&p))
        }
    }
}
#[test]
fn corrupt_stream_resyncs() {
    let raw = Packet(2, vec![]).encode().unwrap();
    let mut bad = raw.clone();
    bad[4] ^= 1;
    let mut decoder = Parser::default();
    assert!(decoder.feed(&[0, 165, 90, 1, 255, 165]).is_empty());
    assert_eq!(decoder.feed(&[bad, raw.clone(), raw].concat()).len(), 2);
    assert!(Packet(7, vec![0; 65]).encode().is_err());
}
#[test]
fn identity() {
    assert_eq!(greeting(b"0.5.3;P=1"), Some([0, 5, 3]));
    for v in ["0.5.3", "0.5.3;P=2", "test;P=1", "v1;P=1"] {
        assert_eq!(greeting(v.as_bytes()), None)
    }
}
#[test]
fn settings_legacy() {
    for i in 0..16 {
        let s = Settings {
            clock_style: i,
            led_brightness: i * 17,
            ..Settings::default()
        };
        assert_eq!(s.pack([0, 5, 3]), sample(i as usize));
        assert_eq!(s.led(), s.pack([0, 5, 3])[5..18]);
        if i >= 8 {
            assert_eq!(s.pack([0, 4, 20])[3..5], [1, 0])
        }
    }
}
#[test]
fn text_and_icons() {
    let r = Row {
        name: "Trình phát âm thanh Tiếng Việt".into(),
        id: 89,
        volume: 88,
        default: true,
        muted: true,
        ..Default::default()
    };
    assert_eq!(r.session(), sample(16));
    let mut icon_data = vec![0; 480];
    icon_data.extend(0..32);
    let wire = icon(3, &icon_data);
    assert_eq!(wire.len(), 10);
    assert_eq!(wire[9].1, sample(17));
    assert_eq!(
        media(
            true,
            52,
            96,
            "Bài hát rất dài – Ánh sáng giữa thành phố",
            "Hà Nội"
        )
        .1,
        sample(18)
    );
}
#[test]
fn extended_theme_requires_correct_ack() {
    for id in 0..16 {
        let mut t = Theme::default();
        t.sync([0, 5, 3], Some(id));
        assert_eq!(t.poll(0), Some(Packet(EXT, vec![0, 0, 1, 0])));
        t.ack(EXT, &[2, 0, 0, 0, 255, 255, 2]);
        assert_eq!(t.confirmed, None);
        t.ack(EXT, &[1, 0, 0, 0, 255, 255, 2]);
        if id > 0 {
            assert_eq!(t.poll(5), Some(Packet(EXT, vec![1, id, 2, 0])));
            t.ack(EXT, &[2, 0, 1, id, 255, 255, 2]);
            assert!(t.status.contains("wake"))
        }
        assert_eq!(t.confirmed, Some(id));
        assert!(t.poll(5000).is_none());
    }
}
#[test]
fn follow_device_and_legacy() {
    for id in [None, Some(15)] {
        let mut t = Theme::default();
        t.sync([0, 5, 0], id);
        assert_eq!(t.poll(0).unwrap().0, THEME);
        t.ack(THEME, &[1, 0, 0, 3, 255, 1]);
        assert_eq!(t.confirmed, Some(3));
        assert_eq!(t.poll(5000), None)
    }
}
fn rows() -> Vec<Row> {
    (1u8..=4)
        .map(|i| Row {
            kind: i.min(3),
            key: i.to_string(),
            id: i,
            name: format!("Source {i}"),
            volume: 70,
            default: i <= 2,
            ..Default::default()
        })
        .collect()
}
#[test]
fn navigation_never_targets_master() {
    let r = rows();
    let mut s = Selection::begin();
    for _ in 0..50 {
        for k in [1, 3, 4] {
            s.sync(&r, Some((k, 0)), false);
            assert_eq!(s.intent(&r, 9, &[if k == 1 { 3 } else { 1 }, 90]), None);
            assert_eq!(s.intent(&r, 11, &[1, 90]), None)
        }
    }
    s.sync(&r, Some((3, 0)), false);
    assert_eq!(s.intent(&r[..2], 9, &[3, 99]), None)
}
#[test]
fn game_a_b_independent() {
    let r = rows();
    let mut s = Selection::begin();
    s.sync(&r, Some((4, 0)), false);
    s.alternate(&r, &r[2].session());
    s.sync(&r, Some((4, 1)), false);
    assert_eq!(
        s.intent(&r, 10, &[3, 128 + 43]),
        Some(Action::Level("3".into(), Some(43), Some(true)))
    );
    assert_eq!(
        s.intent(&r, 9, &[4, 77]),
        Some(Action::Level("4".into(), Some(77), Some(false)))
    );
    assert!(s.intent(&r, 10, &[4, 81]).is_none());
    s.alternate(&r, &[0; 32]);
    assert!(s.intent(&r, 10, &[3, 45]).is_none());
    s.sync(&r, Some((1, 0)), false);
    assert!(s.intent(&r, 10, &[3, 52]).is_none());
}
#[test]
fn default_is_explicit() {
    let mut r = rows();
    r[0].default = false;
    let mut s = Selection::begin();
    s.sync(&r, None, true);
    assert_eq!(
        s.intent(&r, 9, &[129, 40]),
        Some(Action::LevelAndDefault("1".into(), 40, false))
    );
}
#[test]
fn never_alias_overflow_or_reorder() {
    let mut r: Vec<_> = (0..150)
        .map(|i| Row {
            key: i.to_string(),
            ..Row::default()
        })
        .collect();
    let mut ids = Ids::default();
    ids.assign(&mut r);
    r.reverse();
    ids.assign(&mut r);
    let mut n: Vec<_> = r
        .iter()
        .filter_map(|r| (r.id > 0).then_some(r.id))
        .collect();
    n.sort();
    assert_eq!(n, (1..=127).collect::<Vec<_>>());
    assert_eq!(r[149].id, 1)
}
#[test]
fn opt_in_profiles_only() {
    let mut p: Value = serde_json::from_str(PROFILES).unwrap();
    assert_eq!(context(&p, "game", &[], true, None), None);
    p["auto_switch_enabled"] = json!(true);
    assert_eq!(
        context(&p, "game", &[], true, None).as_deref(),
        Some("Streaming")
    );
    assert_eq!(
        context(&p, "game", &[], false, None).as_deref(),
        Some("Gaming")
    );
    assert_eq!(context(&p, "game", &[], false, Some(4)), None);
}
#[test]
fn matching_and_routing() {
    let p = json!({"routing_enabled":true,"routing_rules":[{"app_pattern":"Source 3","device_pattern":"Source 1"}]});
    let mut r = rows();
    r[2].pid = 123;
    assert_eq!(routes(&p, &r), vec![Action::Route("3".into(), "1".into())]);
    r.push(r[0].clone());
    assert!(routes(&p, &r).is_empty());
    assert!(matches("Spotify.exe", "spot*"))
}
#[test]
fn db_curve() {
    assert_eq!(smooth(0, 1.), 18);
    assert_eq!(smooth(70, 0.), 65);
    assert_eq!(smooth(0, 0.001), 0)
}
#[test]
fn config_migration_idempotent() {
    let base = std::env::temp_dir().join(format!("migration-{}", std::process::id()));
    let store = Store(base.join("rust-preview"));
    std::fs::create_dir_all(&store.0).unwrap();
    let legacy = base.join("config.json");
    let data = br#"{"run_on_startup":true,"auto_update_enabled":true,"auto_firmware_update_enabled":true,"com_port":"COM4","favorite_apps":["Music"],"settings":{"clock_style":15}}"#;
    std::fs::write(&legacy, data).unwrap();
    let mut cfg = store.config().unwrap();
    assert_eq!(cfg.settings.clock_style, 15);
    assert_eq!(cfg.com_port, "COM4");
    assert!(cfg.run_on_startup && cfg.auto_update_enabled && !cfg.auto_firmware_update_enabled);
    assert_eq!(
        std::fs::read(store.path("config.json.pre-rust")).unwrap(),
        data
    );
    cfg.com_port = "COM5".into();
    cfg.auto_update_enabled = true;
    atomic(&store.path("config.json"), &cfg).unwrap();
    assert_eq!(store.config().unwrap(), cfg);
    assert_eq!(std::fs::read(&legacy).unwrap(), data);
    std::fs::remove_dir_all(base).unwrap()
}
#[test]
fn duck_restore_preserves_manual_mute() {
    let dir = std::env::temp_dir().join(format!("duck-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Store(dir.clone());
    let mut r = rows();
    r[2].peak = [1.; 2];
    r[3].muted = true;
    let mut d = Duck::default();
    let mut rules = json!({"ducking_enabled":true,"ducking_rules":[{"trigger_pattern":"Source 3","target_patterns":["Source 4"],"attack_ms":0}],"recovery":{}});
    assert_eq!(
        d.update(&r, &mut rules, 0, &store, false).unwrap(),
        vec![Action::Level("4".into(), Some(35), None)]
    );
    assert_eq!(rules["recovery"]["4"]["last_applied_volume"], 70);
    d.confirm(&mut rules, &store, &[("4".into(), Some(35))])
        .unwrap();
    assert_eq!(rules["recovery"]["4"]["last_applied_volume"], 35);
    r[3].volume = 35;
    assert_eq!(
        Duck::default()
            .update(&r, &mut rules, 1, &store, true)
            .unwrap(),
        vec![Action::Level("4".into(), Some(70), None)]
    );
    r[3].volume = 28;
    assert!(d
        .update(&r, &mut rules, 1, &store, true)
        .unwrap()
        .is_empty());
    std::fs::remove_dir_all(dir).unwrap()
}
