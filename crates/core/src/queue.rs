//! Cola FIFO. Los lectores de stdout/stderr duermen en E/S y notifican por eventos.
use crate::{
    filename::media_file,
    model::Options,
    tools::{Job, Task, Tools},
    ytdlp,
};
use std::{
    collections::VecDeque,
    fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
};

const MIB: f64 = 1_048_576.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Queued,
    Starting,
    Video,
    Audio,
    Merging,
    Processing,
    Cancelling,
    Cancelled,
    Complete,
    Error,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Queued => "En cola",
            Self::Starting => "Preparando",
            Self::Video => "Descargando vídeo",
            Self::Audio => "Descargando audio",
            Self::Merging => "Combinando con ffmpeg",
            Self::Processing => "Procesando con ffmpeg",
            Self::Cancelling => "Cancelando",
            Self::Cancelled => "Cancelado",
            Self::Complete => "Completado",
            Self::Error => "Error",
        }
    }

    pub fn finished(self) -> bool {
        matches!(self, Self::Cancelled | Self::Complete | Self::Error)
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Progress {
    pub percent: Option<f32>,
    pub speed_mib: Option<f64>,
    pub eta: Option<u64>,
    pub size_mib: Option<f64>,
    pub estimated: bool,
}

#[derive(Debug, PartialEq)]
enum Event {
    Transfer(Phase, Progress),
    Phase(Phase),
    File(PathBuf),
    Log(String),
    Error(String),
    Done(Result<Option<u64>, String>),
}

fn number(s: &str) -> Option<f64> {
    s.trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.0)
}

fn parse_line(line: &str) -> Event {
    let fields: Vec<_> = line.split('|').collect();
    match fields.as_slice() {
        ["LP_PROGRESS", codec, pct, speed, eta, size, estimate] => {
            let total = number(size);
            Event::Transfer(
                if *codec == "none" {
                    Phase::Audio
                } else {
                    Phase::Video
                },
                Progress {
                    percent: number(pct.trim_end_matches('%')).map(|x| x.min(100.0) as f32),
                    speed_mib: number(speed).map(|x| x / MIB),
                    eta: number(eta).map(|x| x as u64),
                    size_mib: total.or_else(|| number(estimate)).map(|x| x / MIB),
                    estimated: total.is_none() && number(estimate).is_some(),
                },
            )
        }
        ["LP_POST", "Merger" | "FFmpegMerger", "started"] => Event::Phase(Phase::Merging),
        [
            "LP_POST",
            "ExtractAudio" | "VideoRemuxer" | "EmbedSubtitle" | "EmbedThumbnail" | "VideoConvertor",
            "started",
        ] => Event::Phase(Phase::Processing),
        ["LP_FILE", path] => match serde_json::from_str(path) {
            Ok(path) => Event::File(path),
            Err(_) => Event::Error("Ruta de salida inválida.".into()),
        },
        _ if line.starts_with("ERROR:") => Event::Error(line.chars().take(1024).collect()),
        _ => Event::Log(line.chars().take(1024).collect()),
    }
}

fn read_lines(
    stream: impl Read,
    dir: &Path,
    notify: &impl Fn(Event),
) -> Result<Option<PathBuf>, String> {
    let mut reader = BufReader::new(stream);
    let mut bytes = Vec::new();
    let mut last_file = None;
    loop {
        bytes.clear();
        if reader
            .read_until(b'\n', &mut bytes)
            .map_err(|e| e.to_string())?
            == 0
        {
            break;
        }
        let text = String::from_utf8_lossy(&bytes);
        let line = text.trim();
        if line.is_empty() {
            continue;
        }
        match parse_line(line) {
            Event::File(path) => match media_file(dir, &path) {
                Some(path) => {
                    last_file = Some(path.clone());
                    notify(Event::File(path));
                }
                None => notify(Event::Error(
                    "Archivo fuera del destino, ausente o de tipo no permitido.".into(),
                )),
            },
            event => notify(event),
        }
    }
    Ok(last_file)
}

