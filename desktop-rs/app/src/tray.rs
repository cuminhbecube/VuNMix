use crate::{
    assets::LOGO,
    runtime::{Audio, Bus, Data, Device},
};
use eframe::egui::{Context, ViewportCommand};
use std::{
    sync::mpsc::{self, Receiver},
    time::Instant,
};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

fn item(id: &str, title: &str) -> MenuItem {
    MenuItem::with_id(id, title, true, None)
}
pub struct Tray {
    icon: TrayIcon,
    events: Receiver<String>,
    last: Instant,
    link: MenuItem,
    track: MenuItem,
    obs: MenuItem,
    studio_actions: Vec<MenuItem>,
    active: MenuItem,
    flags: Vec<(MenuItem, &'static str, &'static str)>,
    stats: MenuItem,
}
pub const FLAGS: [(&str, &str); 4] = [
    ("auto_switch_enabled", "Auto profiles"),
    ("hardware_mode_switch_enabled", "Profiles by device mode"),
    ("routing_enabled", "App routing"),
    ("ducking_enabled", "Audio ducking"),
];
pub fn open(ctx: &Context) {
    for cmd in [
        ViewportCommand::Visible(true),
        ViewportCommand::Minimized(false),
        ViewportCommand::Focus,
    ] {
        ctx.send_viewport_cmd(cmd)
    }
    ctx.request_repaint()
}
impl Tray {
    pub fn new(ctx: &Context, d: &Data) -> anyhow::Result<Self> {
        let root = Menu::new();
        let link = item("open", "VuNMix  0.6.2");
        root.append(&link)?;
        let profiles = Submenu::new("Audio profiles", true);
        let active = item("audio", "Mixer");
        profiles.append(&active)?;
        for p in d.profiles["profiles"]
            .as_object()
            .into_iter()
            .flat_map(|v| v.keys())
        {
            profiles.append(&item(&format!("profile/{p}"), p))?
        }
        profiles.append(&item("next", "Next profile"))?;
        root.append(&profiles)?;
        let rules = Submenu::new("Automation", true);
        let mut flags = vec![];
        for (id, label) in FLAGS {
            let i = item(id, label);
            rules.append(&i)?;
            flags.push((i, id, label))
        }
        rules.append(&item("rules", "Open automation rules"))?;
        root.append(&rules)?;
        let media = Submenu::new("Media", true);
        let track = item("open", "No media");
        media.append(&track)?;
        for (id, title) in [
            ("prev", "Previous"),
            ("play", "Play / Pause"),
            ("skip", "Next"),
            ("stop", "Stop"),
        ] {
            media.append(&item(id, title))?
        }
        root.append(&media)?;
        let studio = Submenu::new("OBS Studio", true);
        let obs = item("open", "OBS offline");
        studio.append(&obs)?;
        let mut studio_actions = vec![];
        for (id, title) in [
            ("stream", "Start / stop streaming"),
            ("record", "Start / stop recording"),
            ("mic", "Mute microphone"),
            ("desktop", "Mute desktop"),
            ("scene", "Next scene"),
        ] {
            let entry = item(id, title);
            studio.append(&entry)?;
            studio_actions.push(entry);
        }
        root.append(&studio)?;
        let stats = item("open", "System");
        root.append(&stats)?;
        root.append(&PredefinedMenuItem::separator())?;
        for (id, title) in [
            ("open", "Open VuNMix"),
            ("settings", "Settings"),
            ("updates", "Check for updates"),
            ("connect", "Reconnect"),
            ("copy", "Copy diagnostics"),
            ("logs", "Open log folder"),
            ("exit", "Exit"),
        ] {
            root.append(&item(id, title))?
        }
        let image = image::load_from_memory(LOGO)?
            .resize_exact(32, 32, image::imageops::FilterType::Lanczos3)
            .to_rgba8();
        let icon = TrayIconBuilder::new()
            .with_icon(tray_icon::Icon::from_rgba(image.into_raw(), 32, 32)?)
            .with_menu(Box::new(root))
            .with_menu_on_left_click(false)
            .with_tooltip("VuNMix")
            .build()?;
        let (tx, events) = mpsc::channel();
        let click = tx.clone();
        let cx = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |e| {
            if matches!(
                e,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                let _ = click.send("open".into());
                open(&cx)
            }
        }));
        let cx = ctx.clone();
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            let _ = tx.send(e.id.0);
            cx.request_repaint()
        }));
        Ok(Self {
            icon,
            events,
            last: Instant::now(),
            link,
            track,
            obs,
            studio_actions,
            active,
            flags,
            stats,
        })
    }
    pub fn refresh(&mut self, d: &Data) {
        if self.last.elapsed().as_millis() < 950 {
            return;
        }
        self.last = Instant::now();
        let _ = self.icon.set_tooltip(Some(format!("VuNMix · {}", d.link)));
        self.link.set_text(format!("VuNMix 0.6.2 · {}", d.link));
        self.active.set_text(format!(
            "Active · {}",
            d.profiles["active_profile"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("Manual")
        ));
        self.track.set_text(if d.track.title.is_empty() {
            "No media".into()
        } else {
            format!(
                "{} · {} / {} s  {}",
                d.track.title,
                d.track.pos,
                d.track.duration,
                if d.track.artwork.is_some() { "Art" } else { "" }
            )
        });
        self.obs.set_text(d.obs.label());
        let labels = [
            if d.obs.streaming {
                "Stop streaming"
            } else {
                "Start streaming"
            },
            if d.obs.recording {
                "Stop recording"
            } else {
                "Start recording"
            },
            if d.obs.mic {
                "Unmute microphone"
            } else {
                "Mute microphone"
            },
            if d.obs.desktop {
                "Unmute desktop"
            } else {
                "Mute desktop"
            },
            "Next scene",
        ];
        for (entry, label) in self.studio_actions.iter().zip(labels) {
            entry.set_text(label);
            entry.set_enabled(d.obs.connected);
        }
        if let Some(asset) = &d.update.desktop {
            self.link.set_text(format!(
                "Update available · {}",
                crate::updates::display(asset.v)
            ))
        }

        self.stats.set_text(format!(
            "CPU {}% · RAM {}%",
            d.stats.first().unwrap_or(&0),
            d.stats.get(4).unwrap_or(&0)
        ));
        for (i, key, label) in &self.flags {
            i.set_text(format!(
                "{label}   {}",
                if d.rules[*key] == true || d.profiles[*key] == true {
                    "On"
                } else {
                    "Off"
                }
            ))
        }
    }
    pub fn drain(&self) -> Vec<String> {
        self.events.try_iter().collect()
    }
}
pub fn dispatch(b: &Bus, ctx: &Context, id: &str) {
    if let Some(name) = id.strip_prefix("profile/") {
        let _ = b.audio.send(Audio::Profile(name.into()));
        return;
    }
    if FLAGS.iter().any(|(k, _)| *k == id) {
        if let Err(e) = b.toggle(id) {
            b.note(e.to_string())
        }
        return;
    }
    match id {
        "connect" => {
            let _ = b.device.send(Device::Reconnect);
        }
        "next" => {
            let _ = b.audio.send(Audio::Next);
        }
        "prev" | "play" | "skip" | "stop" => {
            let _ = b.media.send(match id {
                "play" => 1,
                "skip" => 2,
                "prev" => 3,
                _ => 4,
            });
        }
        "stream" | "record" | "mic" | "desktop" | "scene" => {
            if b.get().obs.connected {
                let _ = b.obs.send(id.into());
            }
        }
        "copy" => {
            ctx.copy_text(b.report());
            b.note("Diagnostics copied")
        }
        "logs" => {
            let _ = std::process::Command::new("explorer.exe")
                .arg(&b.store.0)
                .spawn();
        }
        "profiles" | "rules" => {
            let file = if id == "profiles" {
                "profiles.json"
            } else {
                "audio_automation.json"
            };
            let _ = std::process::Command::new("notepad.exe")
                .arg(b.store.path(file))
                .spawn();
        }
        _ => (),
    }
}
