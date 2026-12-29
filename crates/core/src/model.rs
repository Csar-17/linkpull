use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    #[default]
    Best,
    Mp4FullHd,
    Mp4Hd,
    Mp4Sd,
    Mp3,
    Original,
}

impl Preset {
    pub const ALL: [Self; 6] = [
        Self::Best,
        Self::Mp4FullHd,
        Self::Mp4Hd,
        Self::Mp4Sd,
        Self::Mp3,
        Self::Original,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Best => "Mejor calidad (MP4/MKV)",
            Self::Mp4FullHd => "1080p MP4",
            Self::Mp4Hd => "720p MP4",
            Self::Mp4Sd => "480p MP4",
            Self::Mp3 => "Solo audio — MP3",
            Self::Original => "Solo audio — M4A / Original",
        }
    }

    pub fn audio(self) -> bool {
        matches!(self, Self::Mp3 | Self::Original)
    }
}

#[derive(Default, Clone, Debug)]
pub struct Options {
    pub preset: Preset,
    pub resolution: Option<u32>,
    pub playlist: bool,
    pub subtitles: bool,
    pub thumbnail: bool,
}

impl Options {
    pub fn needs_ffmpeg(&self) -> bool {
        self.preset == Preset::Mp3 || self.thumbnail || self.subtitles
    }
}

#[derive(Debug)]
pub struct Preview {
    pub title: String,
    pub channel: String,
    pub duration: Option<u64>,
    pub extractor: String,
    pub heights: Vec<u32>,
    pub playlist: bool,
}

pub fn clock(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}
