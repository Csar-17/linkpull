# LinkPull

Descargador nativo de videos por enlace para Windows organizado como un workspace Cargo con CLI y GUI.

## Estado actual

**Esqueleto inicial:** el repositorio contiene únicamente la estructura del workspace (`crates/core`, `crates/extractors`, `crates/cli`, `crates/gui`), módulos vacíos y configuración base de Cargo y CI/CD. La implementación de extractores, motor de descargas e interfaz está pendiente.

## Estructura del workspace

- `crates/core` (`linkpull-core`): modelos, cola de descargas, HTTP Range, HLS/DASH y muxer FFmpeg.
- `crates/extractors` (`linkpull-extractors`): rasgos de extracción, registro de sitios y extractores.
- `crates/cli` (`linkpull`): binario de línea de comandos.
- `crates/gui` (`linkpull-gui`): binario de escritorio nativo.

## Compilación con Cargo

```powershell
# Verificación rápida de todo el workspace
cargo check --workspace

# Compilación de desarrollo
cargo build --workspace

# Compilación optimizada (LTO, codegen-units = 1, strip)
cargo build --release --workspace

# Ejecutar pruebas unitarias y de integración (omite tests de red #[ignore])
cargo test --workspace
```

## Assets pendientes

La carpeta `assets/` contiene por ahora un marcador `.gitkeep`. Los recursos gráficos finales (`icon.ico`, `demo.gif`) se añadirán más adelante junto con la configuración de `crates/gui/build.rs`.
