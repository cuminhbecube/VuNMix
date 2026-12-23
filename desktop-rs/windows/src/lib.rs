pub mod audio;
pub mod device;
pub mod host;
pub mod media;
pub mod policy;
pub const MUTEX: &str = r"Local\VuNMixDesktopSingleton";

#[test]
fn singleton_stops_a_second_instance_and_releases() {
    let name = format!(r"Local\VuNMix-Test-{}", std::process::id());
    let lock = host::Lock::take(&name).unwrap();
    assert!(host::Lock::take(&name).is_err());
    drop(lock);
    assert!(host::Lock::take(&name).is_ok());
}

#[test]
fn native_mixer_read_only() {
    let _com = host::Apartment::enter().unwrap();
    let mut mixer = audio::Mixer::default();
    for _ in 0..3 {
        mixer.scan(&[]).unwrap();
        mixer.sample(None);
        assert!(mixer.rows.iter().all(|r| r.volume <= 100));
    }
    println!(
        "Windows Core Audio sources on this host = {}",
        mixer.rows.len()
    );
}
