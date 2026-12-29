use super::{AMBER, App, BG, DIM, TEAL, action, caption, card};
use arboard::Clipboard;
use eframe::egui::{
    self, Align, Button, ComboBox, Context, Event, Id, Key, Label, Layout, Modifiers, RichText,
    TextEdit, Ui, vec2,
};
use linkpull_core::model::{Preset, clock};

pub(super) fn presets(ui: &mut Ui, id: &str, current: &mut Preset) {
    ComboBox::from_id_salt(id)
        .width(239.0)
        .selected_text(current.label())
        .show_ui(ui, |ui| {
            for preset in Preset::ALL {
                ui.selectable_value(current, preset, preset.label());
            }
        });
}

impl App {
    pub(super) fn shortcuts(&mut self, ctx: &Context) {
        let (paste, folder) = ctx.input_mut(|i| {
            let mut value = None;
            i.events.retain(|e| {
                if let Event::Paste(text) = e {
                    value = Some(text.clone());
                    false
                } else {
                    true
                }
            });
            (value, i.consume_key(Modifiers::CTRL, Key::O))
        });
        if folder {
            self.folder();
        }
        if let Some(value) = paste {
            self.paste(value);
            ctx.memory_mut(|m| m.request_focus(Id::unique("url")));
        }
    }

    pub(super) fn input(&mut self, ui: &mut Ui) {
        let ready = self.scan.is_none() && self.tools.ytdlp.is_some();
        let ffmpeg = self.tools.ffmpeg.is_some();
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Enlace de vídeo o audio").strong().size(16.0));
            ui.horizontal(|ui| {
                let input = ui.add_sized(
                    [ui.available_width() - 201.0, 38.0],
                    TextEdit::singleline(&mut self.link)
                        .id(Id::unique("url"))
                        .margin(egui::Margin::symmetric(12, 9))
                        .align(egui::Align2::LEFT_CENTER)
                        .hint_text("https://…")
                        .char_limit(8192)
                        .background_color(BG),
                );
                if input.changed() {
                    self.changed();
                }
                let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if ui
                    .add_sized([78.0, 38.0], Button::new("Pegar"))
                    .on_hover_text("Ctrl+V")
                    .clicked()
                {
                    match Clipboard::new().and_then(|mut cb| cb.get_text()) {
                        Ok(text) => self.paste(text),
                        Err(_) => self.notice = Some("El portapapeles no contiene texto.".into()),
                    }
                    input.request_focus();
                }
                if self.analysis.is_some() {
                    if ui
                        .add_sized([100.0, 38.0], Button::new("Cancelar"))
                        .clicked()
                    {
                        self.analysis = None;
                    }
                } else if ui
                    .add_enabled(ready, Button::new("Analizar").min_size(vec2(100.0, 38.0)))
                    .on_hover_text("Enter")
                    .clicked()
                    || enter
                {
                    self.analyze(ui.ctx());
                }
            });
            if self.analysis.is_some() {
                ui.colored_label(TEAL, "Analizando el enlace…");
            }
            if let Some(p) = &self.preview {
                egui::Frame::new()
                    .inner_margin(12)
                    .corner_radius(8)
                    .fill(BG)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(Label::new(RichText::new(&p.title).size(16.0).strong()).truncate())
                            .on_hover_text(&p.title);
                        let duration = p
                            .duration
                            .map(clock)
                            .unwrap_or_else(|| "Duración desconocida".into());
                        let mut info =
                            format!("{}   ·   {}   ·   {}", p.channel, duration, p.extractor);
                        if !p.heights.is_empty() {
                            info.push_str("   ·   ");
                            info.push_str(
                                &p.heights
                                    .iter()
                                    .map(|h| format!("{h}p"))
                                    .collect::<Vec<_>>()
                                    .join("  "),
                            );
                        }
                        ui.add(Label::new(caption(&info)).truncate())
                            .on_hover_text(info);
                    });
            }
            if self.playlist_hint {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(AMBER, "Lista de reproducción");
                    ui.radio_value(&mut self.options.playlist, false, "Solo este vídeo")
                        .on_hover_text(
                            "Si el enlace solo identifica una lista, descarga su primer vídeo.",
                        );
                    ui.radio_value(&mut self.options.playlist, true, "Toda la lista");
                });
            }
            ui.horizontal(|ui| {
                let before = self.options.preset;
                ui.colored_label(DIM, "Preset");
                presets(ui, "preset", &mut self.options.preset);
                if before != self.options.preset {
                    self.options.resolution = None;
                }
                if let Some(p) = &self.preview
                    && !self.options.preset.audio()
                    && !p.heights.is_empty()
                {
                    let value = &mut self.options.resolution;
                    ComboBox::from_id_salt("resolution")
                        .width(127.0)
                        .selected_text(value.map_or("Automática".into(), |h| format!("{h}p")))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(value, None, "Automática");
                            for &h in &p.heights {
                                ui.selectable_value(value, Some(h), format!("{h}p exactos"));
                            }
                        })
                        .response
                        .on_hover_text(
                            "La resolución exacta prevalece sobre el límite del preset.",
                        );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = if self.queue.items.iter().any(|i| !i.phase.finished()) {
                        "Añadir a cola"
                    } else {
                        "Descargar"
                    };
                    if ui
                        .add_enabled(
                            ready && (ffmpeg || !self.options.needs_ffmpeg()),
                            action(label),
                        )
                        .clicked()
                    {
                        self.enqueue();
                    }
                });
            });
            if ffmpeg {
                ui.horizontal_wrapped(|ui| {
                    if !self.options.preset.audio() {
                        ui.checkbox(&mut self.options.subtitles, "Subtítulos (es/en)");
                    } else {
                        self.options.subtitles = false;
                    }
                    ui.checkbox(&mut self.options.thumbnail, "Portada incrustada");
                });
            } else if self.options.preset == Preset::Mp3 {
                ui.colored_label(
                    AMBER,
                    "Para convertir a MP3, selecciona ffmpeg.exe en Ajustes.",
                );
            }
            ui.separator();
            ui.horizontal(|ui| {
                let path = self.config.download_dir.display().to_string();
                ui.colored_label(DIM, "Guardar en");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Cambiar").on_hover_text("Ctrl+O").clicked() {
                        self.folder();
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(Label::new(&path).truncate()).on_hover_text(&path);
                    });
                });
            });
        });
    }
}
