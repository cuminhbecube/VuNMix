#[test]
fn upgrade_061() {
    use crate::runtime::Runtime;
    use vunmix_core::config::Store;
    let live = std::env::var_os("VUNMIX_LIVE").is_some();
    let records: Vec<Value> = if live {
        catalog().unwrap()
    } else {
        serde_json::from_slice(&fs::read(std::env::var("VUNMIX_FEED").unwrap()).unwrap()).unwrap()
    };
    let asset = records.iter()
        .filter_map(|r| Asset::parse(r, true))
        .filter(|a| Some(a.v) > version(env!("CARGO_PKG_VERSION")))
        .max_by_key(|a| a.v).unwrap();
    assert_eq!(env!("CARGO_PKG_VERSION"), "0.6.0");
    assert_eq!(asset.v, [0, 6, 1]);
    assert_eq!(asset.name, "VuNMix-Windows-Setup-0.6.1.exe");
    assert!(records.iter().filter_map(|r|Asset::parse(r,false)).all(|a|a.v!=[0,6,1]));
    if live {
        let dir=std::env::temp_dir().join("vunmix-legacy-check");
        fs::create_dir_all(&dir).unwrap();
        let rt=Runtime::start(Store(dir),true).unwrap();
        let (file,digest)=asset.download(&rt.bus).unwrap();
        assert_eq!(digest, std::env::var("EXPECTED_SETUP").unwrap());
        println!("Rust 0.6.0 live download {} SHA256 {}",file.display(),digest);
        assert!(records.iter().filter_map(|r|Asset::parse(r,false)).any(|a|a.v==[0,5,3]));
    }
    println!("Rust 0.6.0 -> {:?} with firmware {}", asset.v, FIRMWARE);
}
