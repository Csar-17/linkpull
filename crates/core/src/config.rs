use crate::model::Preset;
use serde::{Deserialize, Serialize};
use std::{
    env,
    ffi::OsString,
    fs, io,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr, slice,
};
use windows_sys::Win32::{
    System::Com::CoTaskMemFree,
    UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub download_dir: PathBuf,
    pub default_preset: Preset,
    pub ytdlp_path: Option<PathBuf>,
    pub ffmpeg_path: Option<PathBuf>,
    pub max_concurrent: u8,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            download_dir: downloads(),
            default_preset: Preset::Best,
            ytdlp_path: None,
            ffmpeg_path: None,
            max_concurrent: 1,
        }
    }
}

fn downloads() -> PathBuf {
    let mut ptr = ptr::null_mut();
    // Windows devuelve una cadena UTF-16 terminada en NUL, propiedad del llamante.
    unsafe {
        let result = SHGetKnownFolderPath(&FOLDERID_Downloads, 0, ptr::null_mut(), &mut ptr);
        if !ptr.is_null() {
            let path = (result >= 0).then(|| {
                let mut len = 0;
                while *ptr.add(len) != 0 {
                    len += 1;
                }
                OsString::from_wide(slice::from_raw_parts(ptr, len))
            });
            CoTaskMemFree(ptr.cast());
            if let Some(path) = path {
                return path.into();
            }
        }
    }
    let home = PathBuf::from(env::var_os("USERPROFILE").unwrap_or_default());
    let spanish = home.join("Descargas");
    if spanish.is_dir() {
        spanish
    } else {
        home.join("Downloads")
    }
}

fn location(bin: &Path, roaming: Option<PathBuf>) -> io::Result<PathBuf> {
    let base = if bin.join("portable").is_file() {
        bin.to_owned()
    } else {
        roaming
            .ok_or_else(|| io::Error::other("APPDATA no está disponible"))?
            .join("linkpull")
    };
    Ok(base.join("config.toml"))
}

pub fn path() -> io::Result<PathBuf> {
    let exe = env::current_exe()?;
    location(
        exe.parent().unwrap(),
        env::var_os("APPDATA").map(PathBuf::from),
    )
}

impl Config {
    pub fn read(path: &Path) -> io::Result<Self> {
        let contents = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let mut config: Self = toml::from_str(&contents).map_err(io::Error::other)?;
        config.max_concurrent = config.max_concurrent.clamp(1, 2);
        Ok(config)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let data = toml::to_string(self).map_err(io::Error::other)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_is_lazy_portable_and_roundtrips() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let user = location(root, Some(root.join("roaming"))).unwrap();
        assert_eq!(user, root.join(r"roaming\linkpull\config.toml"));
        let mut config = Config::read(&user).unwrap();
        assert!(!user.parent().unwrap().exists());
        assert_eq!(config.max_concurrent, 1);
        config.default_preset = Preset::Original;
        config.download_dir = root.join("música y vídeos");
        config.ytdlp_path = Some(root.join("yt-dlp.exe"));
        config.ffmpeg_path = Some(root.join("ffmpeg.exe"));
        config.max_concurrent = 2;
        config.save(&user).unwrap();
        assert_eq!(Config::read(&user).unwrap(), config);
        let data: toml::Table = fs::read_to_string(user).unwrap().parse().unwrap();
        assert_eq!(data.len(), 5);
        fs::write(root.join("portable"), "").unwrap();
        let portable = location(root, None).unwrap();
        assert_eq!(portable, root.join("config.toml"));
        fs::write(&portable, "max_concurrent = 25").unwrap();
        assert_eq!(Config::read(&portable).unwrap().max_concurrent, 2);
        fs::write(&portable, "?").unwrap();
        assert!(Config::read(&portable).is_err());
    }
}
