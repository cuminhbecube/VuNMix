pub const CLOCKS: [&str; 16] = [
    "Neon Digital",
    "Minimal",
    "Flip Cards",
    "Analog",
    "Orbit",
    "Binary",
    "Terminal",
    "Retro LCD",
    "Nixie",
    "Word Clock",
    "Pixel Art",
    "Dot Matrix",
    "ClockClock",
    "Barcode",
    "Polygon",
    "Math Clock",
];
pub const THEMES: [&str; 16] = [
    "Classic",
    "Windows Dark",
    "Studio",
    "Paper",
    "Orbit",
    "Pixel",
    "Blocks",
    "Terminal",
    "Focus",
    "Fader",
    "Cassette",
    "Dot Grid",
    "Duo",
    "Scope",
    "Dial",
    "Queue",
];
pub const LEDS: [&str; 17] = [
    "Color Wave",
    "Rainbow",
    "Meteor",
    "Twinkle",
    "Breathe",
    "Confetti",
    "Fire",
    "Ocean",
    "Lava",
    "Scanner",
    "Theater Chase",
    "Running Lights",
    "Gradient",
    "Sparkle",
    "Aurora",
    "Off",
    "LED Test 0-9",
];
pub const SCENES: [&str; 7] = [
    "Output", "Input", "App", "Game", "Health", "Select", "Offline",
];
pub const LOGO: &[u8] = include_bytes!("../../../desktop/assets/logo.png");
const FRAMES: [(&[u8], &[u8]); 16] = [
    (
        include_bytes!("../../../desktop/assets/device_themes/classic.png"),
        include_bytes!("../../../desktop/assets/device_themes/classic_scenes.png"),
    ),
    (
        include_bytes!("../../../desktop/assets/device_themes/windows_dark.png"),
        include_bytes!("../../../desktop/assets/device_themes/windows_dark_scenes.png"),
    ),
    (
        include_bytes!("../../../desktop/assets/device_themes/studio.png"),
        include_bytes!("../../../desktop/assets/device_themes/studio_scenes.png"),
    ),
    (
        include_bytes!("../../../desktop/assets/device_themes/paper.png"),
        include_bytes!("../../../desktop/assets/device_themes/paper_scenes.png"),
    ),
    (
        include_bytes!("../../../desktop/assets/device_themes/orbit.png"),
        include_bytes!("../../../desktop/assets/device_themes/orbit_scenes.png"),
    ),
    (
        include_bytes!("../../../desktop/assets/device_themes/pixel.png"),
        include_bytes!("../../../desktop/assets/device_themes/pixel_scenes.png"),
    ),
    (
        include_bytes!("../../../desktop/assets/device_themes/blocks.png"),
        include_bytes!("../../../desktop/assets/device_themes/blocks_scenes.png"),
    ),
    (
        include_bytes!("../../../desktop/assets/device_themes/terminal.png"),
        include_bytes!("../../../desktop/assets/device_themes/terminal_scenes.png"),
    ),
    (
        include_bytes!("../../../desktop/assets/device_themes/focus.png"),
        include_bytes!("../../../desktop/assets/device_themes/focus_scenes.png"),
    ),
    (
        include_bytes!("../../../desktop/assets/device_themes/fader.png"),
        include_bytes!("../../../desktop/assets/device_themes/fader_scenes.png"),
    ),
    (
        include_bytes!("../../../desktop/assets/device_themes/cassette.png"),
        include_bytes!("../../../desktop/assets/device_themes/cassette_scenes.png"),
    ),
    (
        include_bytes!("../../../desktop/assets/device_themes/dot_grid.png"),
        include_bytes!("../../../desktop/assets/device_themes/dot_grid_scenes.png"),
    ),
    (
        include_bytes!("../../../desktop/assets/device_themes/duo.png"),
        include_bytes!("../../../desktop/assets/device_themes/duo_scenes.png"),
    ),
    (
        include_bytes!("../../../desktop/assets/device_themes/scope.png"),
        include_bytes!("../../../desktop/assets/device_themes/scope_scenes.png"),
    ),
    (
        include_bytes!("../../../desktop/assets/device_themes/dial.png"),
        include_bytes!("../../../desktop/assets/device_themes/dial_scenes.png"),
    ),
    (
        include_bytes!("../../../desktop/assets/device_themes/queue.png"),
        include_bytes!("../../../desktop/assets/device_themes/queue_scenes.png"),
    ),
];
pub fn theme(id: usize, scene: usize) -> image::RgbImage {
    let (file, sheet) = FRAMES[id];
    let bytes = if scene == 0 { file } else { sheet };
    let image = image::load_from_memory(bytes).unwrap();
    if scene == 0 {
        image.to_rgb8()
    } else {
        image
            .crop_imm(0, (scene as u32 - 1) * 240, 320, 240)
            .to_rgb8()
    }
}
#[test]
fn every_device_scene() {
    for i in 0..16 {
        for j in 0..7 {
            assert_eq!(theme(i, j).dimensions(), (320, 240))
        }
    }
}
