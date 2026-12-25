use crate::{
    engine::{Command, Handle},
    hotkey::{self, Matcher, Mode},
    mouse,
    settings::{Button, MAX_INTERVAL_MS, MIN_INTERVAL_MS, Profiles, Settings},
};
use eframe::egui::{self, Color32, DragValue, RichText};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

/// Colors taken from the mouse in the logo.
const TEAL: Color32 = Color32::from_rgb(143, 208, 201);
const PINK: Color32 = Color32::from_rgb(235, 166, 176);
const INK: Color32 = Color32::from_rgb(20, 24, 30);
const BACKGROUND: Color32 = Color32::from_rgb(24, 26, 32);
const CARD: Color32 = Color32::from_rgb(33, 36, 44);

const LOGO: &[u8] = include_bytes!("../assets/logo-112.rgba");
const LOGO_SIZE: usize = 112;

pub fn icon() -> egui::IconData {
    egui::IconData { rgba: LOGO.to_vec(), width: LOGO_SIZE as u32, height: LOGO_SIZE as u32 }
}

fn theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(10.0, 4.0);
        let v = &mut style.visuals;
        v.panel_fill = BACKGROUND;
        v.selection.bg_fill = TEAL;
        v.selection.stroke.color = INK;
        v.hyperlink_color = TEAL;
        for w in
            [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open]
        {
            w.corner_radius = 7.into();
        }
    });
}

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().fill(CARD).corner_radius(10).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

pub struct App {
    engine: Handle,
    matcher: Arc<Mutex<Matcher>>,
    profiles: Profiles,
    path: PathBuf,
    new_name: String,
    /// Set when the settings file could not be read; nothing is saved until the user agrees.
    load_error: Option<String>,
    save_error: Option<String>,
    saved: String,
    command: String,
    logo: egui::TextureHandle,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        engine: Handle,
        matcher: Arc<Mutex<Matcher>>,
        profiles: Profiles,
        path: PathBuf,
        load_error: Option<String>,
    ) -> Self {
        theme(&cc.egui_ctx);
        let ctx = cc.egui_ctx.clone();
        engine.waker.set(move || ctx.request_repaint());
        let ctx = cc.egui_ctx.clone();
        matcher.lock().unwrap().waker.set(move || ctx.request_repaint());
        let image = egui::ColorImage::from_rgba_unmultiplied([LOGO_SIZE, LOGO_SIZE], LOGO);
        let logo = cc.egui_ctx.load_texture("logo", image, egui::TextureOptions::LINEAR);
        // $APPIMAGE is the real file; the running binary lives in a temporary mount.
        let exe =
            std::env::var("APPIMAGE").ok().or_else(|| std::env::current_exe().ok().map(|p| p.display().to_string())).unwrap_or_default();
        let saved = toml::to_string(&profiles).unwrap_or_default();
        Self {
            engine,
            matcher,
            profiles,
            path,
            new_name: String::new(),
            load_error,
            save_error: None,
            saved,
            command: format!("\"{exe}\" toggle"),
            logo,
        }
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.image((self.logo.id(), egui::vec2(56.0, 56.0)));
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new("Tux Clicker").size(22.0).strong());
                let st = self.engine.status.lock().unwrap();
                let (color, state) = if st.running { (PINK, "Running") } else { (ui.visuals().weak_text_color(), "Stopped") };
                ui.colored_label(color, format!("{state} · {} clicks", st.clicks));
            });
        });
    }

    fn errors(&mut self, ui: &mut egui::Ui) {
        if let Some(e) = self.load_error.clone() {
            card(ui, |ui| {
                ui.colored_label(ui.visuals().error_fg_color, format!("Could not read {}: {e}", self.path.display()));
                if ui.button("Replace it with defaults").clicked() {
                    self.load_error = None;
                    self.saved.clear();
                }
            });
        }
        let click_error = self.engine.status.lock().unwrap().error.clone();
        for e in [&click_error, &self.save_error].into_iter().flatten() {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
    }

    fn profile_card(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Profile");
            egui::ComboBox::from_id_salt("profile").selected_text(&self.profiles.active).show_ui(ui, |ui| {
                for name in self.profiles.profiles.keys() {
                    ui.selectable_value(&mut self.profiles.active, name.clone(), name);
                }
            });
            if ui.add_enabled(self.profiles.profiles.len() > 1, egui::Button::new("Delete")).clicked() {
                self.profiles.profiles.remove(&self.profiles.active);
                self.profiles.active = self.profiles.profiles.keys().next().cloned().unwrap_or_default();
            }
        });
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.new_name).hint_text("New profile name").desired_width(180.0));
            let name = self.new_name.trim().to_string();
            let fresh = !name.is_empty() && !self.profiles.profiles.contains_key(&name);
            if ui.add_enabled(fresh, egui::Button::new("Save as new")).clicked() {
                let copy = self.profiles.profiles[&self.profiles.active].clone();
                self.profiles.profiles.insert(name.clone(), copy);
                self.profiles.active = name;
                self.new_name.clear();
            }
        });
    }

    fn hotkey_card(&mut self, ui: &mut egui::Ui) {
        let mut m = self.matcher.lock().unwrap();
        // Otherwise the next key typed in another window would become the hotkey.
        if m.capturing && !ui.input(|i| i.focused) {
            m.capturing = false;
        }
        ui.horizontal(|ui| {
            ui.label("Hotkey");
            let text = if m.capturing { "Press a key (Esc cancels)".to_string() } else { m.hotkey.label() };
            if ui.add_enabled(m.keyboards > 0, egui::Button::new(text)).clicked() {
                m.capturing = !m.capturing;
            }
            ui.selectable_value(&mut m.hotkey.mode, Mode::Toggle, "Toggle");
            ui.selectable_value(&mut m.hotkey.mode, Mode::Hold, "Hold");
        });
        self.profiles.hotkey = m.hotkey;
        if m.keyboards == 0 {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "To use the hotkey, run this once in a terminal. It lets any program you run read your keyboard.",
            );
            setup_command(ui, "Copy keyboard setup command", "Show the keyboard command", hotkey::SETUP_COMMAND);
        }
    }

    fn save_if_changed(&mut self) {
        if self.load_error.is_none() {
            let now = toml::to_string(&self.profiles).unwrap_or_default();
            if now != self.saved {
                self.save_error = self.profiles.save(&self.path).err().map(|e| format!("Could not save settings: {e}"));
                self.saved = now;
            }
        }
    }
}

