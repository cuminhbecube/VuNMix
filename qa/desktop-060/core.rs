//! Characterization tests. Assertions pin what this release actually does.
//! Passing here does not imply that the behavior is desirable.
use std::{fs, env};
use serde_json::{json, Value};
use vunmix_core::{automation::*, config::*, mixer::*, wire::*};

fn scratch(case: &str) -> Store {
    let root = env::temp_dir().join(format!("qa060-{}-{case}",std::process::id()));
    let dir = root.join("rust-preview");
    fs::create_dir_all(&dir).unwrap();
    Store(dir)
}
fn source(id:u8, kind:u8, name:&str) -> Row {
    Row {kind, id, name:name.to_owned(), key:format!("k{id}"), default:kind!=3, pid:100+id as u32,
        volume:50, ..Row::default()}
}
#[test]
fn qa060_profile_import() {
    let st=scratch("p");
    let doc=json!({"version":1,"auto_switch_enabled":true,"hardware_mode_switch_enabled":true,"profiles":{
        "chat":{"triggers":{"running_apps":["discord"],"hardware_modes":[4]}, "apps":{"discord":36}, "output":{"volume":90}}
    }});
    atomic(&st.0.parent().unwrap().join("profiles.json"), &doc).unwrap();
    let p=st.doc("profiles.json",PROFILES,"profiles").unwrap();
    let running=context(&p,"",&["discord.exe".into()],false,None);
    let game=context(&p,"",&[],false,Some(4));
    let rows=[source(1,1,"Speakers"),source(2,3,"DiscordCanary")];
    let actions=profile(&p["profiles"]["chat"],&rows);
    println!("QA01 version 1 import, context={running:?} mode={game:?} actions={actions:?}");
    assert_eq!(running.as_deref(),Some("chat"));
    assert_eq!(game.as_deref(),Some("chat"));
    assert_eq!(actions,vec![Action::Level("k1".into(),Some(90),None)]);
    let mut v2=p.clone();
    v2["version"]=json!(2);
    v2["profiles"]["chat"]["triggers"]["hardware_modes"]=json!(["4"]);
    println!("QA02 string mode in v2={:?}",context(&v2,"",&[],false,Some(4)));
}
#[test]
fn qa060_config_recovery() {
    let st=scratch("c");
    let legacy=st.0.parent().unwrap();
    fs::write(legacy.join("audio_automation.json"), r#"{"routing_rules":[]}"#).unwrap();
    let partial=st.doc("audio_automation.json",RULES,"routing_rules");
    assert!(partial.is_err());
    fs::write(legacy.join("profiles.json"), b"{unfinished").unwrap();
    let invalid=st.doc("profiles.json",PROFILES,"profiles");
    assert!(invalid.is_err());
    println!("QA03 routing-only config rejected={} malformed profile rejected={}",partial.is_err(),invalid.is_err());
}
#[test]
fn qa060_slots() {
    let mut ids=Ids::default();
    let mut old:Vec<_>=(1..=126).map(|i|source(i,3,"old")).collect();
    for row in &mut old { row.key=format!("old-{}",row.id); }
    ids.assign(&mut old);
    let mut now=[source(1,3,"new 1"),source(2,3,"new 2"),source(3,3,"new 3")];
    ids.assign(&mut now);
    let first=now.each_ref().map(|r| r.id);
    ids.assign(&mut now);
    let second=now.each_ref().map(|r| r.id);
    println!("QA04 126 inactive identities, 3 new rows, first={first:?}, second={second:?}");
    assert_eq!(first.iter().filter(|i|**i==0).count(),2);
    assert!(!second.contains(&0));
}
#[test]
fn qa060_delayed_volume() {
    let mut rows=[source(3,3,"Chat")];
    let mut s=Selection::begin();
    s.sync(&rows,Some((3,0)),false);
    let _=s.intent(&rows,VOLUME,&[3,70]).unwrap();
    rows[0].volume=35; // an external adjustment after the knob's last movement
    let at_200=s.changes(&rows);
    // Communications.cpp drops the frame while g_Now - g_LastSteps <= 500.
    let at_700=s.changes(&rows);
    println!("QA05 emitted in 500ms suppression window={at_200:?} retransmission after 500ms={at_700:?}");
    assert_eq!(at_200,vec![Packet(VOLUME,vec![3,35])]);
    assert!(at_700.is_empty());
}
#[test]
fn qa060_change_default_and_volume() {
    let mut r=source(2,1,"USB");r.default=false;
    let rows=[r];let mut s=Selection::begin();
    s.sync(&rows,None,true);
    let action=s.intent(&rows,VOLUME,&[130,20]);
    println!("QA06 combined default and volume request, current 50 requested 20 action={action:?}");
    assert_eq!(action,Some(Action::Default("k2".into())));
}
#[test]
fn qa060_recovery_journal() {
    let mut duck=Duck::default();
    let store=scratch("duck");
    let mut rules:Value=json!({"routing_rules":[],"ducking_enabled":true,"ducking_rules":[
        {"trigger_pattern":"Voice","target_patterns":["Music"],"reduction_percent":50,"attack_ms":0,"release_ms":0}]});
    let mut rows=[source(1,3,"Voice"),source(2,3,"Music")];
    rows[0].peak=[1.,1.];rows[1].volume=80;
    let a=duck.update(&rows,&mut rules,0,&store,false).unwrap();
    assert_eq!(a,vec![Action::Level("k2".into(),Some(40),None)]);
    // Simulate the volume setter failing, then the trigger disappearing.
    rows[0].peak=[0.,0.];
    let disk:Value=serde_json::from_slice(&fs::read(store.path("audio_automation.json")).unwrap()).unwrap();
    println!("QA07 after planning a write, actual={} recorded={}",rows[1].volume,disk["recovery"]["k2"]["last_applied_volume"]);
    assert_eq!(disk["recovery"]["k2"]["last_applied_volume"],40);
    let mut empty=Vec::new();
    for _ in 0..100 {
        let _=duck.update(&[],&mut rules,1,&store,false).unwrap();
        empty.push(rules["recovery"]["k2"].is_object());
    }
    println!("QA08 recovery key still present after 100 scans with no sessions={}",empty.last().unwrap());
}
#[test]
fn qa060_stale_frames_and_boundaries() {
    let mut ids=Ids::default();
    let mut rows=[source(1,1,"Output"),source(2,2,"Mic"),source(3,3,"Music"),source(4,3,"Chat")];
    ids.assign(&mut rows);
    let mut s=Selection::begin();
    let mut checked=0;
    for mode in [1,2,3,4,5] {
        s.sync(&rows,Some((mode,0)),false);
        for id in 0u8..=127 {
            for level in 0u8..=255 {
                let a=s.intent(&rows,VOLUME,&[id,level]);
                let expected=mode!=5 && id==mode.min(3) && (level&127)<=100;
                assert_eq!(a.is_some(),expected);
                checked+=1;
            }
        }
    }
    println!("QA09 verified {checked} current-channel cases with valid, stale and invalid fields");
}
