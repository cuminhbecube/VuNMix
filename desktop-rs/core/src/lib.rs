pub mod automation;
pub mod config;
pub mod mixer;
pub mod wire;
pub const FIRMWARE: &str = "0.5.3";
pub const PROTOCOL: u8 = 1;
pub fn version(s: &str) -> Option<[u32; 3]> {
    let mut v = s.trim().trim_start_matches('v').split('.');
    let parsed = [
        v.next()?.parse().ok()?,
        v.next()?.parse().ok()?,
        v.next()?.parse().ok()?,
    ];
    v.next().is_none().then_some(parsed)
}
