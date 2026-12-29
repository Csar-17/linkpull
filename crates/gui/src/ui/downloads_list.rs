use super::{App, BG, DIM, RED, TEAL, caption, card};
use crate::windows::open_file;
use eframe::egui::{self, Align, Label, Layout, ProgressBar, RichText, Ui};
use linkpull_core::{
    model::clock,
    queue::{Item, Phase},
};

impl App {
    pub(super) fn downloads(&mut self, ui: &mut Ui) {
        let count = self.queue.items.len();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Descargas").size(18.0).strong());
            ui.label(caption(&count.to_string()));
            if count > 0 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let active = self
                        .queue
                        .items
                        .iter()
                        .filter(|i| !i.phase.finished())
                        .count();
                    ui.label(caption(&format!(
                        "{active} pendientes   ·   {} finalizadas",
                        count - active
                    )));
                });
            }
        });
        if count == 0 {
            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(36.0, 30.0), egui::Sense::hover());
                let center = rect.center();
                let p = |x, y| center + egui::vec2(x, y);
                let stroke = egui::Stroke::new(1.8, TEAL);
                let painter = ui.painter();
                painter.line_segment([p(0., -12.), p(0., 2.)], stroke);
                painter.add(egui::Shape::line(
                    vec![p(-6., -4.), p(0., 2.), p(6., -4.)],
                    stroke,
                ));
                painter.add(egui::Shape::line(
                    vec![
                        p(-13., 2.),
                        p(-13., 8.),
                        p(-11., 10.),
                        p(11., 10.),
                        p(13., 8.),
                        p(13., 2.),
                    ],
                    stroke,
                ));
                ui.label(RichText::new("La cola está vacía").size(16.0).color(DIM));
                ui.label(caption(
                    "Pega un enlace para analizarlo o descargarlo directamente.",
                ));
            });
            return;
        }
        let mut remove = None;
        let mut copy = None;
        for (idx, item) in self.queue.items.iter_mut().enumerate() {
            ui.push_id(item.id, |ui| {
                card().inner_margin(14).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        Label::new(RichText::new(item.card_title()).strong().size(15.0)).truncate(),
                    )
                    .on_hover_text(&item.link);
                    progress(ui, item);
                    if let Some(error) = &item.error {
                        ui.add(Label::new(RichText::new(error).color(RED)).wrap());
                    }
                    if let Some(path) = &item.file {
                        let label = if item.options.playlist {
                            format!("{} archivos · Último: {}", item.count, path.display())
                        } else {
                            path.display().to_string()
                        };
                        ui.add(Label::new(caption(&label)).truncate())
                            .on_hover_text(&label);
                    }
                    ui.horizontal_wrapped(|ui| {
                        if !item.phase.finished() {
                            if item.phase != Phase::Cancelling && ui.button("Cancelar").clicked() {
                                item.cancel();
                            }
                        } else {
                            if let Some(path) = &item.file {
                                for (label, reveal) in
                                    [("Abrir archivo", false), ("Mostrar en carpeta", true)]
                                {
                                    if ui.button(label).clicked()
                                        && let Err(e) = open_file(&item.dir, path, reveal)
                                    {
                                        self.notice = Some(e);
                                    }
                                }
                                if ui.button("Copiar ruta").clicked() {
                                    copy = Some(path.display().to_string());
                                }
                            }
                            if item.phase != Phase::Complete && ui.button("Reintentar").clicked() {
                                item.retry();
                            }
                            if ui.button("Quitar de la lista").clicked() {
                                remove = Some(idx);
                            }
                        }
                    });
                    if !item.log.is_empty() {
                        egui::CollapsingHeader::new("Registro").show(ui, |ui| {
                            egui::Frame::new()
                                .fill(BG)
                                .inner_margin(9)
                                .corner_radius(6)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    for entry in &item.log {
                                        ui.add(
                                            Label::new(
                                                RichText::new(entry)
                                                    .monospace()
                                                    .color(DIM)
                                                    .size(12.0),
                                            )
                                            .wrap(),
                                        );
                                    }
                                });
                        });
                    }
                });
            });
        }
        if let Some(index) = remove {
            self.queue.items.remove(index);
        }
        if let Some(text) = copy {
            self.copy(&text);
        }
    }
}

fn progress(ui: &mut Ui, item: &Item) {
    let p = &item.progress;
    let color = match item.phase {
        Phase::Error => RED,
        Phase::Queued | Phase::Cancelled | Phase::Cancelling => DIM,
        _ => TEAL,
    };
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(color, item.status_label());
        ui.label(caption(item.options.preset.label()));
        if let Some(h) = item.options.resolution {
            ui.label(caption(&format!("{h}p exactos")));
        }
        if let Some(pct) = p.percent {
            ui.label(format!("{pct:.1} %"));
        }
        if let Some(size) = p.size_mib {
            let prefix = if p.estimated { "≈ " } else { "" };
            ui.label(caption(&format!("{prefix}{size:.1} MiB")));
        }
        if let Some(speed) = p.speed_mib {
            ui.label(caption(&format!("{speed:.2} MiB/s")));
        }
        if let Some(eta) = p.eta {
            ui.label(caption(&format!("ETA {}", clock(eta))));
        }
    });
    if matches!(item.phase, Phase::Merging | Phase::Processing) {
        return;
    }
    ui.add(
        ProgressBar::new(p.percent.unwrap_or_default() / 100.0)
            .animate(false)
            .desired_height(6.0)
            .fill(color),
    );
}
