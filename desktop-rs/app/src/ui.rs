use crate::{
    assets::{CLOCKS, LEDS, LOGO, SCENES, THEMES},
    clock,
    runtime::{Audio, Data, Device, Runtime},
    tray::{self, Tray},
    updates::{self, display, Task},
};
use chrono::{Local, Timelike};
use eframe::egui::{Frame, *};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use vunmix_core::{
    config::Config,
    mixer::{Action, Row},
};
use vunmix_windows::host;
const NAV: [&str; 6] = [
    "Overview", "Audio", "Clock", "Device", "Updates", "Settings",
];
const NAV_TAG: [&str; 6] = [
    "Audio, playback and device status",
    "Windows mixer, profiles and streaming",
    "Standby clock · 16 styles",
    "Display, lighting and hardware controls",
    "Desktop and device versions",
    "Windows preferences",
];
const MODES: [&str; 4] = ["Output", "Input", "Applications", "Game Mixer"];
const COLORS: [&str; 3] = ["Graphite", "Light", "High contrast"];
mod design;
mod review;
use design::*;
fn meter(ui: &mut Ui, row: &Row) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.), Sense::hover());
    for (channel, peak) in row.peak.iter().enumerate() {
        let n = if row.muted || *peak <= 0.001 {
            0
        } else {
            ((60. + 20. * peak.log10()).clamp(0., 60.) * 0.7).round() as usize
        };
        let dx = rect.width() / 42.;
        for i in 0..42 {
            let c = if i >= n {
                ui.visuals().extreme_bg_color
            } else if i > 38 {
                rgb(0xff655d)
            } else if i > 31 {
                rgb(0xfcc059)
            } else {
                rgb(0x51dcb1)
            };
            ui.painter().rect_filled(
                Rect::from_min_size(
                    rect.min + vec2(i as f32 * dx, channel as f32 * 5.),
                    vec2((dx - 1.).max(1.), 3.),
                ),
                1,
                c,
            );
        }
    }
}
struct Control {
    rt: Runtime,
    tray: Tray,
    draft: Config,
    save_error: Option<String>,
    logo: TextureHandle,
    app_icons: HashMap<String, TextureHandle>,
    thumbs: HashMap<(bool, usize, usize), TextureHandle>,
    page: usize,
    audio_page: usize,
    mode: usize,
    scene: usize,
    sub: usize,
    clock_page: usize,
    device_page: usize,
    second: u32,
    profile: String,
    favorite: String,
    notified: Option<[u32; 3]>,
    preview_theme: Option<usize>,
    collapsed: bool,
    hidden: bool,
    exit: bool,
    local: String,
    confirm: Option<(Task, updates::Target)>,
    chosen: usize,
    smoke: bool,
    palette_shot: usize,
    frames: usize,
    shot_pending: bool,
    last_shot: Instant,
    preview: Option<(u64, Instant)>,
}
impl Control {
    fn new(
        cc: &eframe::CreationContext<'_>,
        rt: Runtime,
        smoke: bool,
        hidden: bool,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let d = rt.bus.get().clone();
        let ctx = &cc.egui_ctx;
        fonts(ctx);
        theme(ctx, &d.cfg.desktop_palette);
        let im = image::load_from_memory(LOGO)?
            .resize_exact(96, 96, image::imageops::FilterType::Lanczos3)
            .to_rgba8();
        let logo = ctx.load_texture(
            "VuNMix",
            ColorImage::from_rgba_unmultiplied([96, 96], &im),
            TextureOptions::LINEAR,
        );
        let tray = Tray::new(ctx, &d)?;
        let clock_page = d.cfg.settings.clock_style as usize / 8;
        let device_page = d.cfg.device_theme_id.unwrap_or_default() as usize / 8;
        Ok(Self {
            rt,
            tray,
            draft: d.cfg,
            save_error: None,
            logo,
            thumbs: HashMap::new(),
            app_icons: HashMap::new(),
            page: 0,
            audio_page: 0,
            mode: 0,
            scene: 0,
            sub: 0,
            clock_page,
            device_page,
            second: 99,
            profile: String::new(),
            favorite: String::new(),
            notified: None,
            preview_theme: None,
            collapsed: false,
            hidden,
            exit: false,
            local: String::new(),
            confirm: None,
            chosen: 0,
            smoke,
            palette_shot: 0,
            frames: 0,
            shot_pending: false,
            last_shot: Instant::now(),
            preview: None,
        })
    }
    fn texture(&mut self, ui: &Ui, clock: bool, index: usize) -> TextureId {
        let scene = if clock { 0 } else { self.scene };
        let now = Local::now();
        if clock && self.second != now.second() {
            self.second = now.second();
            self.thumbs.retain(|(clock, _, _), _| !*clock)
        }
        self.thumbs
            .entry((clock, index, scene))
            .or_insert_with(|| {
                let data = if clock {
                    clock::render(
                        index,
                        now.hour() as i32,
                        now.minute() as i32,
                        now.second() as i32,
                    )
                } else {
                    crate::assets::theme(index, scene).into_raw()
                };
                ui.ctx().load_texture(
                    format!("preview-{clock}-{index}-{scene}"),
                    ColorImage::from_rgb([320, 240], &data),
                    TextureOptions::LINEAR,
                )
            })
            .id()
    }
    fn row(&mut self, ui: &mut Ui, r: &Row, tag: &str, full: bool) {
        let bus = &self.rt.bus;
        ui.push_id((&r.key, tag), |ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            ui.spacing_mut().interact_size.y = 22.;
            let (symbol, c) = match r.kind {
                1 => (OUTPUT, accent(ui)),
                2 => (INPUT, mint(ui)),
                _ => (APPS, purple(ui)),
            };

            ui.horizontal(|ui| {
                if let Some(icon) = r.image.as_ref().filter(|v| v.len() == 512) {
                    let image = self.app_icons.entry(r.key.clone()).or_insert_with(|| {
                        let rgb: Vec<_> = icon
                            .chunks(2)
                            .flat_map(|pixel| {
                                let c = u16::from_le_bytes([pixel[0], pixel[1]]);
                                [
                                    ((c >> 8) & 248) as u8,
                                    ((c >> 3) & 252) as u8,
                                    ((c << 3) & 248) as u8,
                                ]
                            })
                            .collect();
                        ui.ctx().load_texture(
                            &r.key,
                            ColorImage::from_rgb([16, 16], &rgb),
                            TextureOptions::LINEAR,
                        )
                    });
                    ui.image((image.id(), vec2(16., 16.)));
                } else {
                    glyph(ui, symbol, c, 16.)
                }
                if !tag.is_empty() {
                    ui.label(title(tag, 13.).color(c));
                }
                let reserve = if !full {
                    0.
                } else if r.kind == 3 || r.default {
                    72.
                } else {
                    108.
                };
                single(
                    ui,
                    title(&r.name, 14.),
                    &r.name,
                    ui.available_width() - reserve,
                );
                if !full {
                    return;
                }
                if r.kind != 3 {
                    if r.default {
                        ui.label(title("Default", 13.).color(c));
                    } else if ui.small_button("Set default").clicked() {
                        let _ = bus
                            .audio
                            .send(Audio::Apply(Action::Default(r.key.clone()), None));
                    }
                } else {
                    let favorites = &mut self.draft.favorite_apps;
                    let fav = favorites.iter().any(|f| f.eq_ignore_ascii_case(&r.name));
                    if ui.small_button(if fav { "Unpin" } else { "Pin" }).clicked() {
                        if fav {
                            favorites.retain(|s| !s.eq_ignore_ascii_case(&r.name))
                        } else {
                            favorites.push(r.name.clone())
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                let track = if r.muted { subtle(ui) } else { c };
                ui.visuals_mut().selection.bg_fill = track;
                ui.visuals_mut().widgets.inactive.fg_stroke = Stroke::new(2.0_f32, track);
                let mut level = r.volume;
                ui.spacing_mut().slider_width = (ui.available_width() - 126.).max(55.);
                if ui
                    .add(Slider::new(&mut level, 0..=100).show_value(false))
                    .changed()
                {
                    let _ = bus.audio.send(Audio::Apply(
                        Action::Level(r.key.clone(), Some(level), None),
                        None,
                    ));
                }
                ui.add_sized([38., 24.], Label::new(title(format!("{level}%"), 14.)));
                let fg = if r.muted {
                    warm(ui)
                } else {
                    ui.visuals().text_color()
                };
                if ui
                    .add(
                        Button::new(title(if r.muted { "Unmute" } else { "Mute" }, 13.).color(fg))
                            .min_size(vec2(70., 26.))
                            .fill(if r.muted {
                                tint(ui, fg)
                            } else {
                                ui.visuals().faint_bg_color
                            }),
                    )
                    .clicked()
                {
                    let _ = bus.audio.send(Audio::Apply(
                        Action::Level(r.key.clone(), None, Some(!r.muted)),
                        None,
                    ));
                }
            });
            meter(ui, r);
        });
    }
    fn overview(&mut self, ui: &mut Ui, d: &Data) {
        ui.spacing_mut().item_spacing = vec2(14., 12.);
        let port = d.port.as_ref().map(|p| p.name.as_str()).unwrap_or_else(|| {
            if d.fw.is_some() {
                d.link.as_str()
            } else {
                "Check USB"
            }
        });
        let version = d.fw.map(display).unwrap_or_else(|| "Not detected".into());
        let profile = d.profiles["active_profile"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("Default");
        let metrics = [
            (USB, "Device", port, accent(ui), 3),
            (PC, "Firmware", &version, mint(ui), 4),
            (PROFILE, "Audio profile", profile, purple(ui), 1),
        ];
        let compact = ui.ctx().screen_rect().height() < 560.;
        ui.columns(3, |cols| {
            for (ui, (icon, label, value, col, dest)) in cols.iter_mut().zip(metrics) {
                let r = ui
                    .scope(|ui| {
                        if compact {
                            ui.horizontal(|ui| {
                                glyph(ui, icon, col, 16.);
                                single(ui, title(value, 14.), label, ui.available_width());
                            });
                            return;
                        }
                        card(ui, |ui| {
                            ui.horizontal(|ui| {
                                tile(ui, icon, col, 38.);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.;
                                    ui.label(RichText::new(label).size(12.5).color(subtle(ui)));
                                    single(ui, title(value, 16.), value, ui.available_width());
                                });
                            });
                        })
                    })
                    .response;
                if ui
                    .interact(r.rect, ui.id().with(label), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(if dest == 3 {
                        "Device appearance"
                    } else if dest == 4 {
                        "Updates"
                    } else {
                        "Manage profiles"
                    })
                    .clicked()
                {
                    self.page = dest;
                    if dest == 1 {
                        self.audio_page = 1
                    }
                    if dest == 3 {
                        self.sub = 0
                    }
                }
            }
        });
        let w = ui.available_width();
        let side = (w * 0.365).clamp(224., 335.);
        let height = 276.;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                vec2(w - side - 14., height),
                Layout::top_down(Align::Min),
                |ui| {
                    card(ui, |ui| {
                        ui.set_min_height(height);
                        ui.horizontal(|ui| {
                            heading(ui, "Audio mixer");
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if link(ui, "Open mixer  →") {
                                    self.audio_page = 0;
                                    self.page = 1
                                }
                            });
                        });
                        for (kind, label, icon, c) in [
                            (1, "Output", OUTPUT, accent(ui)),
                            (2, "Input", INPUT, mint(ui)),
                            (3, "Apps", APPS, purple(ui)),
                        ] {
                            if kind > 1 {
                                ui.separator();
                            }
                            let mut rows = d.rows.iter().filter(|r| r.kind == kind);
                            let r = if kind == 3 {
                                rows.clone()
                                    .find(|r| d.selected.as_ref() == Some(&r.key))
                                    .or_else(|| rows.next())
                            } else {
                                rows.find(|r| r.default)
                            };
                            if let Some(r) = r {
                                self.row(ui, r, label, false)
                            } else {
                                ui.horizontal(|ui| {
                                    ui.set_min_height(62.);
                                    tile(ui, icon, c, 34.);
                                    let note = match kind {
                                        1 => "No default output",
                                        2 => "No default microphone",
                                        _ => "No active sessions",
                                    };
                                    ui.allocate_ui_with_layout(
                                        vec2(ui.available_width() - 51., 40.),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.set_min_width(ui.available_width());
                                            ui.spacing_mut().item_spacing.y = 0.;
                                            ui.label(title(label, 14.5));
                                            ui.label(
                                                RichText::new(note).color(subtle(ui)).size(13.),
                                            );
                                        },
                                    );
                                    if icon_button(ui, "\u{e76c}", "View sources", false) {
                                        self.page = 1;
                                        self.audio_page = 0;
                                        self.mode = kind as usize - 1;
                                    }
                                });
                            }
                        }
                    });
                },
            );
            ui.allocate_ui_with_layout(vec2(side, height), Layout::top_down(Align::Min), |ui| {
                card(ui, |ui| {
                    ui.set_min_height(height);
                    ui.horizontal(|ui| {
                        heading(ui, "Device clock");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if link(ui, "Change") {
                                self.page = 2
                            }
                        });
                    });
                    let index = self.draft.settings.clock_style as usize;
                    let tex = self.texture(ui, true, index);
                    let pw = ui.available_width().min((height - 78.) / 0.75);
                    ui.vertical_centered(|ui| {
                        ui.add_space(((height - 78. - pw * 0.75) * 0.5).max(0.));
                        if ui
                            .add(
                                Image::new((tex, vec2(pw, pw * 0.75)))
                                    .corner_radius(10)
                                    .sense(Sense::click()),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.page = 2
                        }
                        ui.label(title(CLOCKS[index], 14.5));
                    });
                });
            });
        });
        self.media(ui, d);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if d.obs.connected {
                    "●   OBS connected"
                } else {
                    "●   OBS offline"
                })
                .size(12.5)
                .color(if d.obs.connected {
                    mint(ui)
                } else {
                    subtle(ui)
                }),
            );
            ui.separator();
            ui.label(
                RichText::new(format!("App memory   {} MiB", host::mem_mb()))
                    .size(12.5)
                    .color(subtle(ui)),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(&d.weather).size(12.5).color(subtle(ui)));
            });
        });
    }
    fn media(&mut self, ui: &mut Ui, d: &Data) {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                let track = &d.track;
                let c = purple(ui);
                tile(ui, MUSIC, c, 54.);
                let width = ui.available_width() - 155.;
                ui.allocate_ui_with_layout(vec2(width, 50.), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.;
                    let name = if track.title.is_empty() {
                        "No media playing"
                    } else {
                        &track.title
                    };
                    let by = if track.title.is_empty() {
                        "Start playback in a Windows app"
                    } else if track.artist.is_empty() {
                        &track.app
                    } else {
                        &track.artist
                    };
                    single(ui, title(name, 16.), name, width);
                    single(ui, RichText::new(by).size(13.).color(subtle(ui)), by, width);
                    if track.duration > 0 {
                        ui.add(
                            ProgressBar::new(track.pos as f32 / track.duration as f32)
                                .desired_width(width)
                                .desired_height(4.)
                                .fill(c),
                        );
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for (id, icon, tip) in [
                        ("skip", "\u{e893}", "Next"),
                        (
                            "play",
                            if track.playing {
                                "\u{e769}"
                            } else {
                                "\u{e768}"
                            },
                            if track.playing { "Pause" } else { "Play" },
                        ),
                        ("prev", "\u{e892}", "Previous"),
                    ] {
                        if icon_button(ui, icon, tip, id == "play") {
                            tray::dispatch(&self.rt.bus, ui.ctx(), id)
                        }
                    }
                });
            });
        });
    }
    fn audio(&mut self, ui: &mut Ui, d: &Data) {
        tabs(
            ui,
            &["Mixer", "Profiles", "Media & OBS"],
            &mut self.audio_page,
        );
        match self.audio_page {
            1 => self.profiles(ui, d),
            2 => {
                self.media(ui, d);
                self.obs_controls(ui, d)
            }
            _ => self.mixer(ui, d),
        }
    }
    fn mixer(&mut self, ui: &mut Ui, d: &Data) {
        ui.horizontal_wrapped(|ui| {
            for (n, label) in MODES.iter().enumerate() {
                if chip(ui, label, self.mode == n) {
                    self.mode = n
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if link(ui, "Refresh audio") {
                    let _ = self.rt.bus.audio.send(Audio::Refresh);
                }
            });
        });
        if !d.audio_error.is_empty() {
            ui.colored_label(warm(ui), &d.audio_error);
        }
        let rows: Vec<_> = d
            .rows
            .iter()
            .filter(|r| r.kind == (self.mode + 1).min(3) as u8)
            .collect();
        if self.mode == 3 {
            caption(ui,"Choose Game A and Voice B on the device. Each fader controls its own Windows session.");
        }
        if rows.is_empty() {
            card(ui, |ui| {
                ui.add_space(18.);
                ui.vertical_centered(|ui| {
                    tile(
                        ui,
                        [OUTPUT, INPUT, APPS, ICONS[1]][self.mode],
                        accent(ui),
                        48.,
                    );
                    heading(
                        ui,
                        [
                            "No output devices",
                            "No input devices",
                            "No active applications",
                            "No active game sessions",
                        ][self.mode],
                    );
                    caption(
                        ui,
                        if self.mode < 2 {
                            "Connect an audio device or check Windows sound settings."
                        } else {
                            "Start playback in an app to see its volume controls here."
                        },
                    );
                    if action(ui, "Refresh devices") {
                        let _ = self.rt.bus.audio.send(Audio::Refresh);
                    }
                });
                ui.add_space(22.);
            })
        }
        for r in rows {
            let label = if self.mode != 3 {
                ""
            } else if d.second.as_ref() == Some(&r.key) {
                "A · Game"
            } else if d.selected.as_ref() == Some(&r.key) {
                "B · Voice"
            } else {
                ""
            };
            card(ui, |ui| self.row(ui, r, label, true));
        }
        card(ui, |ui| {
            ui.collapsing("Favorite apps", |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.favorite)
                            .desired_width(160.)
                            .hint_text("Application name"),
                    );
                    let name = self.favorite.trim().to_lowercase();
                    let name = name.trim_end_matches(".exe").trim();
                    if ui
                        .add_enabled(
                            !name.is_empty()
                                && !self
                                    .draft
                                    .favorite_apps
                                    .iter()
                                    .any(|n| n.eq_ignore_ascii_case(name)),
                            Button::new("Add favorite"),
                        )
                        .clicked()
                    {
                        self.draft.favorite_apps.push(name.into());
                        self.favorite.clear();
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    self.draft.favorite_apps.retain(|name| {
                        !ui.button(format!("{name}  ×"))
                            .on_hover_text("Remove favorite")
                            .clicked()
                    });
                });
                caption(ui, "Save settings to apply the list.");
            });
        });
    }
    fn profiles(&mut self, ui: &mut Ui, d: &Data) {
        card(ui, |ui| {
            section(ui, PROFILE, "Audio profiles");
            ui.horizontal_wrapped(|ui| {
                for name in d.profiles["profiles"]
                    .as_object()
                    .into_iter()
                    .flat_map(|p| p.keys())
                {
                    if chip(ui, name, d.profiles["active_profile"] == *name) {
                        let _ = self.rt.bus.audio.send(Audio::Profile(name.clone()));
                    }
                }
                if ui.button("Next").clicked() {
                    let _ = self.rt.bus.audio.send(Audio::Next);
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.profile)
                        .hint_text("New profile name")
                        .desired_width(165.),
                );
                let name = self.profile.trim();
                if ui
                    .add_enabled(
                        !name.is_empty() && d.profiles["profiles"].get(name).is_none(),
                        Button::new("Capture mix"),
                    )
                    .clicked()
                {
                    let _ = self.rt.bus.audio.send(Audio::Capture(name.into()));
                    self.profile.clear();
                }
                if ui.button("Edit profiles").clicked() {
                    tray::dispatch(&self.rt.bus, ui.ctx(), "profiles")
                }
            });
        });
        card(ui, |ui| {
            section(ui, ICONS[1], "Automation");
            ui.horizontal_wrapped(|ui| {
                for (id, label) in tray::FLAGS {
                    let mut on = d.rules[id] == true || d.profiles[id] == true;
                    if ui.checkbox(&mut on, label).changed() {
                        tray::dispatch(&self.rt.bus, ui.ctx(), id)
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button("Edit rules").clicked() {
                    tray::dispatch(&self.rt.bus, ui.ctx(), "rules")
                }
                if ui.button("Reload from disk").clicked() {
                    let _ = self.rt.bus.audio.send(Audio::Reload);
                }
            });
            if !d.routing_error.is_empty() {
                ui.label(&d.routing_error);
            }
        });
    }
    fn obs_controls(&mut self, ui: &mut Ui, d: &Data) {
        card(ui, |ui| {
            section(ui, "\u{e714}", &d.obs.label());
            if !d.obs.connected {
                caption(
                    ui,
                    "Open OBS Studio and enable its WebSocket server to use these controls.",
                )
            }
            ui.add_enabled_ui(d.obs.connected, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (id, s) in [
                        (
                            "stream",
                            if d.obs.streaming {
                                "Stop stream"
                            } else {
                                "Start stream"
                            },
                        ),
                        (
                            "record",
                            if d.obs.recording {
                                "Stop recording"
                            } else {
                                "Record"
                            },
                        ),
                        ("mic", if d.obs.mic { "Unmute mic" } else { "Mute mic" }),
                        (
                            "desktop",
                            if d.obs.desktop {
                                "Unmute desktop"
                            } else {
                                "Mute desktop"
                            },
                        ),
                        ("scene", "Next scene"),
                    ] {
                        if ui.button(s).clicked() {
                            tray::dispatch(&self.rt.bus, ui.ctx(), id)
                        }
                    }
                });
            });
        });
    }
    fn gallery(&mut self, ui: &mut Ui, d: &Data, clock: bool) {
        let page = if clock {
            &mut self.clock_page
        } else {
            &mut self.device_page
        };
        ui.horizontal_wrapped(|ui| {
            for (i, text) in ["01 – 08", "09 – 16"].into_iter().enumerate() {
                if chip(ui, text, *page == i) {
                    *page = i
                }
            }
            if !clock {
                if chip(ui, "Follow device", self.draft.device_theme_id.is_none()) {
                    self.draft.device_theme_id = None
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ComboBox::from_id_salt("gallery-scene")
                        .selected_text(SCENES[self.scene])
                        .width(100.)
                        .show_ui(ui, |ui| {
                            for (i, name) in SCENES.iter().enumerate() {
                                ui.selectable_value(&mut self.scene, i, *name);
                            }
                        });
                    caption(ui, "Preview");
                });
            } else {
                caption(ui, "Live preview   ·   320 × 240");
            }
        });
        let start = *page * 8;
        let columns = if ui.available_width() < 570. { 2 } else { 4 };
        let width =
            ((ui.available_width() - 9. * (columns as f32 - 1.)) / columns as f32).min(245.);
        Grid::new(("gallery", clock, start))
            .num_columns(columns)
            .spacing(vec2(9., 10.))
            .min_col_width(0.)
            .show(ui, |ui| {
                for i in start..start + 8 {
                    let chosen = if clock {
                        self.draft.settings.clock_style == i as u8
                    } else {
                        self.draft.device_theme_id == Some(i as u8)
                    };
                    let supported = if clock {
                        d.fw.is_none_or(|v| v >= [0, 4, 21]) || i < 8
                    } else {
                        d.fw.is_none_or(|v| v >= [0, 5, 1]) || i < 8
                    };
                    let name = if clock { CLOCKS[i] } else { THEMES[i] };
                    let tex = self.texture(ui, clock, i);
                    let w = width - 20.;
                    let response = ui
                        .add_sized([width, w * 0.75 + 49.], Button::new("").frame(false))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(if supported {
                            name
                        } else {
                            "Requires newer firmware"
                        });
                    response.widget_info(|| {
                        WidgetInfo::selected(
                            WidgetType::SelectableLabel,
                            ui.is_enabled(),
                            chosen,
                            name,
                        )
                    });
                    let rect = response.rect;
                    let highlighted = response.hovered() || response.has_focus();
                    let edge = if chosen || highlighted {
                        accent(ui)
                    } else {
                        ui.visuals().window_stroke.color
                    };
                    let fill = if chosen {
                        ui.visuals().selection.bg_fill
                    } else if highlighted {
                        ui.visuals().faint_bg_color
                    } else {
                        surface(ui)
                    };
                    ui.painter().rect_filled(rect, 12, fill);
                    ui.painter().rect_stroke(
                        rect,
                        12,
                        Stroke::new(if chosen { 2.0_f32 } else { 1.0_f32 }, edge),
                        StrokeKind::Inside,
                    );
                    let image_size = vec2(w, w * 0.75);
                    Image::new((tex, image_size)).corner_radius(7).paint_at(
                        ui,
                        Rect::from_min_size(rect.min + vec2(10., 10.), image_size),
                    );
                    let y = rect.bottom() - 20.;
                    let small = w < 145.;
                    if !small {
                        ui.painter().text(
                            pos2(rect.left() + 11., y),
                            Align2::LEFT_CENTER,
                            format!("{:02}", i + 1),
                            FontId::proportional(12.),
                            subtle(ui),
                        );
                    }
                    ui.painter().text(
                        pos2(rect.left() + if small { 10. } else { 35. }, y),
                        Align2::LEFT_CENTER,
                        name,
                        bold(if small { 12.5 } else { 14. }),
                        if chosen {
                            accent(ui)
                        } else {
                            ui.visuals().text_color()
                        },
                    );
                    if chosen {
                        ui.painter().text(
                            pos2(rect.right() - 18., y),
                            Align2::CENTER_CENTER,
                            CHECK,
                            icon_font(14.),
                            accent(ui),
                        );
                    }
                    if response.clicked() {
                        if !supported {
                            self.rt.bus.note("This style requires newer firmware")
                        } else if clock {
                            self.draft.settings.clock_style = i as u8
                        } else {
                            self.draft.device_theme_id = Some(i as u8)
                        }
                    }
                    if (i + 1) % columns == 0 {
                        ui.end_row()
                    }
                }
            });
        if clock {
            card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    glyph(ui, ICONS[2], accent(ui), 17.);
                    ui.label("Show clock after");
                    ui.add(
                        DragValue::new(&mut self.draft.settings.clock_standby_minutes)
                            .suffix(" min"),
                    );
                    caption(ui, "Set to 0 to disable standby.");
                })
                .inner
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button("Retry sync")
                    .on_hover_text("Resend saved settings and query the board")
                    .clicked()
                {
                    let _ = self.rt.bus.device.send(Device::Settings);
                }
                if ui.button("Refresh").clicked() {
                    self.thumbs.clear();
                    let _ = self.rt.bus.device.send(Device::QueryTheme);
                }
                if ui.button("Large preview").clicked() {
                    self.preview_theme = self
                        .draft
                        .device_theme_id
                        .or(d.theme_id)
                        .map(|n| n.min(15) as usize)
                        .or(Some(0));
                }
                ui.label(&d.theme);
            });
            caption(
                ui,
                "Save settings to apply the theme. Calibrate touch on the device.",
            );
        }
    }
    fn device(&mut self, ui: &mut Ui, d: &Data) {
        tabs(ui, &["Appearance", "LED & controls"], &mut self.sub);
        if self.sub == 0 {
            self.gallery(ui, d, false);
            return;
        }
        let s = &mut self.draft.settings;
        let old = s.led();
        card(ui, |ui| {
            section(ui, "\u{e706}", "Light bar");
            ui.horizontal_wrapped(|ui| {
                ui.label("Standby effect");
                ComboBox::from_id_salt("led")
                    .selected_text(LEDS[s.standby_led_mode as usize])
                    .show_ui(ui, |ui| {
                        for (i, title) in LEDS.iter().enumerate() {
                            ui.selectable_value(&mut s.standby_led_mode, i as u8, *title);
                        }
                    });
            });
            ui.visuals_mut().selection.bg_fill = accent(ui);
            ui.add(Slider::new(&mut s.led_brightness, 0..=255).text("Brightness"));
            ui.horizontal_wrapped(|ui| {
                for (label, color) in [
                    ("Minimum", &mut s.volume_min_color),
                    ("Maximum", &mut s.volume_max_color),
                    ("Game A", &mut s.mix_channel_a_color),
                    ("Voice B", &mut s.mix_channel_b_color),
                ] {
                    ui.label(label);
                    ui.color_edit_button_srgb(color);
                }
            });
            caption(
                ui,
                "Color and brightness preview lasts 10 seconds on firmware 0.5.1 or newer.",
            );
        });
        if old != s.led() && d.fw.is_some_and(|v| v >= [0, 5, 1]) {
            let generation = self.rt.bus.epoch();
            let _ = self.rt.bus.device.send(Device::Led(generation, s.led()));
            self.preview = Some((generation, Instant::now()))
        }
        card(ui, |ui| {
            section(ui, ICONS[5], "Controls and sleep");
            ui.visuals_mut().selection.bg_fill = accent(ui);
            ui.add(
                Slider::new(&mut s.acceleration_percentage, 0..=100)
                    .suffix("%")
                    .text("Knob acceleration"),
            );
            ui.checkbox(&mut s.continuous_scroll, "Wrap around at the end of a list");
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut s.sleep_enabled, "Auto sleep after");
                ui.add_enabled(
                    s.sleep_enabled,
                    DragValue::new(&mut s.sleep_after_seconds)
                        .range(1..=65535)
                        .suffix(" seconds"),
                );
            });
            ui.separator();
            ui.label("Calibrate touch on VuNMix");
            caption(ui,"On firmware 0.5.3, hold M for 3 seconds, release and tap the five targets. The calibration is kept on the board.");
        });
    }
    fn settings(&mut self, ui: &mut Ui, d: &Data) {
        card(ui, |ui| {
            section(ui, "\u{e790}", "Desktop colors");
            ui.horizontal_wrapped(|ui| {
                for name in COLORS {
                    if chip(ui, name, self.draft.desktop_palette == name) {
                        self.draft.desktop_palette = name.into();
                        theme(ui.ctx(), name)
                    }
                }
            });
            ui.checkbox(
                &mut self.draft.run_on_startup,
                "Start VuNMix in the system tray with Windows",
            );
        });
        card(ui, |ui| {
            section(ui, USB, "USB connection");
            ui.horizontal_wrapped(|ui| {
                ui.label("Preferred port");
                ui.add(
                    TextEdit::singleline(&mut self.draft.com_port)
                        .hint_text("Auto")
                        .desired_width(98.),
                );
                if ui.button("Auto").clicked() {
                    self.draft.com_port.clear()
                }
                for p in &d.ports {
                    if ui.button(p).clicked() {
                        self.draft.com_port = p.clone()
                    }
                }
                ui.separator();
                ui.label("Sync interval");
                ui.add(
                    DragValue::new(&mut self.draft.update_interval_ms)
                        .range(50..=10000)
                        .suffix(" ms"),
                );
            });
            caption(ui, &d.link);
        });
        card(ui, |ui| {
            section(ui, ICONS[4], "Update preferences");
            ui.checkbox(
                &mut self.draft.auto_update_enabled,
                "Check for new desktop versions",
            );
            ui.checkbox(
                &mut self.draft.auto_firmware_update_enabled,
                "Automatically update a verified older board to firmware 0.5.3",
            );
            caption(ui, "Boards already on 0.5.3 do not need a firmware update.");
        });
        card(ui, |ui| {
            section(ui, "\u{e9d9}", "Diagnostics");
            ui.horizontal_wrapped(|ui| {
                for (id, label) in [
                    ("copy", "Copy diagnostics"),
                    ("logs", "Open log folder"),
                    ("connect", "Reconnect"),
                ] {
                    if ui.button(label).clicked() {
                        tray::dispatch(&self.rt.bus, ui.ctx(), id)
                    }
                }
            });
        });
    }
    fn updates(&mut self, ui: &mut Ui, d: &Data) {
        let b = &self.rt.bus;
        let state = &d.update;
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                tile(ui, PC, accent(ui), 40.);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.;
                    heading(ui, "VuNMix Desktop");
                    caption(
                        ui,
                        concat!(
                            "Version ",
                            env!("CARGO_PKG_VERSION"),
                            "    ·    Windows x64"
                        ),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_enabled_ui(!state.busy, |ui| {
                        if action(ui, "Check for updates") {
                            updates::start(b, Task::Check);
                        }
                    });
                });
            });
            if !state.status.is_empty() {
                ui.label(&state.status);
            }
            if state.busy {
                ui.add(ProgressBar::new(state.progress).animate(true));
            }
            ui.horizontal_wrapped(|ui| {
                if state.desktop.is_some() || state.installer.is_some() {
                    ui.add_enabled_ui(!state.busy, |ui| {
                        if let Some(a) = &state.desktop {
                            if ui.button(format!("Download {}", display(a.v))).clicked() {
                                updates::start(b, Task::Get(a.clone()))
                            }
                        }
                        if let Some((path, hash)) = &state.installer {
                            if ui.button("Install and exit").clicked() {
                                match updates::install(path, hash) {
                                    Ok(()) => self.exit = true,
                                    Err(e) => b.note(e.to_string()),
                                }
                            }
                        }
                    });
                }
                if ui.button("Backup settings…").clicked() {
                    if let Some(path) = host::file_dialog(true) {
                        let src = b.store.path("config.json");
                        if path
                            .extension()
                            .is_some_and(|s| s.eq_ignore_ascii_case("json"))
                            && !path.starts_with(&b.store.0)
                        {
                            match std::fs::copy(&src, &path) {
                                Ok(_) => {
                                    b.note(format!("Saved settings copied to {}", path.display()))
                                }
                                Err(e) => b.note(format!("Backup failed · {e}")),
                            }
                        } else {
                            b.note("Choose a .json file outside app data")
                        }
                    }
                }
                ui.hyperlink_to(
                    "Changelog ↗",
                    "https://github.com/cuminhbecube/VuNMix/releases",
                );
                if state.busy
                    && state.automatic
                    && state.progress < 0.55
                    && ui.button("Cancel automatic update").clicked()
                {
                    b.get().update.cancel = true;
                }
            });
        });
        let flash_controls = |ui: &mut Ui| {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    tile(ui, USB, mint(ui), 40.);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        heading(ui, "Device firmware");
                        let installed =
                            d.fw.map(|v| format!("Installed {}", display(v)))
                                .unwrap_or_else(|| {
                                    if d.port.is_some() {
                                        d.link.clone()
                                    } else {
                                        "Device offline".into()
                                    }
                                });
                        caption(ui, format!("{installed}    ·    Compatible with 0.5.3"));
                    });
                });
                if !state.firmware.is_empty() {
                    self.chosen = self.chosen.min(state.firmware.len() - 1);
                    ui.horizontal_wrapped(|ui| {
                        ComboBox::from_id_salt("release")
                            .selected_text(display(state.firmware[self.chosen].v))
                            .show_ui(ui, |ui| {
                                for (i, a) in state.firmware.iter().enumerate() {
                                    ui.selectable_value(&mut self.chosen, i, display(a.v));
                                }
                            });
                        if ui
                            .add_enabled(d.port.is_some(), Button::new("Download and flash"))
                            .clicked()
                        {
                            self.confirm =
                                updates::prepare(b, Task::Get(state.firmware[self.chosen].clone()))
                        }
                    });
                } else if d.fw.is_none() {
                    caption(
                        ui,
                        "Connect VuNMix over USB to check the installed version.",
                    );
                }
            });
            card(ui, |ui| {
                section(ui, "\u{e8b7}", "Local firmware");
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.local)
                            .hint_text("Drop an ESP32-S3 .bin file here or enter its path")
                            .desired_width(ui.available_width() - 125.),
                    );
                    if ui.button("Browse…").clicked() {
                        if let Some(path) = host::file_dialog(false) {
                            self.local = path.to_string_lossy().into_owned()
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    let selected = !self.local.trim().is_empty();
                    if ui
                        .add_enabled(
                            selected && d.port.is_some(),
                            Button::new("Flash local file"),
                        )
                        .clicked()
                    {
                        self.confirm = updates::prepare(
                            b,
                            Task::Local(self.local.trim_matches('"').into(), false),
                        )
                    }
                    if ui
                        .add_enabled(selected, Button::new("Recover via ROM"))
                        .clicked()
                    {
                        self.confirm = updates::prepare(
                            b,
                            Task::Local(self.local.trim_matches('"').into(), true),
                        )
                    }
                });
                caption(ui,"Only use trusted VuNMix firmware. Recovery requires the saved USB serial number.");
            });
        };
        ui.add_enabled_ui(!state.busy, flash_controls);
    }
    fn preview_off(&mut self) {
        if let Some((e, _)) = self.preview.take() {
            let _ = self.rt.bus.device.send(Device::Led(e, vec![]));
        }
    }
    fn smoke_frame(&mut self, ctx: &Context) {
        let screenshot = ctx.input(|i| {
            i.events.iter().find_map(|e| {
                if let Event::Screenshot { image, .. } = e {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });
        if let Some(im) = screenshot {
            let bytes: Vec<_> = im.pixels.iter().flat_map(|c| c.to_array()).collect();
            let file = match self.palette_shot {
                1 => "Settings-Light",
                2 => "Settings-Contrast",
                _ => NAV[self.page],
            };
            let path = std::path::Path::new("screens").join(format!("{file}.png"));
            image::save_buffer(
                path,
                &bytes,
                im.width() as u32,
                im.height() as u32,
                image::ColorType::Rgba8,
            )
            .unwrap();
            self.page += 1;
            self.shot_pending = false;
            self.frames = 0;
            self.last_shot = Instant::now();
            if self.page == NAV.len() {
                self.palette_shot += 1;
                if let Some(color) = COLORS.get(self.palette_shot) {
                    self.page -= 1;
                    self.draft.desktop_palette = (*color).into();
                    theme(ctx, color)
                } else {
                    self.exit = true;
                    self.page = 0
                }
            }
        }
        if self.frames >= 5 && !self.shot_pending {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            self.shot_pending = true
        }
        self.frames += 1;
        if self.last_shot.elapsed().as_secs() > 25 {
            log::error!("Screenshot timeout");
            std::process::exit(3)
        }
        ctx.request_repaint_after(Duration::from_millis(50))
    }
}
impl eframe::App for Control {
    fn raw_input_hook(&mut self, _: &Context, input: &mut RawInput) {
        // Keep the runner's pointer from covering controls or opening tooltips in captures.
        if self.smoke {
            input.events.retain(|event| {
                !matches!(event, Event::PointerMoved(_) | Event::PointerButton { .. })
            });
            input.events.push(Event::PointerGone);
        }
    }
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if self.smoke {
            self.smoke_frame(ctx)
        }
        let mut d = self.rt.bus.get().clone();
        if let Some(case) = review::case(self.smoke) {
            if case == "demo" || case == "compact" {
                review::fixture(&mut d);
                if self.page == 1 && case == "compact" {
                    self.audio_page = 1
                }
            }
            self.sub = usize::from(case == "demo" && self.page == 3);
            if case == "alternate" {
                self.clock_page = 1;
                self.device_page = 1;
                self.audio_page = 2;
            }
        }
        self.app_icons
            .retain(|k, _| d.rows.iter().any(|r| r.key == *k));
        for id in self.tray.drain() {
            match id.as_str() {
                "open" | "settings" | "updates" | "audio" => {
                    self.hidden = false;
                    tray::open(ctx);
                    self.page = match id.as_str() {
                        "settings" => 5,
                        "updates" => 4,
                        "audio" => {
                            self.audio_page = 0;
                            1
                        }
                        _ => self.page,
                    };
                    if id == "updates" {
                        updates::start(&self.rt.bus, Task::Check)
                    }
                }
                "exit" => {
                    if !d.update.busy {
                        self.exit = true
                    } else {
                        self.rt.bus.note("Wait for the current update");
                        tray::open(ctx);
                        self.hidden = false
                    }
                }
                _ => tray::dispatch(&self.rt.bus, ctx, &id),
            }
        }
        if self.exit {
            self.preview_off();
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.hidden = true;
            self.preview_off();
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        if let Some(asset) = &d.update.desktop {
            if self.notified != Some(asset.v) && d.cfg.auto_update_enabled && !self.smoke {
                self.notified = Some(asset.v);
                self.hidden = false;
                self.page = 4;
                tray::open(ctx);
            }
        }
        self.tray.refresh(&d);
        if self.hidden && !self.smoke {
            ctx.request_repaint_after(Duration::from_secs(1));
            return;
        }
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
        {
            self.local = path.to_string_lossy().into_owned();
            self.page = 4
        }
        if self.page != 3 || self.sub == 0 {
            self.preview_off()
        }
        let tight = ctx.screen_rect().height() < 560.;
        let auto = ctx.screen_rect().width() < 900.;
        let narrow = self.collapsed || auto;
        let rail = if ctx.style().visuals.panel_fill == Color32::BLACK {
            Color32::BLACK
        } else if ctx.style().visuals.dark_mode {
            rgb(0x0c111a)
        } else {
            Color32::WHITE
        };
        SidePanel::left("nav")
            .resizable(false)
            .exact_width(if narrow { 66. } else { 184. })
            .frame(Frame::new().fill(rail).inner_margin(Margin::symmetric(
                if narrow { 10 } else { 12 },
                if tight { 8 } else { 14 },
            )))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = if tight { 3. } else { 5. };
                ui.horizontal(|ui| {
                    ui.add_space(5.);
                    ui.add(Image::new((self.logo.id(), vec2(36., 36.))));
                    if !narrow {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.;
                            ui.label(title("VuNMix", 21.));
                            ui.label(RichText::new("Control Center").size(12.).color(subtle(ui)));
                        });
                    }
                });
                ui.add_space(if tight { 6. } else { 23. });
                for (i, label) in NAV.iter().enumerate() {
                    if i == 4 {
                        ui.add_space(if tight { 0. } else { 7. });
                        ui.separator();
                        ui.add_space(if tight { 0. } else { 7. });
                    }
                    if nav(ui, ICONS[i], label, i == self.page, narrow) {
                        self.page = i;
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    if !narrow && !tight {
                        ui.horizontal(|ui| {
                            ui.add_space(10.);
                            ui.label(
                                RichText::new(concat!("Desktop    v", env!("CARGO_PKG_VERSION")))
                                    .size(12.)
                                    .color(subtle(ui)),
                            );
                        });
                        ui.add_space(5.);
                    }
                    if ui
                        .add_enabled_ui(!d.update.busy, |ui| {
                            nav(ui, "\u{e7e8}", "Exit VuNMix", false, narrow)
                        })
                        .inner
                    {
                        self.exit = true;
                        ctx.request_repaint()
                    }
                    if !auto
                        && nav(
                            ui,
                            if narrow { "\u{e76c}" } else { "\u{e76b}" },
                            if narrow { "Expand" } else { "Collapse" },
                            false,
                            narrow,
                        )
                    {
                        self.collapsed = !self.collapsed;
                    }
                });
            });
        TopBottomPanel::bottom("save")
            .frame(
                Frame::new()
                    .inner_margin(Margin::symmetric(
                        if narrow { 14 } else { 23 },
                        if tight { 8 } else { 12 },
                    ))
                    .fill(rail),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let dirty = d.cfg != self.draft;
                    let label = if let Some(error) = self.save_error.as_deref() {
                        error
                    } else if dirty {
                        "Unsaved changes"
                    } else if !d.notice.is_empty() {
                        d.notice.as_str()
                    } else {
                        &d.theme
                    };
                    let notice_color = if self.save_error.is_some() || dirty {
                        warm(ui)
                    } else {
                        subtle(ui)
                    };
                    glyph(
                        ui,
                        if self.save_error.is_some() {
                            "\u{e7ba}"
                        } else if dirty {
                            "\u{e70f}"
                        } else {
                            "\u{e946}"
                        },
                        notice_color,
                        15.,
                    );
                    single(
                        ui,
                        RichText::new(label).size(13.).color(notice_color),
                        label,
                        ui.available_width() - 225.,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_enabled_ui(!d.update.busy, |ui| {
                            if action(ui, "Save settings") {
                                self.preview_off();
                                self.save_error =
                                    self.rt.bus.save(self.draft.clone()).err().map(|e| {
                                        log::error!("Save failed {e:#}");
                                        format!("Save failed · {e:#}")
                                    })
                            }
                        });
                        if ui.add_enabled(dirty, Button::new("Discard")).clicked() {
                            self.draft = d.cfg.clone();
                            self.save_error = None;
                            theme(ctx, &self.draft.desktop_palette);
                            self.preview_off()
                        }
                    });
                });
            });
        CentralPanel::default()
            .frame(
                Frame::new()
                    .inner_margin(Margin::symmetric(
                        if narrow { 14 } else { 24 },
                        if tight { 10 } else { 17 },
                    ))
                    .fill(ctx.style().visuals.panel_fill),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 210.).max(200.));
                        ui.spacing_mut().item_spacing.y = 1.;
                        ui.label(title(NAV[self.page], if tight { 22. } else { 27. }));
                        if !tight {
                            ui.label(
                                RichText::new(NAV_TAG[self.page])
                                    .size(13.5)
                                    .color(subtle(ui)),
                            );
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, RELOAD, "Reconnect USB device", false) {
                            let _ = self.rt.bus.device.send(Device::Reconnect);
                        }
                        let (c, name) = if d.fw.is_some() {
                            (mint(ui), "Connected")
                        } else {
                            (warm(ui), "Offline")
                        };
                        let badge = Button::new(title(format!("●   {name}"), 13.).color(c))
                            .fill(tint(ui, c))
                            .stroke(Stroke::new(1.0_f32, tint(ui, c).lerp_to_gamma(c, 0.28)))
                            .corner_radius(16)
                            .min_size(vec2(94., 31.));
                        if ui.add(badge).on_hover_text(&d.link).clicked() {
                            self.page = 5
                        }
                    });
                });
                if !d.recovery_warning.is_empty() {
                    ui.colored_label(warm(ui), "Recovered settings · automation paused")
                        .on_hover_text(&d.recovery_warning);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Show backups").clicked() {
                            let _ = std::process::Command::new("explorer.exe")
                                .arg(self.rt.bus.store.path("backups"))
                                .spawn();
                        }
                        if ui.button("Use recovered settings").clicked() {
                            if let Err(e) = self.rt.bus.accept_recovery() {
                                self.rt.bus.note(e.to_string())
                            }
                        }
                    });
                }
                ui.add_space(if tight { 1. } else { 6. });
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt(("page", self.page, self.audio_page, self.sub, self.mode))
                    .show(ui, |ui| match self.page {
                        0 => self.overview(ui, &d),
                        1 => self.audio(ui, &d),
                        2 => self.gallery(ui, &d, true),
                        3 => self.device(ui, &d),
                        4 => self.updates(ui, &d),
                        _ => self.settings(ui, &d),
                    });
            });
        if let Some(n) = self.preview_theme {
            let mut visible = true;
            Window::new(THEMES[n])
                .open(&mut visible)
                .resizable(true)
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (i, label) in SCENES.iter().enumerate() {
                            if ui.selectable_label(self.scene == i, *label).clicked() {
                                self.scene = i;
                                self.thumbs.clear()
                            }
                        }
                    });
                    let tex = self.texture(ui, false, n);
                    ui.image((tex, vec2(480., 360.)));
                });
            if !visible {
                self.preview_theme = None
            }
        }
        if self.confirm.is_some() {
            Window::new("Confirm firmware update")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("This writes the application partition. Keep USB connected.");
                    let (task, target) = self.confirm.as_ref().unwrap();
                    ui.label(format!(
                        "Target · {} · {}",
                        target.port.name, target.port.serial
                    ));
                    ui.label(match task {
                        Task::Get(a) => format!("Firmware {}", display(a.v)),
                        Task::Local(path, rom) => format!(
                            "{}  {}",
                            if *rom { "ROM recovery" } else { "Local image" },
                            path.display()
                        ),
                        _ => String::new(),
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            self.confirm = None
                        }
                        if ui
                            .add_enabled(!d.update.busy, Button::new("Flash now"))
                            .clicked()
                        {
                            if let Some((task, target)) = self.confirm.take() {
                                updates::start_bound(&self.rt.bus, task, Some(target), false)
                            }
                        }
                    });
                });
        }
        ctx.request_repaint_after(Duration::from_millis(if self.page < 2 { 67 } else { 350 }));
    }
}
pub fn launch(rt: Runtime, smoke: bool) -> anyhow::Result<()> {
    let hidden = std::env::args().any(|s| s == "--tray") && !smoke;
    if smoke {
        std::fs::create_dir_all("screens")?
    }
    let ico = image::load_from_memory(LOGO)?
        .resize_exact(64, 64, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let mut options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("VuNMix · Windows Control Center")
            .with_inner_size(if review::case(smoke).as_deref() == Some("compact") {
                [680., 470.]
            } else {
                [1090., 720.]
            })
            .with_min_inner_size([680., 470.])
            .with_visible(!hidden)
            .with_icon(IconData {
                rgba: ico.into_raw(),
                width: 64,
                height: 64,
            }),
        persist_window: !smoke,
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(ref mut setup) = options.wgpu_options.wgpu_setup
    {
        setup.power_preference = wgpu::PowerPreference::LowPower;
    }
    eframe::run_native(
        "VuNMix",
        options,
        Box::new(move |cc| Ok(Box::new(Control::new(cc, rt, smoke, hidden)?))),
    )
    .map_err(|e| anyhow::anyhow!(e.to_string()))
}
