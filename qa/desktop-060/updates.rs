use super::*;
use crate::runtime::Runtime;
use vunmix_core::config::Store;

#[test]
fn qa060_release_filter() {
    let feed: Vec<Value>=serde_json::from_str(include_str!("releases.json")).unwrap();
    let pre=&feed[0];let stable=&feed[1];
    assert!(Asset::parse(pre,true).is_none());
    assert_eq!(Asset::parse(stable,false).unwrap().v,[0,5,3]);
    assert_eq!(Asset::parse(stable,true).unwrap().v,[0,5,3]);
    let mut wrong=pre.clone();
    wrong["prerelease"]=Value::Bool(false);
    assert!(Asset::parse(&wrong,true).is_none());
    let mut future:Value=serde_json::from_str(&wrong.to_string().replace("desktop-v0.6.0","v0.6.1").replace("0.6.0","0.6.1")).unwrap();
    assert_eq!(Asset::parse(&future,true).unwrap().v,[0,6,1]);
    assert!(Asset::parse(&future,false).is_none());
    future["draft"]=Value::Bool(true);
    assert!(Asset::parse(&future,true).is_none());
    println!("QA14 desktop-v0.6.0 ignored, stable v0.6.1 PC-only simulation accepted, firmware pinned to 0.5.3");
}
#[test]
fn qa060_live_catalog_read_only() {
    let root=std::env::temp_dir().join(format!("vu-qa-download-{}",std::process::id())).join("preview");
    fs::create_dir_all(&root).unwrap();
    let rt=Runtime::start(Store(root.clone()),true).unwrap();
    let records=catalog().expect("read-only GitHub catalog");
    let pc=records.iter().filter_map(|r|Asset::parse(r,true)).max_by_key(|a|a.v).unwrap();
    let fw=records.iter().filter_map(|r|Asset::parse(r,false)).find(|a|a.v==[0,5,3]).unwrap();
    println!("QA15 live catalog count={} latest eligible desktop={:?} compatible firmware={:?}",records.len(),pc.v,fw.v);
    let (bin,digest)=fw.download(&rt.bus).unwrap();
    assert_eq!(digest,PIN);
    println!("QA16 verified firmware download bytes={} no device opened",fs::metadata(bin).unwrap().len());
    fs::remove_dir_all(root).unwrap();
}