fn final_size(path: &Path) -> Option<u64> {
    fs::metadata(path)
        .ok()
        .filter(|m| m.is_file())
        .map(|m| m.len())
}

fn run(
    job: &Job,
    mut cmd: Command,
    dir: &Path,
    notify: &(impl Fn(Event) + Sync),
) -> Result<Option<u64>, String> {
    fs::create_dir_all(dir).map_err(|e| format!("No se pudo crear la carpeta. {e}"))?;
    let mut child = job
        .spawn(&mut cmd)
        .map_err(|e| format!("No se pudo iniciar yt-dlp. {e}"))?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let result = thread::scope(|scope| {
        let err = scope.spawn(|| read_lines(stderr, dir, notify));
        let out = read_lines(stdout, dir, notify);
        let err = err.join().unwrap();
        Ok::<_, String>(out?.or(err?))
    });
    let status = child.wait().map_err(|e| e.to_string())?;
    let last_file = result?;
    if status.success() {
        // Medir tras el cierre de yt-dlp, fuera del hilo de la interfaz.
        Ok(last_file.as_deref().and_then(final_size))
    } else {
        Err(format!("yt-dlp terminó con {status}."))
    }
}

pub struct Item {
    pub id: u64,
    pub link: String,
    pub title: String,
    pub dir: PathBuf,
    pub options: Options,
    pub phase: Phase,
    pub progress: Progress,
    pub file: Option<PathBuf>,
    pub count: usize,
    pub log: VecDeque<String>,
    pub error: Option<String>,
    task: Option<Task>,
}

impl Item {
    pub fn card_title(&self) -> &str {
        if self.title != self.link && !self.title.trim().is_empty() {
            return &self.title;
        }
        self.file
            .as_deref()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .unwrap_or(&self.link)
    }

    fn log(&mut self, line: String) {
        if self.log.len() == 24 {
            self.log.pop_front();
        }
        self.log.push_back(line);
    }

    fn update(&mut self, event: Event) {
        if self.phase == Phase::Cancelling && !matches!(event, Event::Done(_)) {
            return;
        }
        match event {
            Event::Transfer(phase, progress) => {
                self.phase = if self.options.preset.audio() {
                    Phase::Audio
                } else {
                    phase
                };
                self.progress = progress;
            }
            Event::Phase(phase) => {
                self.phase = phase;
                // Las cifras de la última pista no describen el trabajo de ffmpeg.
                self.progress = Progress::default();
            }
            Event::File(path) => {
                self.log(path.display().to_string());
                self.file = Some(path);
                self.count += 1;
            }
            Event::Log(line) => self.log(line),
            Event::Error(error) => {
                self.log(error.clone());
                self.error = Some(error);
            }
            Event::Done(result) => {
                self.task = None;
                if self.phase == Phase::Cancelling {
                    self.phase = Phase::Cancelled;
                    self.error = None;
                } else if self.error.is_some() || result.is_err() || self.file.is_none() {
                    self.phase = Phase::Error;
                    if self.error.is_none() {
                        let error = result
                            .err()
                            .unwrap_or_else(|| "yt-dlp no informó de un archivo de salida.".into());
                        self.log(error.clone());
                        self.error = Some(error);
                    }
                } else {
                    self.phase = Phase::Complete;
                    self.progress = Progress {
                        percent: Some(100.0),
                        size_mib: result.ok().flatten().map(|bytes| bytes as f64 / MIB),
                        ..Progress::default()
                    };
                }
                self.progress.speed_mib = None;
                self.progress.eta = None;
            }
        }
    }

    pub fn cancel(&mut self) {
        if self.phase == Phase::Queued {
            self.phase = Phase::Cancelled;
        } else if self.task.take().is_some() {
            self.phase = Phase::Cancelling;
        }
    }

