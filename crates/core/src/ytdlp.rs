use crate::{
    filename::{TEMPLATE, safe_directory},
    model::{Options, Preset, Preview},
    tools::{Job, Tools, hidden},
};
use serde::Deserialize;
use std::{path::Path, process::Command};
use url::Url;

pub fn validate(input: &str) -> Result<Url, String> {
    let invalid = || "Introduce un enlace http:// o https:// válido, sin espacios.".to_owned();
    if input.starts_with('-')
        || input.contains(['\\', '"', '<', '>'])
        || input.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(invalid());
    }
    let (scheme, rest) = input.split_once("://").ok_or_else(invalid)?;
    if !matches!(scheme.to_ascii_lowercase().as_str(), "https" | "http")
        || rest.starts_with(['/', '?', '#'])
    {
        return Err(invalid());
    }
    let url = Url::parse(input).map_err(|_| invalid())?;
    if !url.has_host() || !url.username().is_empty() || url.password().is_some() {
        return Err(invalid());
    }
    Ok(url)
}

pub fn playlist_hint(url: &Url) -> bool {
    url.query_pairs().any(|(k, v)| k == "list" && !v.is_empty())
        || url
            .path_segments()
            .is_some_and(|mut parts| parts.any(|p| matches!(p, "playlist" | "playlists" | "sets")))
}

fn command(tools: &Tools) -> Result<Command, String> {
    let yt = tools
        .ytdlp
        .as_ref()
        .ok_or("Selecciona yt-dlp.exe en Ajustes.")?;
    let mut cmd = hidden(&yt.path);
    cmd.args([
        "--ignore-config",
        "--no-plugin-dirs",
        "--encoding",
        "utf-8",
        "--color",
        "never",
    ]);
    if let Some(ffmpeg) = &tools.ffmpeg {
        cmd.arg("--ffmpeg-location").arg(&ffmpeg.path);
    }
    Ok(cmd)
}

fn analysis_command(tools: &Tools, link: &str) -> Result<Command, String> {
    validate(link)?;
    let mut cmd = command(tools)?;
    cmd.args([
        "-J",
        "--no-playlist",
        "--no-warnings",
        "--playlist-items",
        "1",
        "--",
        link,
    ]);
    Ok(cmd)
}

pub fn analyze(job: &Job, tools: &Tools, link: &str) -> Result<Preview, String> {
    let out = job
        .spawn(&mut analysis_command(tools, link)?)
        .and_then(|c| c.wait_with_output())
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        let error = String::from_utf8_lossy(&out.stderr);
        return Err(error
            .lines()
            .rev()
            .find(|s| !s.is_empty())
            .unwrap_or("Falló el análisis de yt-dlp.")
            .chars()
            .take(800)
            .collect());
    }
    let mut preview =
        parse_metadata(&out.stdout).map_err(|e| format!("Respuesta de yt-dlp inválida. {e}"))?;
    preview.playlist |= playlist_hint(&validate(link)?);
    Ok(preview)
}

#[derive(Deserialize)]
struct Metadata {
    title: Option<String>,
    channel: Option<String>,
    uploader: Option<String>,
    duration: Option<f64>,
    extractor: Option<String>,
    extractor_key: Option<String>,
    formats: Option<Vec<Format>>,
    #[serde(rename = "_type")]
    kind: Option<String>,
    playlist_id: Option<String>,
    entries: Option<Vec<Option<Metadata>>>,
}

#[derive(Deserialize)]
struct Format {
    height: Option<f64>,
    vcodec: Option<String>,
}

fn parse_metadata(bytes: &[u8]) -> serde_json::Result<Preview> {
    let root: Metadata = serde_json::from_slice(bytes)?;
    let playlist = root.entries.is_some()
        || root.playlist_id.is_some()
        || matches!(root.kind.as_deref(), Some("playlist" | "multi_video"));
    let item = root
        .entries
        .as_ref()
        .and_then(|entries| entries.iter().flatten().next())
        .unwrap_or(&root);
    let mut heights = item
        .formats
        .iter()
        .flatten()
        .filter(|f| f.vcodec.as_deref() != Some("none"))
        .filter_map(|f| f.height.filter(|h| *h >= 1.0).map(|h| h.round() as u32))
        .collect::<Vec<_>>();
    heights.sort_unstable_by(|a, b| b.cmp(a));
    heights.dedup();
    Ok(Preview {
        title: item
            .title
            .clone()
            .or_else(|| root.title.clone())
            .unwrap_or_else(|| "Sin título".into()),
        channel: item
            .channel
            .clone()
            .or_else(|| item.uploader.clone())
            .unwrap_or_else(|| "Canal desconocido".into()),
        duration: item.duration.map(|s| s.round() as u64),
        extractor: item
            .extractor_key
            .clone()
            .or_else(|| item.extractor.clone())
            .unwrap_or_else(|| "Vídeo".into()),
        heights,
        playlist,
    })
}

