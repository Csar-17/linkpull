# LinkPull v0.1.2

Aplicación de escritorio para Windows x64 que descarga vídeo y audio mediante herramientas externas. Interfaz en español, tema oscuro, renderizado OpenGL con Glow y cola en memoria. Sin anuncios, telemetría ni instalaciones automáticas.

## Primer uso

> **Nota sobre Windows SmartScreen:** los ejecutables de *Releases* no incluyen firma digital comercial, por lo que Windows puede mostrar una advertencia al abrirlos por primera vez (*Más información → Ejecutar de todas formas*). El código fuente completo está disponible en este repositorio si prefieres compilarlo tú mismo.

> **Requisitos externos:** `linkpull` no incluye ni descarga automáticamente `yt-dlp.exe` ni `ffmpeg.exe`. Puedes instalarlos con `winget install yt-dlp.yt-dlp` (suele incluir `ffmpeg`) o colocar ambos `.exe` junto a `linkpull.exe` para uso portable.

1. Abre `linkpull.exe`. Necesitas [yt-dlp](https://github.com/yt-dlp/yt-dlp/releases/latest) para analizar y descargar. Instala también [FFmpeg](https://ffmpeg.org/download.html) si quieres combinar pistas, convertir a MP3 o incrustar subtítulos y portadas. Conserva `ffprobe.exe` junto a `ffmpeg.exe` si viene en tu distribución.
2. En **Ajustes** selecciona los ejecutables de confianza o colócalos junto a la aplicación. LinkPull prueba primero las rutas manuales, luego la carpeta de la aplicación y finalmente las entradas absolutas del `PATH`. **Volver a buscar** repite la detección. Reinicia la aplicación si cambiaste el `PATH` de Windows.
3. Pega un enlace HTTP o HTTPS con **Ctrl+V**. Pulsa **Enter** o **Analizar** para consultar el título, canal, duración, plataforma y resoluciones disponibles. Al cambiar el enlace se cancela el análisis anterior. Puedes descargar directamente si ya sabes qué preset usar.
4. Selecciona un preset, elige la carpeta con **Ctrl+O** y pulsa **Descargar**. Repite para añadir elementos a la cola. **Esc** cierra los ajustes.

Si utilizas WinGet, los botones **Copiar winget** copian estos comandos para que puedas revisarlos y ejecutarlos tú mismo en una terminal.

```powershell
winget install yt-dlp.yt-dlp
winget install Gyan.FFmpeg
```

## Calidad, listas y progreso

- **Mejor calidad** prioriza la mejor combinación de pistas. Sin FFmpeg, el vídeo se limita a formatos con audio incluido y se da preferencia a MP4.
- **1080p, 720p y 480p MP4** fijan un máximo. La resolución exacta elegida después del análisis sustituye ese límite. Si el proveedor carece del formato necesario, consulta el registro o vuelve a **Automática**.
- **MP3** usa FFmpeg. **M4A / Original** prefiere una pista M4A y admite otro audio original si no existe. Las opciones de portada y subtítulos dependen del contenido y del contenedor final.
- **Solo este vídeo** es la opción inicial. Si el enlace identifica únicamente una lista, se analiza y descarga el primer elemento. Marca **Toda la lista** para descargarla completa. Los botones del elemento de la cola actúan sobre el último archivo terminado y el registro conserva las últimas 24 líneas.
- Durante la descarga, el progreso corresponde a la pista en curso. El símbolo ≈ identifica una estimación. Durante la combinación se ocultan las cifras de la última pista. Al terminar se muestra el tamaño del archivo final en disco si está disponible. Si descargaste sin analizar, la tarjeta muestra el nombre del archivo y puedes consultar el enlace al pasar el cursor sobre él.
- La cola procesa una descarga por defecto y permite dos desde **Ajustes**. Las solicitudes del mismo enlace y carpeta se procesan en serie. Cancelar o cerrar la aplicación detiene los procesos asociados y puede dejar archivos parciales para un reintento. Quitar una fila conserva los archivos del disco.

## Configuración

El destino inicial es la carpeta de descargas de Windows. LinkPull guarda las preferencias solo cuando las modificas. Con un archivo vacío llamado `portable` junto a `linkpull.exe`, usa `config.toml` en esa carpeta. En otro caso usa `%APPDATA%\linkpull\config.toml`.

Las claves son `download_dir`, `default_preset`, `max_concurrent` (1 o 2) y, si se seleccionaron manualmente, `ytdlp_path` y `ffmpeg_path`. Los enlaces, la cola y los registros no se escriben en el archivo. Usa una carpeta portable de confianza, ya que puede contener programas que se ejecutan al comprobar sus versiones.

## Compilar y probar

En Windows con Rust estable, edición 2024, MSVC x64 y el SDK de Windows, abre **Developer PowerShell for VS 2022** en la raíz del repositorio. La versión comprobada localmente es Rust 1.100.1.

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release --locked --bin linkpull
.\target\release\linkpull.exe
```

Las pruebas del núcleo son locales. La de integración utiliza su propio ejecutable como herramienta simulada para comprobar la comunicación por tuberías, el progreso, la concurrencia y la cancelación de procesos. La prueba de red de ejemplo del esqueleto permanece ignorada.

El paquete `linkpull-core` contiene el motor y `linkpull-gui` genera `linkpull.exe`. Los paquetes `linkpull-cli` y `linkpull-extractors` se conservan como esqueleto para trabajo futuro. La publicación de Windows solo incluye la aplicación gráfica.

## Otras herramientas de la suite

- [`fastview`](https://github.com/Csar-17/fastview) — visor de imágenes ligero (`glow`).
- [`fastshot`](https://github.com/Csar-17/fastshot) — capturas nativas Win32 con *Pin to screen*.
- [`cleanboot`](https://github.com/Csar-17/cleanboot) — gestor reversible de inicio, tareas y servicios.
- [`logpeek`](https://github.com/Csar-17/logpeek) — visor de logs pesados *(en pausa en `v0.1.0`)*.