    pub fn retry(&mut self) {
        if self.phase.finished() {
            self.phase = Phase::Queued;
            self.progress = Progress::default();
            self.file = None;
            self.count = 0;
            self.error = None;
            self.log.clear();
        }
    }
}

pub struct Queue {
    pub items: Vec<Item>,
    next_id: u64,
    tx: SyncSender<(u64, Event)>,
    rx: Receiver<(u64, Event)>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Queue {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        let (tx, rx) = mpsc::sync_channel(128);
        Self {
            items: Vec::new(),
            next_id: 0,
            tx,
            rx,
            wake: Arc::new(wake),
        }
    }

    pub fn add(&mut self, link: String, title: String, dir: PathBuf, options: Options) {
        self.next_id += 1;
        self.items.push(Item {
            id: self.next_id,
            link,
            title,
            dir,
            options,
            phase: Phase::Queued,
            progress: Progress::default(),
            file: None,
            count: 0,
            task: None,
            log: VecDeque::new(),
            error: None,
        });
    }

    pub fn poll(&mut self, tools: &Tools, limit: u8) {
        for (id, event) in self.rx.try_iter() {
            if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
                item.update(event);
            }
        }
        let mut active: Vec<_> = self
            .items
            .iter()
            .filter(|i| i.task.is_some() || i.phase == Phase::Cancelling)
            .map(|i| (i.link.clone(), i.dir.clone()))
            .collect();
        for item in &mut self.items {
            if active.len() >= usize::from(limit.clamp(1, 2)) {
                break;
            }
            // Dos presets del mismo vídeo pueden compartir los ficheros .part.
            if item.phase != Phase::Queued
                || active
                    .iter()
                    .any(|(link, dir)| *link == item.link && *dir == item.dir)
            {
                continue;
            }
            let id = item.id;
            let dir = item.dir.clone();
            let tx = self.tx.clone();
            let wake = self.wake.clone();
            let launch =
                ytdlp::download_command(tools, &item.link, &dir, &item.options).and_then(|cmd| {
                    Task::start(move |job| {
                        let notify = |event| {
                            if tx.send((id, event)).is_ok() {
                                wake();
                            }
                        };
                        let result = run(job, cmd, &dir, &notify);
                        notify(Event::Done(result));
                    })
                    .map_err(|e| e.to_string())
                });
            match launch {
                Ok(task) => {
                    item.phase = Phase::Starting;
                    item.task = Some(task);
                    active.push((item.link.clone(), item.dir.clone()));
                }
                Err(e) => item.update(Event::Done(Err(e))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_download_audio_unknown_estimate_and_merge() {
        let line = "LP_PROGRESS|avc1|42.5|1572864|27|10485760|NA";
        assert_eq!(
            parse_line(line),
            Event::Transfer(
                Phase::Video,
                Progress {
                    percent: Some(42.5),
                    speed_mib: Some(1.5),
                    eta: Some(27),
                    size_mib: Some(10.0),
                    estimated: false,
                }
            )
        );
        assert_eq!(
            parse_line("LP_PROGRESS|none|NA|NA|NA|NA|NA"),
            Event::Transfer(Phase::Audio, Progress::default())
        );
        let Event::Transfer(_, p) = parse_line("LP_PROGRESS|none|102.5|NA|NA|NA|2097152") else {
            panic!()
        };
        assert!(p.estimated);
        assert_eq!(p.size_mib, Some(2.0));
        assert_eq!(p.percent, Some(100.0));
        assert_eq!(
            parse_line("LP_POST|Merger|started"),
            Event::Phase(Phase::Merging)
        );
        assert_eq!(
            parse_line("LP_POST|ExtractAudio|started"),
            Event::Phase(Phase::Processing)
        );
        assert_eq!(
            parse_line("ERROR: HTTP 403"),
            Event::Error("ERROR: HTTP 403".into())
        );
        assert_eq!(
            parse_line(r#"LP_FILE|"C:\\Media\\a.mp4""#),
            Event::File(r"C:\Media\a.mp4".into())
        );
    }

    #[test]
    fn merge_hides_track_sizes_and_completion_uses_the_file_on_disk() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("Prueba [616+140].mp4");
        let mut queue = Queue::new(|| {});
        queue.add(
            "https://example.com".into(),
            "Prueba".into(),
            temp.path().into(),
            Options::default(),
        );
        let item = &mut queue.items[0];
        item.update(parse_line("LP_PROGRESS|vp9|100|NA|0|49912218|NA"));
        item.update(parse_line("LP_PROGRESS|none|100|1048576|0|NA|3670016"));
        assert_eq!(item.progress.size_mib, Some(3.5));
        assert!(item.progress.estimated);
        item.update(parse_line("LP_POST|Merger|started"));
        assert_eq!(item.phase, Phase::Merging);
        assert_eq!(item.progress, Progress::default());

        fs::File::create(&path)
            .unwrap()
            .set_len(53_608_448)
            .unwrap();
        item.update(Event::File(path.clone()));
        item.update(Event::Done(Ok(final_size(&path))));
        assert_eq!(item.phase, Phase::Complete);
        assert_eq!(item.progress.percent, Some(100.0));
        assert_eq!(item.progress.size_mib, Some(51.125));
        assert!(!item.progress.estimated);
        assert_eq!(item.card_title(), "Prueba");
    }

    #[test]
    fn direct_download_uses_filename_and_keeps_link_for_tooltip() {
        let link = "https://youtu.be/example";
        let mut queue = Queue::new(|| {});
        queue.add(
            link.into(),
            link.into(),
            r"C:\Media".into(),
            Options::default(),
        );
        let item = &mut queue.items[0];
        assert_eq!(item.card_title(), link);
        item.update(Event::File(r"C:\Media\Vídeo & audio [616+140].mp4".into()));
        assert_eq!(item.card_title(), "Vídeo & audio [616+140].mp4");
        assert_eq!(item.link, link);
        item.update(Event::Done(Ok(None)));
        assert_eq!(item.card_title(), "Vídeo & audio [616+140].mp4");
        item.retry();
        assert_eq!(item.card_title(), link);
    }

    #[test]
    fn missing_final_metadata_does_not_reuse_the_last_estimate() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("audio.mp3");
        let mut queue = Queue::new(|| {});
        queue.add(
            "https://example.com".into(),
            "Audio".into(),
            temp.path().into(),
            Options::default(),
        );
        let item = &mut queue.items[0];
        item.update(parse_line("LP_PROGRESS|none|100|NA|0|NA|3670016"));
        item.update(Event::File(path.clone()));
        item.update(Event::Done(Ok(final_size(&path))));
        assert_eq!(item.phase, Phase::Complete);
        assert_eq!(item.progress.size_mib, None);
        assert!(!item.progress.estimated);
    }

    #[test]
    fn cancel_retry_and_error_are_distinct_from_completion() {
        let mut queue = Queue::new(|| {});
        queue.add(
            "https://example.com".into(),
            "Test".into(),
            r"C:\Media".into(),
            Options::default(),
        );
        let item = &mut queue.items[0];
        item.cancel();
        assert_eq!(item.phase, Phase::Cancelled);
        item.retry();
        assert_eq!(item.phase, Phase::Queued);
        for i in 0..50 {
            item.update(Event::Log(i.to_string()));
        }
        assert_eq!(item.log.len(), 24);
        item.update(parse_line("ERROR: vídeo privado"));
        item.update(Event::Done(Err("status 1".into())));
        assert_eq!(item.error.as_deref(), Some("ERROR: vídeo privado"));
        assert_eq!(item.phase, Phase::Error);
        item.retry();
        item.update(Event::File("video.mp4".into()));
        item.update(Event::Done(Ok(None)));
        assert_eq!(item.phase, Phase::Complete);
        assert_eq!(item.progress.percent, Some(100.0));
        assert_eq!(item.progress.size_mib, None);
    }
}
