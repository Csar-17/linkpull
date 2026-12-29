//! Resolución explícita de ejecutables y ciclo de vida de los procesos de Windows.
use crate::config::Config;
use std::{
    env, io,
    io::Read,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    ptr,
    sync::{Arc, Mutex},
    thread,
};
use windows_sys::Win32::System::{
    JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    },
    Threading::{CREATE_NO_WINDOW, WaitForSingleObject},
};

#[derive(Clone, Debug)]
pub struct Tool {
    pub path: PathBuf,
    pub version: String,
}

#[derive(Default, Debug, Clone)]
pub struct Tools {
    pub ytdlp: Option<Tool>,
    pub ffmpeg: Option<Tool>,
}

pub fn hidden(exe: &Path) -> Command {
    let mut command = Command::new(exe);
    command
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null());
    command
}

// Solo Task puede cerrar el handle. Al soltarlo se detiene también cualquier
// ffmpeg iniciado por yt-dlp, sin sondear procesos desde la interfaz.
pub struct Task(Arc<Job>);
pub struct Job(Mutex<Option<OwnedHandle>>);

impl Task {
    pub fn start(work: impl FnOnce(&Job) + Send + 'static) -> io::Result<Self> {
        let task = Self(Arc::new(Job::new()?));
        let job = task.0.clone();
        thread::Builder::new().spawn(move || work(&job))?;
        Ok(task)
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        self.0.0.lock().unwrap().take();
    }
}

impl Job {
    fn new() -> io::Result<Self> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // Objeto privado sin nombre ni herencia. OwnedHandle cierra exactamente una vez.
        unsafe {
            let handle = CreateJobObjectW(ptr::null(), ptr::null());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let owned = OwnedHandle::from_raw_handle(handle);
            if SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(Mutex::new(Some(owned))))
        }
    }

    pub fn spawn(&self, cmd: &mut Command) -> io::Result<Child> {
        if self.0.lock().unwrap().is_none() {
            return Err(io::Error::other("Cancelado"));
        }
        let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let attached = {
            let guard = self.0.lock().unwrap();
            guard
                .as_ref()
                .ok_or_else(|| io::Error::other("Cancelado"))
                .and_then(|handle| {
                    // Ambos handles siguen vivos bajo el bloqueo durante la llamada.
                    if unsafe {
                        AssignProcessToJobObject(handle.as_raw_handle(), child.as_raw_handle())
                    } == 0
                    {
                        return Err(io::Error::last_os_error());
                    }
                    Ok(())
                })
        };
        if let Err(e) = attached {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        Ok(child)
    }
}

pub fn executable(path: &Path) -> bool {
    path.is_absolute()
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        && path.is_file()
}

fn candidates<'a>(
    manual: Option<&'a Path>,
    bin: Option<&'a Path>,
    path: impl Iterator<Item = PathBuf> + 'a,
    name: &'a str,
) -> impl Iterator<Item = PathBuf> + 'a {
    manual
        .into_iter()
        .map(Path::to_path_buf)
        .chain(
            bin.into_iter()
                .map(Path::to_path_buf)
                .chain(path)
                .filter(|p| p.is_absolute())
                .map(move |p| p.join(name)),
        )
        .filter(|p| executable(p))
}

fn version(job: &Job, path: &Path, ffmpeg: bool) -> Option<String> {
    let mut cmd = hidden(path);
    if ffmpeg {
        cmd.arg("-version");
    } else {
        cmd.args(["--ignore-config", "--version"]);
    }
    let mut child = job.spawn(&mut cmd).ok()?;
    // Algunas compilaciones de FFmpeg imprimen más que la capacidad de una
    // tubería. Vaciar ambas mientras esperamos evita bloquear la detección.
    let stdout = child.stdout.take()?;
    let mut stderr = child.stderr.take()?;
    let mut bytes = Vec::new();
    thread::scope(|scope| {
        scope.spawn(|| io::copy(&mut stderr, &mut io::sink()));
        scope.spawn(|| stdout.take(65_536).read_to_end(&mut bytes));
        // El handle de proceso vive hasta terminar esta espera acotada.
        if unsafe { WaitForSingleObject(child.as_raw_handle(), 8_000) } != 0 {
            let _ = child.kill();
        }
    });
    if !child.wait().ok()?.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&bytes);
    let line = text.lines().next()?.trim();
    let value = if ffmpeg {
        line.strip_prefix("ffmpeg version ")?
    } else {
        line
    };
    let version = value.split_whitespace().next()?;
    if !ffmpeg && !version.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    Some(version.chars().take(48).collect())
}

pub fn detect(job: &Job, config: &Config) -> Tools {
    let exe = env::current_exe().ok();
    let bin = exe.as_deref().and_then(Path::parent);
    let paths = env::var_os("PATH").unwrap_or_default();
    let find = |manual: Option<&Path>, name: &str| {
        candidates(manual, bin, env::split_paths(&paths), name).find_map(|path| {
            let version = version(job, &path, name == "ffmpeg.exe")?;
            Some(Tool { path, version })
        })
    };
    Tools {
        ytdlp: find(config.ytdlp_path.as_deref(), "yt-dlp.exe"),
        ffmpeg: find(config.ffmpeg_path.as_deref(), "ffmpeg.exe"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefers_manual_then_portable_then_absolute_path() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let manual = root.join("manual.exe");
        let local = root.join("yt-dlp.exe");
        let from_path = root.join("bin").join("yt-dlp.exe");
        std::fs::create_dir(root.join("bin")).unwrap();
        for p in [&manual, &local, &from_path] {
            std::fs::write(p, []).unwrap();
        }
        let found = candidates(
            Some(&manual),
            Some(root),
            [PathBuf::new(), root.join("bin")].into_iter(),
            "yt-dlp.exe",
        )
        .collect::<Vec<_>>();
        assert_eq!(found, [manual, local, from_path]);
        assert!(!executable(Path::new("fake.cmd")));
    }
}
