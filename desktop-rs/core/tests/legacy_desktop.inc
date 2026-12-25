#[test]
fn upgrade_to_stable() {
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
    let client = env!("CARGO_PKG_VERSION");
    assert_eq!(client, std::env::var("VUNMIX_FROM").unwrap());
    assert!(matches!(client,"0.6.0" | "0.6.1"));
    assert_eq!(asset.v, [0, 6, 2]);
    assert_eq!(asset.name, "VuNMix-Windows-Setup-0.6.2.exe");
    assert!(records.iter().filter_map(|r|Asset::parse(r,false)).all(|a|a.v!=[0,6,2]));
    if live {
        let dir=std::env::temp_dir().join(format!("vunmix-legacy-check-{client}"));
        fs::create_dir_all(&dir).unwrap();
        let rt=Runtime::start(Store(dir),true).unwrap();
        let (file,digest)=asset.download(&rt.bus).unwrap();
        assert_eq!(digest, std::env::var("EXPECTED_SETUP").unwrap());
        println!("Rust {client} live download {} SHA256 {}",file.display(),digest);
        assert!(records.iter().filter_map(|r|Asset::parse(r,false)).any(|a|a.v==[0,5,3]));
    }
    assert_eq!(FIRMWARE, "0.5.3");
    println!("Rust {client} -> {:?} with firmware {}", asset.v, FIRMWARE);
}
