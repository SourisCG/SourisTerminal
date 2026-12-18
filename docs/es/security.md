# Política de seguridad y modelo de amenazas

> [English version](../en/security.md)

SourisTerminal trata la salida de procesos, el portapapeles, nombres de archivo, specs de autocompletado e imágenes embebidas como **entrada no confiable**.

## Modelo de amenazas y defensas

| Superficie | Política y defensa | Tests de verificación |
| --- | --- | --- |
| **Portapapeles OSC 52** | Escritura permitida por defecto (límite 1 MiB) para `tmux`/`neovim`; **lectura denegada por defecto** (`osc52_allow_read = false`), mostrando un aviso localizado (`security-osc52-denied`) si un proceso intenta leer. | `terminal-core/tests/security_osc52.rs` |
| **Bracketed paste** | Saneado antes de escribir al PTY: elimina controles C0/C1 y cierres prematuros `ESC[201~`/`ESC[200~`, normaliza saltos de línea y trocea escrituras grandes (`4 KiB`). | `terminal-core/tests/security_paste.rs` |
| **Metadatos no confiables** | Títulos de ventana (OSC 0/2), CWD (OSC 7), líneas de comando (OSC 133;C), nombres de archivo y descripciones de specs eliminan controles y caracteres bidi, decodifican `%XX` de forma segura y truncan longitudes; nunca pasan a `eval`. | `terminal-core/tests/security_sanitize.rs` |
| **Nombres de rama Git** | Los nombres de ramas/refs leídos de `.git` se sanean y acotan en longitud; los nombres tipo opción (`-…`) o malformados se rechazan para cambiar de rama; los comandos de cambio entrecomillan los argumentos para POSIX, PowerShell o cmd (`cmd` rechaza caracteres inseguros) y se ejecutan como bloques normales por el PTY, nunca mediante evaluación de cadena de shell. | `terminal-core/tests/git.rs`, `ui/tests/git_branch.rs` |
| **Enlaces OSC 8** | Solo se abren con clic explícito; allowlist estricta de esquemas (`http`, `https`, y `file` solo con confirmación explícita). Se rechazan `javascript:`, `cmd:`, `ssh:`, `data:`, etc. | `terminal-core/tests/security_sanitize.rs` |
| **Integración de shell** | Nunca modifica dotfiles del usuario; wrappers temporales creados con permisos Unix `0700`/`0600` y eliminados al cerrar; instalador WSL usa `umask 077`. | `shell-integration/tests/security_permissions.rs` |
| **Historial de comandos** | Se usa solo para ↑/↓ por recencia (nunca autocompletado). Solo consultas SQLite parametrizadas, directorio `0700` / archivo `0600` en Unix, activar/desactivar en vivo, retención por defecto 10,000 (`history_max_entries`), Limpiar historial borra memoria + filas SQLite, sin logging de comandos, sin envío a red y sin ejecución automática. *Nota*: los secretos escritos directamente en comandos pueden quedar registrados igual que en el historial del shell salvo que se desactive. | `command-history/tests/security_sql.rs`, `persistence.rs`, `management.rs` |
| **Archivo de configuración** | Guardado con permisos Unix `0700` en directorio / `0600` en archivo; valores numéricos acotados al cargar. | `app/tests/config.rs` |
| **Specs JSON v1** | Datos estrictamente declarativos (`#[serde(deny_unknown_fields)]`), nunca ejecutan scripts; límites de tamaño (`512 KiB`), profundidad JSON (`16`), subcomandos (`6`), entradas (`10,000`), validación de shells/plataformas/alias y saneado de controles/bidi; archivos inválidos muestran aviso localizado (`error-spec-invalid`) sin cerrar la app. | `completion/tests/security_specs.rs`, `spec_registry.rs`, `shell_filtering.rs` |
| **Imágenes embebidas** | Límites de payload (`16 MiB`), dimensiones (`4096×4096`) y píxeles totales (`16,777,216`) verificados antes de decodificar; el soporte sixel/kitty **no se anuncia en DA1** hasta activar el dibujado de sprites. | `terminal-core/tests/security_limits.rs` |
| **Prompts de contraseña** | Se detectan solo fuera de pantalla alterna; la entrada permanece en el dock inferior enmascarada con `*`, nunca se muestra en el grid, se guarda en historial/bloques/logs ni se puede copiar al portapapeles. | `terminal-core/tests/password_prompt.rs` |
| **Memoria y cadena de suministro** | `#![forbid(unsafe_code)]` en **los 9 crates del workspace** (cero bloques `unsafe` en el código propio); `Cargo.lock` fijado; `cargo deny check` audita licencias de dependencias compatibles con GPL-3.0, advisories y prohíbe `tokio` en Linux y Windows. | `deny.toml` + CI `cargo deny check` |