fn format_selector(options: &Options, ffmpeg: bool) -> String {
    let cap = match options.preset {
        Preset::Mp3 => return "bestaudio/best".into(),
        Preset::Original => return "bestaudio[ext=m4a]/bestaudio".into(),
        Preset::Mp4FullHd => "[height<=1080]",
        Preset::Mp4Hd => "[height<=720]",
        Preset::Mp4Sd => "[height<=480]",
        Preset::Best => "",
    };
    let filter = options
        .resolution
        .map_or_else(|| cap.into(), |h| format!("[height={h}]"));
    match (options.preset == Preset::Best, ffmpeg) {
        (true, true) => format!("bestvideo*{filter}+bestaudio/best{filter}"),
        (true, false) => format!("best{filter}[ext=mp4]/best{filter}"),
        (false, true) => format!(
            "bestvideo{filter}[ext=mp4]+bestaudio[ext=m4a]/best{filter}[ext=mp4]/bestvideo{filter}+bestaudio/best{filter}"
        ),
        (false, false) => format!("best{filter}[ext=mp4]"),
    }
}

pub const DOWNLOAD: &str = "download:LP_PROGRESS|%(info.vcodec)s|%(progress._percent)s|%(progress.speed)s|%(progress.eta)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s";
pub const POSTPROCESS: &str = "postprocess:LP_POST|%(progress.postprocessor)s|%(progress.status)s";

