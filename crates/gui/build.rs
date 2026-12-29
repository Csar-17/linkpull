use std::{env, fs, path::PathBuf};

fn main() {
    const ICON: &str = "../../assets/icon.ico";
    println!("cargo:rerun-if-changed={ICON}");
    winresource::WindowsResource::new()
        .set_icon(ICON)
        .set("ProductName", "LinkPull")
        .set("FileDescription", "LinkPull")
        .compile()
        .expect("No se pudo incrustar icon.ico");

    // La misma imagen DIB de 64 px alimenta la cabecera y el icono inicial de winit.
    let ico = fs::read(ICON).unwrap();
    let entry = ico[6..]
        .as_chunks::<16>()
        .0
        .iter()
        .take(6)
        .find(|e| e[0] == 64 && e[1] == 64)
        .unwrap();
    let pos = u32::from_le_bytes(entry[12..].try_into().unwrap()) as usize;
    assert_eq!(&ico[pos..pos + 4], &40u32.to_le_bytes());
    let mut rgba = Vec::new();
    for row in ico[pos + 40..][..64 * 64 * 4]
        .as_chunks::<256>()
        .0
        .iter()
        .rev()
    {
        for p in row.as_chunks::<4>().0 {
            rgba.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icon.rgba"),
        rgba,
    )
    .unwrap();
}
