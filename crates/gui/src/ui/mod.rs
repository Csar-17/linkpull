mod downloads_list;
mod input_bar;
mod settings;

use super::App;
use eframe::egui::{
    self, Align, Button, Color32, Context, Frame, Layout, RichText, Stroke, Ui, vec2,
};
use linkpull_core::tools::Tool;

const BG: Color32 = Color32::from_rgb(12, 17, 22);
const PANEL: Color32 = Color32::from_rgb(22, 29, 36);
const EDGE: Color32 = Color32::from_rgb(44, 57, 67);
const TEXT: Color32 = Color32::from_rgb(231, 239, 244);
const DIM: Color32 = Color32::from_rgb(159, 177, 191);
const TEAL: Color32 = Color32::from_rgb(64, 225, 192);
const AMBER: Color32 = Color32::from_rgb(245, 193, 119);
const RED: Color32 = Color32::from_rgb(255, 140, 140);

pub(super) fn theme(ctx: &Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|style| {
        style.spacing.item_spacing = vec2(10.0, 10.0);
        style.spacing.interact_size.y = 32.0;
        style.spacing.button_padding = vec2(13.0, 7.0);
        style.animation_time = 0.0;
        for font in style.text_styles.values_mut() {
            font.size += 1.0;
        }
        let v = &mut style.visuals;
        v.text_cursor.blink = false;
        v.text_cursor.stroke.color = TEAL;
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, EDGE);
        v.window_corner_radius = 12.into();
        v.weak_text_color = Some(DIM);
        v.hyperlink_color = TEAL;
        v.selection.bg_fill = Color32::from_rgb(24, 90, 83);
        v.selection.stroke = Stroke::new(1.0, TEAL);
        v.extreme_bg_color = BG;
        v.faint_bg_color = PANEL;
        let w = &mut v.widgets;
        w.noninteractive.fg_stroke.color = TEXT;
        w.noninteractive.bg_stroke = Stroke::new(1.0, EDGE);
        for (state, fill, border) in [
            (
                &mut w.inactive,
                Color32::from_rgb(33, 44, 54),
                Color32::from_rgb(55, 69, 80),
            ),
            (
                &mut w.hovered,
                Color32::from_rgb(41, 59, 68),
                Color32::from_rgb(78, 139, 136),
            ),
            (&mut w.active, Color32::from_rgb(30, 73, 71), TEAL),
            (&mut w.open, Color32::from_rgb(30, 62, 65), TEAL),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, border);
            state.fg_stroke.color = TEXT;
            state.corner_radius = 7.into();
            state.expansion = 0.0;
        }
    });
}

fn card() -> Frame {
    Frame::new()
        .inner_margin(18)
        .corner_radius(13)
        .fill(PANEL)
        .stroke(Stroke::new(1.0, EDGE))
}

fn caption(text: &str) -> RichText {
    RichText::new(text).size(13.0).color(DIM)
}

fn action(text: &str) -> Button<'static> {
    Button::new(RichText::new(text).strong().size(14.0).color(BG))
        .fill(TEAL)
        .stroke(Stroke::NONE)
        .min_size(vec2(154.0, 37.0))
}

fn status(ui: &mut Ui, name: &str, tool: Option<&Tool>, pending: bool) {
    let (color, state) = if pending {
        (DIM, "Buscando…".to_owned())
    } else if let Some(found) = tool {
        (
            TEAL,
            if name == "yt-dlp" {
                format!("OK ({})", found.version)
            } else {
                "OK".into()
            },
        )
    } else {
        (AMBER, "No encontrado".into())
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, _) = ui.allocate_exact_size(vec2(9.0, 10.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 3.6, color);
        let r = ui.label(caption(&format!("{name}: {state}")));
        if let Some(found) = tool {
            r.on_hover_text(format!("{}\n{}", found.version, found.path.display()));
        }
    });
}

impl App {
    pub(super) fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if !self.settings {
            self.shortcuts(&ctx);
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(22))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.image((self.logo.id(), vec2(38.0, 38.0)));
                    ui.label(RichText::new("LinkPull").strong().size(24.0));
                    ui.label(caption(concat!("v", env!("CARGO_PKG_VERSION"))));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Ajustes").clicked() {
                            self.settings = true;
                        }
                        ui.add_space(6.0);
                        status(
                            ui,
                            "ffmpeg",
                            self.tools.ffmpeg.as_ref(),
                            self.scan.is_some(),
                        );
                        ui.add_space(6.0);
                        status(ui, "yt-dlp", self.tools.ytdlp.as_ref(), self.scan.is_some());
                    });
                });
                ui.add_space(7.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.input(ui);
                        if let Some(msg) = self.notice.clone() {
                            ui.horizontal(|ui| {
                                if ui.small_button("×").clicked() {
                                    self.notice = None;
                                }
                                ui.colored_label(AMBER, msg);
                            });
                        }
                        if self.scan.is_none()
                            && (self.tools.ytdlp.is_none() || self.tools.ffmpeg.is_none())
                        {
                            self.missing_tools(ui);
                        }
                        ui.add_space(6.0);
                        self.downloads(ui);
                    });
            });
        if self.settings {
            self.settings_dialog(&ctx);
        }
    }
}