pub fn download_command(
    tools: &Tools,
    link: &str,
    dir: &Path,
    options: &Options,
) -> Result<Command, String> {
    validate(link)?;
    if !safe_directory(dir) {
        return Err("Elige una carpeta de destino válida.".into());
    }
    let ffmpeg = tools.ffmpeg.is_some();
    if options.needs_ffmpeg() && !ffmpeg {
        return Err("Esta opción requiere ffmpeg. Configúralo en Ajustes.".into());
    }
    let mut cmd = command(tools)?;
    cmd.args([
        "--no-simulate",
        "--newline",
        "--progress",
        "--progress-delta",
        "0.2",
        "--progress-template",
        DOWNLOAD,
        "--progress-template",
        POSTPROCESS,
        // --print silencia por defecto los avisos de archivos ya descargados.
        "--no-quiet",
        "--print",
        "after_move:LP_FILE|%(filepath)j",
        "--windows-filenames",
        "--no-overwrites",
        "--no-write-playlist-metafiles",
        "-P",
    ])
    .arg(dir)
    .args(["-o", TEMPLATE]);
    if options.playlist {
        cmd.arg("--yes-playlist");
    } else {
        // --no-playlist no limita por sí solo una URL que solo representa una lista.
        cmd.args(["--no-playlist", "--playlist-items", "1"]);
    }
    cmd.arg("-f").arg(format_selector(options, ffmpeg));
    match options.preset {
        Preset::Mp3 => {
            cmd.args(["-x", "--audio-format", "mp3", "--audio-quality", "0"]);
        }
        Preset::Original => {}
        Preset::Best if ffmpeg => {
            cmd.args([
                "--merge-output-format",
                "mp4/mkv",
                "--remux-video",
                "webm>mkv",
            ]);
        }
        _ if ffmpeg => {
            cmd.args(["--merge-output-format", "mp4", "--remux-video", "mp4"]);
        }
        _ => {}
    }
    if options.subtitles {
        cmd.args(["--write-subs", "--sub-langs", "es.*,en.*", "--embed-subs"]);
    }
    if options.thumbnail {
        cmd.arg("--embed-thumbnail");
    }
    cmd.arg("--").arg(link);
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::Tool;

    fn tools() -> Tools {
        let tool = |name: &str| {
            Some(Tool {
                path: Path::new(r"C:\Mis herramientas").join(name),
                version: String::new(),
            })
        };
        Tools {
            ytdlp: tool("yt-dlp.exe"),
            ffmpeg: tool("ffmpeg.exe"),
        }
    }

    #[test]
    fn validates_urls_without_shell_parsing() {
        for bad in [
            "",
            " ",
            "-flag",
            "--https://abc",
            "file:///C:/local",
            "javascript:alert(1)",
            "http://",
            "https:///example.org",
            "https://a b",
            " https://a",
            "https://a\n",
            "https://a\\x",
            "https://user:pass@a",
        ] {
            assert!(validate(bad).is_err(), "{bad:?}");
        }
        for good in [
            "http://example.org",
            "HTTPS://a.test/a?b=1&c=2",
            "https://[::1]:443/%20",
        ] {
            assert!(validate(good).is_ok());
        }
        assert!(playlist_hint(
            &validate("https://example.org/watch?v=1&list=x").unwrap()
        ));
    }

    #[test]
    fn builds_direct_commands_with_one_trailing_url_for_every_preset() {
        let url = "https://example.org/v?q=1&whoami&x=%PATH%";
        let tools = tools();
        let dir = Path::new(r"C:\Descargas & vídeos");
        let analysis = analysis_command(&tools, url).unwrap();
        assert!(analysis.get_args().eq([
            "--ignore-config",
            "--no-plugin-dirs",
            "--encoding",
            "utf-8",
            "--color",
            "never",
            "--ffmpeg-location",
            r"C:\Mis herramientas\ffmpeg.exe",
            "-J",
            "--no-playlist",
            "--no-warnings",
            "--playlist-items",
            "1",
            "--",
            url
        ]));
        for preset in Preset::ALL {
            for playlist in [true, false] {
                let options = Options {
                    preset,
                    playlist,
                    ..Options::default()
                };
                let cmd = download_command(&tools, url, dir, &options).unwrap();
                assert_eq!(cmd.get_program(), r"C:\Mis herramientas\yt-dlp.exe");
                let args: Vec<_> = cmd.get_args().map(|s| s.to_str().unwrap()).collect();
                assert_eq!(&args[args.len() - 2..], ["--", url]);
                assert_eq!(args.iter().filter(|&&s| s == url).count(), 1);
                assert_eq!(args.contains(&"--yes-playlist"), playlist);
                assert_eq!(args.contains(&"--no-playlist"), !playlist);
                assert_eq!(args.contains(&"--playlist-items"), !playlist);
                assert!(args.contains(&TEMPLATE));
                assert!(args.contains(&"--no-quiet"));
                assert!(args.contains(&DOWNLOAD) && args.contains(&POSTPROCESS));
                assert!(!args.contains(&"/c") && !args.contains(&"cmd.exe"));
                let expected = match preset {
                    Preset::Best => "mp4/mkv",
                    Preset::Mp4FullHd => "height<=1080",
                    Preset::Mp4Hd => "height<=720",
                    Preset::Mp4Sd => "height<=480",
                    Preset::Mp3 => "mp3",
                    Preset::Original => "bestaudio[ext=m4a]",
                };
                assert!(args.iter().any(|a| a.contains(expected)));
            }
        }
        let mut missing = tools;
        missing.ffmpeg = None;
        let mut opt = Options {
            preset: Preset::Mp3,
            ..Options::default()
        };
        assert!(download_command(&missing, url, dir, &opt).is_err());
        opt.preset = Preset::Best;
        opt.resolution = Some(1440);
        assert!(format_selector(&opt, false).contains("[height=1440]"));
        assert!(!format_selector(&opt, false).contains('+'));
        assert!(download_command(&missing, "--exec", dir, &opt).is_err());
    }

    #[test]
    fn preview_uses_first_item_and_deduplicates_video_formats() {
        let json = br#"{"_type":"playlist","entries":[null,{"title":"Intro","uploader":"Test","duration":63.7,"extractor":"abc","formats":[{"height":360},{"height":1080},{"height":360},{"vcodec":"none","height":55}]}]}"#;
        let p = parse_metadata(json).unwrap();
        assert!(p.playlist);
        assert_eq!(p.title, "Intro");
        assert_eq!(p.channel, "Test");
        assert_eq!(p.extractor, "abc");
        assert_eq!(p.duration, Some(64));
        assert_eq!(p.heights, [1080, 360]);
    }
}