/// A read-only text box: it can be highlighted and copied, but not changed.
fn selectable(ui: &mut egui::Ui, mut text: &str) {
    ui.add(egui::TextEdit::multiline(&mut text).code_editor().desired_rows(1).desired_width(f32::INFINITY));
}

fn setup_command(ui: &mut egui::Ui, copy: &str, show: &str, command: &str) {
    if ui.button(copy).clicked() {
        ui.ctx().copy_text(command.into());
    }
    ui.collapsing(show, |ui| selectable(ui, command));
}

fn settings_grid(ui: &mut egui::Ui, s: &mut Settings) {
    let row = |ui: &mut egui::Ui, label: &str, value: &mut u64, range: std::ops::RangeInclusive<u64>, unit: &str| {
        ui.label(label);
        ui.add(DragValue::new(value).range(range).suffix(unit));
        ui.end_row();
    };
    egui::Grid::new("settings").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
        ui.label("Button");
        ui.horizontal(|ui| {
            for b in [Button::Left, Button::Right, Button::Middle] {
                ui.selectable_value(&mut s.button, b, format!("{b:?}"));
            }
        });
        ui.end_row();
        ui.label("Click type");
        ui.horizontal(|ui| {
            for (n, label) in [(1, "Single"), (2, "Double"), (3, "Triple")] {
                ui.selectable_value(&mut s.per_burst, n, label);
            }
        });
        ui.end_row();
        row(ui, "Every", &mut s.interval_ms, MIN_INTERVAL_MS..=MAX_INTERVAL_MS, " ms");
        row(ui, "Random ±", &mut s.jitter_ms, 0..=MAX_INTERVAL_MS, " ms");
        row(ui, "Hold button for", &mut s.hold_ms, 1..=10_000, " ms");
        row(ui, "Stop after (0 = never)", &mut s.stop_after, 0..=1_000_000_000, " clicks");
        row(ui, "Start button delay", &mut s.start_delay_s, 0..=60, " s");
    });
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let running = self.engine.status.lock().unwrap().running;
        let needs_mouse = !mouse::available();
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                self.header(ui);
                self.errors(ui);
                if needs_mouse {
                    card(ui, |ui| {
                        ui.colored_label(ui.visuals().warn_fg_color, "One-time setup needed: run this in a terminal.");
                        setup_command(ui, "Copy setup command", "Show the command", mouse::SETUP_COMMAND);
                    });
                }
                ui.add_enabled_ui(!running, |ui| {
                    card(ui, |ui| self.profile_card(ui));
                    if let Some(s) = self.profiles.profiles.get_mut(&self.profiles.active) {
                        card(ui, |ui| settings_grid(ui, s));
                        *s = s.clamped();
                        *self.engine.settings.lock().unwrap() = s.clone();
                    }
                });
                card(ui, |ui| self.hotkey_card(ui));

                let (label, fill) = if running { ("Stop", PINK) } else { ("Start", TEAL) };
                let button = egui::Button::new(RichText::new(label).size(17.0).strong().color(INK)).fill(fill).corner_radius(10);
                if ui.add_sized([ui.available_width(), 42.0], button).clicked() {
                    self.engine.send(if running { Command::Stop } else { Command::StartDelayed });
                }
                ui.collapsing("Or bind it in your window manager", |ui| {
                    selectable(ui, &self.command);
                    if ui.button("Copy command").clicked() {
                        ui.ctx().copy_text(self.command.clone());
                    }
                });
            });
        });

        // not while dragging a value, to avoid a write on every mouse movement
        if !ui.ctx().egui_is_using_pointer() {
            self.save_if_changed();
        }
        // Otherwise the window only redraws on input or when a thread wakes it.
        if running {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        } else if needs_mouse || self.matcher.lock().unwrap().keyboards == 0 {
            // notice soon after a setup command has been run
            ui.ctx().request_repaint_after(Duration::from_secs(2));
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.save_if_changed();
    }
}
