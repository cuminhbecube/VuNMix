use crate::{
    assets::*,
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
    "Status and live controls",
    "Control Windows audio sources",
    "Standby clock · 16 styles",
    "Configure your VuNMix",
    "Desktop and device versions",
    "Windows preferences",
];
const MODES: [&str; 4] = ["Output", "Input", "Applications", "Game Mixer"];
const COLORS: [&str; 3] = ["Graphite", "Light", "High contrast"];
fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
fn accent(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        rgb(0x87c5ff)
    } else {
        rgb(0x005eaa)
    }
}
fn card(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    let fill = if ui.visuals().panel_fill == Color32::BLACK {
        Color32::BLACK
    } else if ui.visuals().dark_mode {
        rgb(0x22262d)
    } else {
        Color32::WHITE
    };
    Frame::new()
        .fill(fill)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(12)
        .inner_margin(14)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui)
        });
}
fn heading(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).size(16.).strong());
    ui.add_space(4.);
}
fn chip(ui: &mut Ui, s: &str, selected: bool) -> bool {
    ui.add(
        Button::new(RichText::new(s).size(14.))
            .selected(selected)
            .min_size(vec2(0., 29.)),
    )
    .clicked()
}
fn action(ui: &mut Ui, title: &str) -> bool {
    ui.add(
        Button::new(
            RichText::new(title)
                .strong()
                .color(if ui.visuals().dark_mode {
                    Color32::BLACK
                } else {
                    Color32::WHITE
                }),
        )
        .fill(accent(ui))
        .min_size(vec2(104., 31.)),
    )
    .clicked()
}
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
fn theme(ctx: &Context, name: &str) {
    let dark = name != "Light";
    let hc = name == "High contrast";
    let mode = if dark { Theme::Dark } else { Theme::Light };
    ctx.set_theme(mode);
    let mut style = (*ctx.style_of(mode)).clone();
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.panel_fill = if hc {
        Color32::BLACK
    } else if dark {
        rgb(0x16191e)
    } else {
        rgb(0xf1f4f8)
    };
    v.window_fill = v.panel_fill;
    v.selection.bg_fill = if dark { rgb(0x254975) } else { rgb(0xd5e9ff) };
    v.selection.stroke = Stroke::new(1.0_f32, if dark { rgb(0xa0d5ff) } else { rgb(0x005eaa) });
    v.widgets.noninteractive.fg_stroke.color = if dark { rgb(0xdce3ed) } else { rgb(0x1a2332) };
    v.widgets.inactive.bg_fill = if dark { rgb(0x323944) } else { rgb(0xe5eaf2) };
    if hc {
        v.override_text_color = Some(Color32::WHITE);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
        v.selection.bg_fill = rgb(0x004190)
    }
    style.visuals = v;
    style.spacing.item_spacing = vec2(9., 9.);
    style.spacing.button_padding = vec2(10., 6.);
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(14.));
    ctx.set_style_of(mode, style);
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
        let mut fonts = FontDefinitions::default();
        if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
            fonts
                .font_data
                .insert("Segoe".into(), FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "Segoe".into());
        }
        ctx.set_fonts(fonts);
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
                }
                if !tag.is_empty() {
                    ui.colored_label(accent(ui), tag);
                }
                ui.add_sized(
                    [ui.available_width() - 115., 23.],
                    Label::new(RichText::new(&r.name).strong()).truncate(),
                )
                .on_hover_text(&r.name);
                if r.kind != 3 {
                    if r.default {
                        ui.colored_label(accent(ui), "Default");
                    } else if ui.small_button("Set default").clicked() {
                        let _ = bus
                            .audio
                            .send(Audio::Apply(Action::Default(r.key.clone()), None));
                    }
                } else if full {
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
                let mut level = r.volume;
                ui.spacing_mut().slider_width = (ui.available_width() - 136.).max(55.);
                if ui
                    .add(Slider::new(&mut level, 0..=100).show_value(false))
                    .changed()
                {
                    let _ = bus.audio.send(Audio::Apply(
                        Action::Level(r.key.clone(), Some(level), None),
                        None,
                    ));
                }
                ui.monospace(format!("{level:>3}%"));
                if ui
                    .add(
                        Button::new(if r.muted { "Unmute" } else { "Mute" })
                            .min_size(vec2(68., 26.)),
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
        ui.columns(2, |cols| {
            card(&mut cols[0], |ui| {
                heading(ui, "Windows mixer");
                for (k, name) in [(1, "Output"), (2, "Input")] {
                    if let Some(row) = d.rows.iter().find(|r| r.kind == k && r.default) {
                        self.row(ui, row, name, false)
                    } else {
                        ui.weak(format!("No default {name} device"));
                    }
                    ui.add_space(5.);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "{} application sessions",
                        d.rows.iter().filter(|r| r.kind == 3).count()
                    ));
                    if ui.button("Open mixer").clicked() {
                        self.page = 1
                    }
                });
            });
            cols[0].add_space(5.);
            card(&mut cols[0], |ui| {
                heading(ui, "Now playing");
                ui.add(
                    Label::new(if d.track.title.is_empty() {
                        "No active media"
                    } else {
                        &d.track.title
                    })
                    .truncate(),
                );
                if !d.track.artist.is_empty() {
                    ui.weak(&d.track.artist);
                }
                if d.track.duration > 0 {
                    ui.add(
                        ProgressBar::new(d.track.pos as f32 / d.track.duration as f32)
                            .desired_width(ui.available_width())
                            .desired_height(4.),
                    );
                }
                ui.horizontal_wrapped(|ui| {
                    for (id, s) in [
                        ("prev", "Previous"),
                        ("play", if d.track.playing { "Pause" } else { "Play" }),
                        ("skip", "Next"),
                    ] {
                        if ui.button(s).clicked() {
                            tray::dispatch(&self.rt.bus, ui.ctx(), id)
                        }
                    }
                });
            });
            card(&mut cols[1], |ui| {
                ui.horizontal(|ui| {
                    heading(ui, "Standby");
                    ui.weak(CLOCKS[self.draft.settings.clock_style as usize]);
                });
                let w = ui.available_width().min(310.);
                let tex = self.texture(ui, true, self.draft.settings.clock_style as usize);
                ui.vertical_centered(|ui| {
                    if ui
                        .add(
                            Image::new((tex, vec2(w, w * 0.75)))
                                .corner_radius(10)
                                .sense(Sense::click()),
                        )
                        .clicked()
                    {
                        self.page = 2
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Change clock").clicked() {
                        self.page = 2
                    }
                    ui.weak(&d.weather);
                });
            });
            cols[1].add_space(5.);
            card(&mut cols[1], |ui| {
                heading(ui, "Device");
                ui.label(&d.link);
                ui.weak(format!(
                    "Firmware  {}    ·    App  {} MiB",
                    d.fw.map(display).unwrap_or_else(|| "—".into()),
                    host::mem_mb()
                ));
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Reconnect").clicked() {
                        let _ = self.rt.bus.device.send(Device::Reconnect);
                    }
                    if ui.button("Appearance").clicked() {
                        self.page = 3
                    }
                });
            });
        });
    }
    fn audio(&mut self, ui: &mut Ui, d: &Data) {
        ui.horizontal_wrapped(|ui| {
            for (n, s) in MODES.iter().enumerate() {
                if chip(ui, s, self.mode == n) {
                    self.mode = n
                }
            }
        });
        if !d.audio_error.is_empty() {
            ui.colored_label(rgb(0xe57e56), &d.audio_error);
        }
        let rows: Vec<_> = d
            .rows
            .iter()
            .filter(|r| r.kind == (self.mode + 1).min(3) as u8)
            .collect();
        if self.mode == 3 {
            ui.weak("Choose Game A and Voice B on the device. Each fader controls its own Windows session.");
        }
        if rows.is_empty() {
            card(ui, |ui| {
                ui.label("No active sources in this group.");
                if ui.button("Refresh devices").clicked() {
                    let _ = self.rt.bus.audio.send(Audio::Refresh);
                }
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
        ui.collapsing("Favorite apps · manage offline", |ui| {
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
            ui.weak("Save settings to apply the list.");
        });
        card(ui, |ui| {
            heading(ui, "Profiles");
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
            ui.separator();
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
        card(ui, |ui| {
            heading(ui, &d.obs.label());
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
        if !clock {
            ui.horizontal_wrapped(|ui| {
                for (i, name) in SCENES.iter().enumerate() {
                    if chip(ui, name, self.scene == i) {
                        self.scene = i
                    }
                }
            });
        }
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
                ui.weak(&d.theme);
            } else {
                ui.weak("Live preview   ·   320 × 240");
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
                    let w = width - 18.;
                    let result = Frame::new()
                        .fill(ui.visuals().faint_bg_color)
                        .inner_margin(7)
                        .corner_radius(10)
                        .stroke(Stroke::new(
                            2.0_f32,
                            if chosen {
                                accent(ui)
                            } else {
                                ui.visuals().widgets.noninteractive.bg_stroke.color
                            },
                        ))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(w);
                                ui.add(Image::new((tex, vec2(w, w * 0.75))).corner_radius(5));
                                ui.label(RichText::new(format!("{:02}   {name}", i + 1)).color(
                                    if chosen {
                                        accent(ui)
                                    } else {
                                        ui.visuals().text_color()
                                    },
                                ));
                            });
                        });
                    if ui
                        .interact(
                            result.response.rect,
                            ui.id().with(("choose", i)),
                            Sense::click(),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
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
            ui.horizontal_wrapped(|ui| {
                ui.label("Show clock after");
                ui.add(
                    DragValue::new(&mut self.draft.settings.clock_standby_minutes).suffix(" min"),
                );
                ui.weak("0 disables standby clock");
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
            ui.weak("The selection is sent when you save. Touch calibration stays on the device.");
        }
    }
    fn device(&mut self, ui: &mut Ui, d: &Data) {
        ui.horizontal_wrapped(|ui| {
            for (i, s) in ["Appearance", "LED & controls"].iter().enumerate() {
                if chip(ui, s, self.sub == i) {
                    self.sub = i
                }
            }
        });
        if self.sub == 0 {
            self.gallery(ui, d, false);
            return;
        }
        let s = &mut self.draft.settings;
        let old = s.led();
        card(ui, |ui| {
            heading(ui, "Light bar");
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
            ui.weak("Color and brightness preview lasts 10 seconds on firmware 0.5.1 or newer.");
        });
        if old != s.led() && d.fw.is_some_and(|v| v >= [0, 5, 1]) {
            let generation = self.rt.bus.epoch();
            let _ = self.rt.bus.device.send(Device::Led(generation, s.led()));
            self.preview = Some((generation, Instant::now()))
        }
        card(ui, |ui| {
            heading(ui, "Controls and sleep");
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
            ui.weak("On firmware 0.5.3, hold M for 3 seconds, release and tap the five targets. The calibration is kept on the board.");
        });
    }
    fn settings(&mut self, ui: &mut Ui, d: &Data) {
        card(ui, |ui| {
            heading(ui, "Desktop colors");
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
            heading(ui, "USB connection");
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
            });
            ui.horizontal(|ui| {
                ui.label("Sync interval");
                ui.add(
                    DragValue::new(&mut self.draft.update_interval_ms)
                        .range(50..=10000)
                        .suffix(" ms"),
                );
            });
            ui.label(&d.link);
        });
        card(ui, |ui| {
            heading(ui, "Update preferences");
            ui.checkbox(
                &mut self.draft.auto_update_enabled,
                "Check for new desktop versions",
            );
            ui.checkbox(
                &mut self.draft.auto_firmware_update_enabled,
                "Automatically update a verified older board to firmware 0.5.3",
            );
            ui.weak("Desktop 0.6.1 works with firmware 0.5.3. Flashing is unnecessary on an up-to-date device.");
        });
        card(ui, |ui| {
            heading(ui, "Diagnostics");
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
        ui.horizontal_wrapped(|ui| {
            if ui.button("Backup settings…").clicked() {
                if let Some(path) = host::file_dialog(true) {
                    let src = b.store.path("config.json");
                    if path
                        .extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case("json"))
                        && !path.starts_with(&b.store.0)
                    {
                        match std::fs::copy(&src, &path) {
                            Ok(_) => b.note(format!("Saved settings copied to {}", path.display())),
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
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(!state.busy, Button::new("Check for updates"))
                .clicked()
            {
                updates::start(b, Task::Check)
            }
            ui.label(&state.status);
        });
        if state.busy {
            ui.add(ProgressBar::new(state.progress).animate(true));
        }
        ui.add_enabled_ui(!state.busy,|ui|{
 card(ui,|ui|{heading(ui,"VuNMix Desktop   ·   0.6.1");
 ui.label("Windows x64   /   Rust");
 if let Some(a)=&state.desktop{if ui.button(format!("Download {}",display(a.v))).clicked(){updates::start(b,Task::Get(a.clone()))}}
 if let Some((path,hash))=&state.installer{if ui.button("Install and exit").clicked(){match updates::install(path,hash){Ok(())=>self.exit=true,Err(e)=>b.note(e.to_string())}}}
 });
 card(ui,|ui|{heading(ui,"Device firmware");
 ui.label(format!("Installed   {}     /     Compatible   0.5.3",d.fw.map(display).unwrap_or_else(||if d.port.is_some(){d.link.clone()}else{"Disconnected".into()})));
 if !state.firmware.is_empty(){
 self.chosen=self.chosen.min(state.firmware.len()-1);
 ui.horizontal_wrapped(|ui|{
 ComboBox::from_id_salt("release").selected_text(display(state.firmware[self.chosen].v)).show_ui(ui,|ui|{for (i,a) in state.firmware.iter().enumerate(){ui.selectable_value(&mut self.chosen,i,display(a.v));}});
 if ui.add_enabled(d.port.is_some(),Button::new("Download and flash")).clicked(){self.confirm=updates::prepare(b,Task::Get(state.firmware[self.chosen].clone()))}
 });
 }
 ui.separator();ui.label("Local ESP32-S3 application image");
 if ui.button("Browse for firmware…").clicked(){if let Some(path)=host::file_dialog(false){self.local=path.to_string_lossy().into_owned()}}
 ui.add(TextEdit::singleline(&mut self.local).hint_text("Drop a .bin file here or enter its path").desired_width(f32::INFINITY));
 ui.horizontal_wrapped(|ui|{
 let selected=!self.local.trim().is_empty();
 if ui.add_enabled(selected&&d.port.is_some(),Button::new("Flash local file")).clicked(){self.confirm=updates::prepare(b,Task::Local(self.local.trim_matches('"').into(),false))}
 if ui.add_enabled(selected,Button::new("Recover via ROM")).clicked(){self.confirm=updates::prepare(b,Task::Local(self.local.trim_matches('"').into(),true))}
 });
 ui.weak("Only flash trusted VuNMix firmware. Recovery needs the saved USB serial number of this board.");
 });
 });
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
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if self.smoke {
            self.smoke_frame(ctx)
        }
        let d = self.rt.bus.get().clone();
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
                        "audio" => 1,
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
        let narrow = self.collapsed || ctx.screen_rect().width() < 875.;
        SidePanel::left("nav")
            .resizable(false)
            .exact_width(if narrow { 80. } else { 174. })
            .frame(
                Frame::new()
                    .fill(if ctx.style().visuals.dark_mode {
                        rgb(0x101317)
                    } else {
                        rgb(0xe5eaf2)
                    })
                    .inner_margin(12),
            )
            .show(ctx, |ui| {
                ui.add_space(6.);
                ui.horizontal(|ui| {
                    ui.add(Image::new((self.logo.id(), vec2(36., 36.))));
                    if !narrow {
                        ui.label(RichText::new("VuNMix").strong().size(22.));
                    }
                });
                ui.add_space(23.);
                for (i, title) in NAV.iter().enumerate() {
                    let label = if narrow {
                        title.chars().take(3).collect::<String>()
                    } else {
                        title.to_string()
                    };
                    let button = Button::new(RichText::new(label).strong().size(15.))
                        .selected(self.page == i)
                        .frame(self.page == i)
                        .corner_radius(8);
                    if ui
                        .add_sized([ui.available_width(), 40.], button)
                        .on_hover_text(*title)
                        .clicked()
                    {
                        self.page = i
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    ui.weak("0.6.1");
                    if ui
                        .button(if narrow { "»" } else { "«   Collapse" })
                        .clicked()
                    {
                        self.collapsed = !self.collapsed
                    }
                    if ui
                        .add_enabled(!d.update.busy, Button::new("Exit"))
                        .clicked()
                    {
                        self.exit = true;
                        ctx.request_repaint()
                    }
                });
            });
        TopBottomPanel::bottom("save")
            .frame(
                Frame::new()
                    .inner_margin(Margin::symmetric(20, 12))
                    .fill(ctx.style().visuals.panel_fill),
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
                    ui.add_sized(
                        [ui.available_width() - 216., 32.],
                        Label::new(label).truncate(),
                    )
                    .on_hover_text(label);
                    if ui.add_enabled(dirty, Button::new("Discard")).clicked() {
                        self.draft = d.cfg.clone();
                        self.save_error = None;
                        theme(ctx, &self.draft.desktop_palette);
                        self.preview_off()
                    }
                    ui.add_enabled_ui(!d.update.busy, |ui| {
                        if action(ui, "Save settings") {
                            self.preview_off();
                            self.save_error = self.rt.bus.save(self.draft.clone()).err().map(|e| {
                                log::error!("Save failed {e:#}");
                                format!("Save failed · {e:#}")
                            });
                        }
                    });
                });
            });
        CentralPanel::default()
            .frame(
                Frame::new()
                    .inner_margin(Margin::symmetric(22, 17))
                    .fill(ctx.style().visuals.panel_fill),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(NAV[self.page]).strong().size(28.));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let c = if d.fw.is_some() {
                            rgb(0x42cda0)
                        } else {
                            rgb(0xf4b866)
                        };
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(if d.fw.is_some() {
                                        "●   Connected"
                                    } else {
                                        "●   Offline"
                                    })
                                    .color(
                                        if ui.visuals().dark_mode {
                                            c
                                        } else {
                                            rgb(0x173460)
                                        },
                                    ),
                                )
                                .frame(false),
                            )
                            .on_hover_text(&d.link)
                            .clicked()
                        {
                            self.page = 5
                        }
                    });
                });
                ui.weak(NAV_TAG[self.page]);
                if !d.recovery_warning.is_empty() {
                    ui.colored_label(rgb(0xe57e56), "Recovered settings · automation paused")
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
                ui.add_space(6.);
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt(("page", self.page))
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
            .with_inner_size([1090., 720.])
            .with_min_inner_size([680., 470.])
            .with_visible(!hidden)
            .with_icon(IconData {
                rgba: ico.into_raw(),
                width: 64,
                height: 64,
            }),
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
