use linkpull_core::{filename::media_file, tools::hidden};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    env,
    ffi::OsStr,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    ptr,
};
use windows_sys::Win32::{
    System::LibraryLoader::GetModuleHandleW,
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::*},
};

pub fn set_icon(cc: &eframe::CreationContext<'_>) {
    let Ok(handle) = cc.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(native) = handle.as_raw() else {
        return;
    };
    let hwnd = native.hwnd.get() as *mut _;
    // El recurso 1 lo crea winresource. Los HICON compartidos viven con el módulo.
    unsafe {
        let module = GetModuleHandleW(ptr::null());
        for (size, kind, class) in [
            (SM_CXICON, ICON_BIG, GCLP_HICON),
            (SM_CXSMICON, ICON_SMALL, GCLP_HICONSM),
        ] {
            let px = GetSystemMetrics(size);
            let icon = LoadImageW(
                module,
                ptr::without_provenance(1),
                IMAGE_ICON,
                px,
                px,
                LR_SHARED,
            );
            if !icon.is_null() {
                SetClassLongPtrW(hwnd, class, icon as isize);
                SendMessageW(hwnd, WM_SETICON, kind as usize, icon as isize);
            }
        }
    }
}

pub fn open_file(dir: &Path, path: &Path, reveal: bool) -> Result<(), String> {
    let path = media_file(dir, path)
        .ok_or("El archivo ya no está disponible en la carpeta de destino.")?;
    if reveal {
        let windows = env::var_os("WINDIR").ok_or("No se encontró el Explorador.")?;
        let explorer = PathBuf::from(windows).join("explorer.exe");
        // Explorer exige /select,"ruta" como un único argumento. La ruta ya fue
        // comprobada y Windows no permite comillas en nombres de archivos.
        let mut select = std::ffi::OsString::from("/select,\"");
        select.push(path);
        select.push("\"");
        hidden(&explorer)
            .raw_arg(select)
            .spawn()
            .map_err(|e| e.to_string())?;
    } else {
        let name: Vec<_> = OsStr::new(&path).encode_wide().chain(Some(0)).collect();
        // El verbo predeterminado se aplica solo a medios del directorio elegido.
        let code = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                ptr::null(),
                name.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if code as isize <= 32 {
            return Err(format!("Windows no pudo abrir el archivo ({code:?})."));
        }
    }
    Ok(())
}
