# Contribuir a LinkPull

¡Gracias por tu interés en contribuir! Este repositorio es un workspace Cargo modular.

## Compilación y verificación local

```powershell
cargo check --workspace
cargo build --workspace
cargo test --workspace
```

Para ejecutar también las pruebas de red marcadas con `#[ignore]` en `linkpull-extractors`:

```powershell
cargo test -p linkpull-extractors -- --ignored
```

## Formato y calidad de código

Antes de enviar cambios, verifica el formato y ejecuta Clippy sin advertencias en todo el workspace:

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
```

Si `cargo fmt --check` reporta diferencias, formatéalo con:

```powershell
cargo fmt
```

## Reglas para Pull Requests

1. Crea una rama descriptiva desde `main` (`feat/...`, `fix/...`, `extractor/...`).
2. Mantén los cambios acotados a un único crate o funcionalidad coherente por PR.
3. Asegúrate de que `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` y `cargo test --workspace` pasen en local.
4. No subas archivos multimedia descargados ni capturas pesadas de prueba.
