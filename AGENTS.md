# AGENTS.md — Terminux

Guía para agentes que trabajan en este repositorio. Es documentación pública: no incluyas
rutas locales, nombres de usuario ni datos personales. El flujo de trabajo con agentes
(worktrees, specs, entregas) lo cubren las normas globales de Orca; aquí solo hay lo
específico de este proyecto.

## Qué es el proyecto

Terminux es una mascota de escritorio en Rust para Windows: un búho ASCII que vive en una
ventana overlay y acompaña al usuario, reaccionando a los ficheros que trabaja. Es
estrictamente offline: no hay red, ni telemetría, ni llamadas externas.

## Dependencias

- Rust estable (toolchain MSVC en Windows). Las crates viven en `Cargo.toml` y `cargo
  build` las descarga solo; no hay instalación aparte.
- El proyecto solo compila en Windows: `ui.rs` habla con Win32 directamente.

## Comandos que lo verifican todo

```text
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

Todo verde antes de entregar; si algo falla, la tarea no está terminada.

## Qué mira el CI

- `ci.yml`: job `checks` en Windows con fmt, clippy, test y build.
- `proteccion.yml`: guardian (ficheros prohibidos, enormes, con CRLF o con rutas
  personales dentro), tests que no se borran ni desactivan y secretos con gitleaks.

## Qué no se sube nunca

- `production/` y lo que ignora `.gitignore`: `target/`, `*.log`, `.env`, `.orca/`.
- Ninguna ruta local ni dato personal: el repo es público.
- `AGENTS.md` sí se sube: es la guía que leen los agentes de este repo.

## Reglas propias

- **Sin red:** el programa nunca hace llamadas de red; tampoco las pruebas ni las
  herramientas de trabajo.
- **Privacidad:** no leer teclas ni el contenido de los ficheros del usuario. El búho
  solo mira nombres y tipo de evento (creación, modificación, borrado).
- **Antes de `cargo test`:** cierra cualquier `terminux.exe` en ejecución; si no, el
  test falla con «os error 5» y se prueba un binario viejo.
- **Dependencias nuevas:** explica al responsable del proyecto para qué sirve cada
  crate antes de meterla en `Cargo.toml`; sin aprobación, no entra.
- **Código legible:** identificadores en inglés, comentarios en español que expliquen
  el porqué. `cargo fmt` y clippy limpios siempre.

## Publicar

Solo a mano desde `main`: **Actions → Publish → Run workflow**, con prueba (`dry_run`)
marcada por defecto. Para publicar de verdad, sube antes la versión en `Cargo.toml`:
crea la release en borrador `v<versión>` con `terminux-<versión>-windows-x64.exe`.
