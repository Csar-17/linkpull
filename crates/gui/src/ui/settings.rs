use super::{AMBER, App, TEAL, action, caption, card, input_bar::presets};
use eframe::egui::{self, Align, Context, Label, Layout, RichText, Ui};
use linkpull_core::tools;

#[derive(Clone, Copy)]
enum Kind {
    Ytdlp,
    Ffmpeg,
}

impl Kind {
    fn info(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Ytdlp => (
                "yt-dlp",
                "https://github.com/yt-dlp/yt-dlp/releases/latest",
                "winget install yt-dlp.yt-dlp",
            ),
            Self::Ffmpeg => (
                "ffmpeg",
                "https://ffmpeg.org/download.html",
                "winget install Gyan.FFmpeg",
            ),
        }
    }
}

impl App {
    fn tool_row(&mut self, ui: &mut Ui, kind: Kind, details: bool) {
        let (name, url, command) = kind.info();
        let (found, manual) = match kind {
            Kind::Ytdlp => (&self.tools.ytdlp, &self.config.ytdlp_path),
            Kind::Ffmpeg => (&self.tools.ffmpeg, &self.config.ffmpeg_path),
        };
        let current = found.as_ref().map(|t| t.path.clone());
        let configured = manual.clone();
        let missing = current.is_none();
        if !missing && !details {
            return;
        }
        ui.push_id(name, |ui| {
            ui.horizontal(|ui| {
                ui.add_sized([72.0, 30.0], Label::new(RichText::new(name).strong()));
                if ui.button("Seleccionar .exe").clicked()
                    && let Some(file) = rfd::FileDialog::new()
                        .set_title(format!("Seleccionar {name}.exe"))
                        .add_filter("Ejecutables de Windows", &["exe"])
                        .pick_file()
                {
                    if tools::executable(&file) {
                        match kind {
                            Kind::Ytdlp => self.config.ytdlp_path = Some(file),
                            Kind::Ffmpeg => self.config.ffmpeg_path = Some(file),
                        }
                        self.refresh(ui.ctx());
                    } else {
                        self.notice = Some("Selecciona un archivo .exe válido.".into());
                    }
                }
                if details && configured.is_some() && ui.button("Automático").clicked() {
                    match kind {
                        Kind::Ytdlp => self.config.ytdlp_path = None,
                        Kind::Ffmpeg => self.config.ffmpeg_path = None,
                    }
                    self.refresh(ui.ctx());
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Copiar winget").on_hover_text(command).clicked() {
                        self.copy(command);
                    }
                    ui.hyperlink_to("Sitio oficial", url);
                });
            });
            if details {
                if self.scan.is_some() {
                    ui.label(caption("Buscando…"));
                } else if let Some(file) = &current {
                    let text = file.display().to_string();
                    ui.add(Label::new(caption(&text)).truncate())
                        .on_hover_text(text);
                } else {
                    ui.colored_label(AMBER, "No encontrado");
                }
                if self.scan.is_none() && configured.is_some() && configured != current {
                    ui.colored_label(
                        AMBER,
                        "La ruta manual no respondió. Revisa el ejecutable seleccionado.",
                    );
                }
            }
        });
    }

    pub(super) fn missing_tools(&mut self, ui: &mut Ui) {
        card().inner_margin(15).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let help = if self.tools.ytdlp.is_none() { "Selecciona yt-dlp para empezar" }
                    else { "Añade ffmpeg para combinar pistas, convertir a MP3 e incrustar extras" };
                ui.label(RichText::new(help).strong().color(AMBER));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.link("Volver a buscar").clicked() { self.refresh(ui.ctx()); }
                });
            });
            self.tool_row(ui, Kind::Ytdlp, false);
            self.tool_row(ui, Kind::Ffmpeg, false);
            ui.label(caption("También puedes colocar los ejecutables junto a linkpull.exe. Los comandos se copian sin ejecutarse."));
        });
    }

    pub(super) fn settings_dialog(&mut self, ctx: &Context) {
        let response = egui::Modal::new(egui::Id::unique("settings"))
            .frame(card().inner_margin(22))
            .show(ctx, |ui| {
                ui.set_width(570.0);
                ui.label(RichText::new("Ajustes").size(22.0).strong());
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 155.0).max(230.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Preset predeterminado");
                            let old = self.config.default_preset;
                            presets(ui, "default", &mut self.config.default_preset);
                            if self.config.default_preset != old {
                                self.options.preset = self.config.default_preset;
                                self.options.resolution = None;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Descargas simultáneas");
                            ui.selectable_value(&mut self.config.max_concurrent, 1, "1");
                            ui.selectable_value(&mut self.config.max_concurrent, 2, "2");
                        });
                        ui.horizontal(|ui| {
                            if ui.button("Cambiar carpeta").clicked() {
                                self.folder();
                            }
                            let dir = self.config.download_dir.display().to_string();
                            ui.add(Label::new(caption(&dir)).truncate())
                                .on_hover_text(dir);
                        });
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.strong("Herramientas externas");
                            if ui.link("Volver a buscar").clicked() {
                                self.refresh(ctx);
                            }
                        });
                        self.tool_row(ui, Kind::Ytdlp, true);
                        self.tool_row(ui, Kind::Ffmpeg, true);
                        ui.add_space(2.0);
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(caption("Los cambios se guardan al modificar cada opción."));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(action("Cerrar")).on_hover_text("Esc").clicked() {
                            self.settings = false;
                        }
                    });
                });
                if self.scan.is_some() {
                    ui.colored_label(TEAL, "Comprobando versiones…");
                }
            });
        if response.should_close() {
            self.settings = false;
        }
    }
}
