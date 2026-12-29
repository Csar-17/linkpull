use std::path::{Component, Path, PathBuf, Prefix};

// La plantilla nunca contiene texto del enlace, título sin procesar ni rutas libres.
pub const TEMPLATE: &str = "%(title).96s [%(id).32s] [%(format_id).24s].%(ext)s";

fn reserved(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || matches!(
        stem.as_bytes(),
        [b'C', b'O', b'M', b'1'..=b'9'] | [b'L', b'P', b'T', b'1'..=b'9']
    )
}

pub fn safe_directory(path: &Path) -> bool {
    let mut parts = path.components();
    path.is_absolute()
        && matches!(parts.next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::UNC(..)))
        && parts.all(|part| match part {
            Component::RootDir => true,
            Component::Normal(name) => {
                let text = name.to_string_lossy();
                !text.ends_with([' ', '.'])
                    && !reserved(&text)
                    && !text.contains([':', '"', '<', '>', '|', '?', '*'])
                    && !text.chars().any(char::is_control)
            }
            _ => false,
        })
}

/// Solo se ofrecen acciones para archivos multimedia reales del destino elegido.
/// La comprobación canónica también rechaza enlaces simbólicos que salgan de él.
pub fn media_file(dir: &Path, path: &Path) -> Option<PathBuf> {
    const MEDIA: &[&str] = &[
        "mp4", "mkv", "webm", "mov", "flv", "avi", "m4v", "mp3", "m4a", "aac", "opus", "ogg",
        "oga", "flac", "wav", "weba", "ts", "3gp", "mka",
    ];
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !MEDIA.contains(&ext.as_str())
        || !safe_directory(path)
        || path.parent()? != dir
        || !path.is_file()
    {
        return None;
    }
    let canonical = path.canonicalize().ok()?;
    (canonical.parent()? == dir.canonicalize().ok()?
        && canonical.extension()?.eq_ignore_ascii_case(&ext))
    .then(|| path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_escapes_devices_and_executables() {
        for input in [
            r"..\media",
            r"C:\x\..\y",
            r"\\.\pipe\foo",
            r"C:\media:stream",
            r"C:\bad. ",
            r"C:\downloads\CON",
            r"C:\nul.txt",
            r"C:\com1",
        ] {
            assert!(!safe_directory(Path::new(input)));
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        assert!(safe_directory(dir));
        for name in ["música.mp4", "clip.mp4.exe"] {
            let path = dir.join(name);
            std::fs::write(&path, []).unwrap();
            assert_eq!(media_file(dir, &path).is_some(), name == "música.mp4");
            assert!(media_file(&dir.join("other"), &path).is_none());
        }
    }
}
