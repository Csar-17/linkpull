#[path = "ui/mod.rs"]
mod ui;

use arboard::Clipboard;
use eframe::egui::{self, Context};
use linkpull_core::{
    config::{self, Config},
    model::{Options, Preview},
    queue::Queue,
    tools::{self, Job, Task, Tools},
    ytdlp,
};
use std::{
    io,
    sync::mpsc::{self, Receiver, TryRecvError},
};

// Cada operación posee su canal y su proceso. Al reemplazarla se descartan
// también las respuestas tardías del enlace o de las rutas anteriores.
struct Pending<T> {
    _task: Task,
    rx: Receiver<T>,
}

impl<T: Send + 'static> Pending<T> {
    fn start(ctx: &Context, work: impl FnOnce(&Job) -> T + Send + 'static) -> io::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let task = Task::start(move |job| {
            if tx.send(work(job)).is_ok() {
                ctx.request_repaint();
            }
        })?;
        Ok(Self { _task: task, rx })
    }

    fn take(slot: &mut Option<Self>) -> Option<T> {
        match slot.as_ref()?.rx.try_recv() {
            Ok(value) => {
                *slot = None;
                Some(value)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                *slot = None;
                None
            }
        }
    }
}

pub struct App {
    config: Config,
    tools: Tools,
    scan: Option<Pending<Tools>>,
    analysis: Option<Pending<Result<Preview, String>>>,
    preview: Option<Preview>,
    options: Options,
    link: String,
    playlist_hint: bool,
    notice: Option<String>,
    settings: bool,
    queue: Queue,
    logo: egui::TextureHandle,
}

impl App {
    pub fn new(ctx: &Context, icon: egui::IconData) -> Self {
        ui::theme(ctx);
        let (config, notice) = match config::path().and_then(|p| Config::read(&p)) {
            Ok(value) => (value, None),
            Err(e) => (
                Config::default(),
                Some(format!("No se pudo leer config.toml. {e}")),
            ),
        };
        let options = Options {
            preset: config.default_preset,
            ..Options::default()
        };
        let wake = ctx.clone();
        let mut app = Self {
            config,
            tools: Tools::default(),
            scan: None,
            analysis: None,
            preview: None,
            options,
            link: String::new(),
            playlist_hint: false,
            notice,
            settings: false,
            queue: Queue::new(move || wake.request_repaint()),
            logo: ctx.load_texture(
                "LinkPull",
                egui::ColorImage::from_rgba_unmultiplied([64, 64], &icon.rgba),
                Default::default(),
            ),
        };
        app.refresh(ctx);
        app
    }

    fn refresh(&mut self, ctx: &Context) {
        self.analysis = None;
        let config = self.config.clone();
        match Pending::start(ctx, move |job| tools::detect(job, &config)) {
            Ok(scan) => self.scan = Some(scan),
            Err(e) => self.notice = Some(e.to_string()),
        }
    }

    fn changed(&mut self) {
        self.analysis = None;
        self.preview = None;
        self.options.playlist = false;
        self.options.resolution = None;
        self.playlist_hint =
            ytdlp::validate(&self.link).is_ok_and(|url| ytdlp::playlist_hint(&url));
        self.notice = None;
    }

    fn paste(&mut self, value: String) {
        self.link = value.trim().to_owned();
        self.changed();
        self.notice = ytdlp::validate(&self.link).err();
    }

    fn analyze(&mut self, ctx: &Context) {
        if let Err(e) = ytdlp::validate(&self.link) {
            self.notice = Some(e);
            return;
        }
        if self.tools.ytdlp.is_none() || self.scan.is_some() {
            self.notice = Some("Comprueba yt-dlp en Ajustes antes de analizar.".into());
            return;
        }
        self.notice = None;
        let tools = self.tools.clone();
        let url = self.link.clone();
        match Pending::start(ctx, move |job| ytdlp::analyze(job, &tools, &url)) {
            Ok(work) => self.analysis = Some(work),
            Err(e) => self.notice = Some(e.to_string()),
        }
    }

    fn enqueue(&mut self) {
        let dir = self.config.download_dir.clone();
        if let Err(e) = ytdlp::download_command(&self.tools, &self.link, &dir, &self.options) {
            self.notice = Some(e);
            return;
        }
        let title = self
            .preview
            .as_ref()
            .filter(|_| !self.options.playlist)
            .map_or_else(|| self.link.clone(), |p| p.title.clone());
        self.queue.add(
            std::mem::take(&mut self.link),
            title,
            dir,
            self.options.clone(),
        );
        self.changed();
        self.queue.poll(&self.tools, self.config.max_concurrent);
    }

    fn folder(&mut self) {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title("Carpeta de descarga")
            .set_directory(&self.config.download_dir)
            .pick_folder()
        {
            self.config.download_dir = dir;
        }
    }

    fn copy(&mut self, text: &str) {
        self.notice = Clipboard::new()
            .and_then(|mut cb| cb.set_text(text))
            .err()
            .map(|e| e.to_string());
    }
}

impl eframe::App for App {
    fn logic(&mut self, _: &Context, _: &mut eframe::Frame) {
        if let Some(tools) = Pending::take(&mut self.scan) {
            self.tools = tools;
            if self.tools.ffmpeg.is_none() {
                self.options.thumbnail = false;
                self.options.subtitles = false;
            }
        }
        if let Some(result) = Pending::take(&mut self.analysis) {
            match result {
                Ok(preview) => {
                    self.playlist_hint |= preview.playlist;
                    self.preview = Some(preview);
                }
                Err(error) => self.notice = Some(error),
            }
        }
        self.queue.poll(&self.tools, self.config.max_concurrent);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let before = self.config.clone();
        self.draw(ui);
        if self.config != before
            && let Err(e) = config::path().and_then(|p| self.config.save(&p))
        {
            self.notice = Some(format!("No se pudieron guardar los ajustes. {e}"));
        }
    }
}
