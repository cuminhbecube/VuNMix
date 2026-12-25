//! Fixtures for isolated --smoke-test captures only. No writes to the service bus.
use super::*;
pub(super) fn case(smoke: bool) -> Option<String> {
    if smoke && std::env::var_os("VUNMIX_CI_SERVICES").is_none() {
        std::env::var("VUNMIX_UI_CASE").ok()
    } else {
        None
    }
}
pub(super) fn fixture(d: &mut Data) {
    d.link = "Connected · COM7".into();
    d.fw = Some([0, 5, 3]);
    d.theme = "Settings synced".into();
    d.weather = "Hanoi   24 °C".into();
    d.ports = vec!["COM7".into()];
    d.port = Some(vunmix_windows::device::Port {
        name: "COM7".into(),
        serial: "UI-DEMO".into(),
        known: true,
    });
    d.profiles["active_profile"] = "Gaming".into();
    d.track.title = "Night Drive".into();
    d.track.artist = "VuNMix Studio".into();
    d.track.pos = 78;
    d.track.duration = 212;
    d.track.playing = true;
    d.obs.connected = true;
    d.obs.scene = "Studio".into();
    for (kind, name, volume, default, muted, peak) in [
        (1, "Speakers (Realtek USB Audio)", 68, true, false, 0.17),
        (1, "Headphones (USB DAC)", 42, false, false, 0.06),
        (1, "DisplayPort Monitor Audio", 75, false, false, 0.),
        (1, "Wireless Headset", 54, false, true, 0.),
        (2, "Microphone (USB Audio)", 82, true, false, 0.034),
        (3, "Spotify", 56, false, false, 0.09),
        (3, "Discord", 70, false, false, 0.03),
        (3, "Browser", 40, false, false, 0.),
    ] {
        d.rows.push(Row {
            key: name.into(),
            name: name.into(),
            kind,
            volume,
            default,
            muted,
            peak: [peak, peak * 0.74],
            ..Default::default()
        })
    }
}
