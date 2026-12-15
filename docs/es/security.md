# Política de seguridad y modelo de amenazas

> [English version](../en/security.md)

SourisTerminal trata la salida de procesos, el portapapeles, nombres de archivo, specs de autocompletado e imágenes embebidas como **entrada no confiable**.

## Modelo de amenazas y defensas

| Superficie | Política y defensa |
| --- | --- |
| **Portapapeles OSC 52** | Escritura permitida por defecto (límite de 1 MiB) para `tmux`/`neovim`; **lectura denegada por defecto** y requiere habilitación explícita (`osc52_allow_read = false`). |
| **Bracketed paste** | Saneado antes de escribir al PTY: elimina controles C0/C1 y cierres prematuros `ESC[201~`/`ESC[200~`, normaliza saltos de línea y trocea pegados grandes. |
| **Metadatos no confiables** | Títulos de ventana (OSC 0/2), CWD (OSC 7), líneas de comando (OSC 133;C), nombres de archivo y descripciones de specs eliminan caracteres de control y bidi, decodifican `%XX` de forma segura y truncan longitudes; nunca se pasan a `eval`. |
| **Enlaces OSC 8** | Solo se abren mediante clic explícito del usuario; allowlist estricta de esquemas (`http`, `https`, y `file` solo con confirmación explícita). Los esquemas arbitrarios se rechazan. |
| **Integración de shell** | Nunca modifica dotfiles del usuario; wrappers temporales con permisos restrictivos (`0700` directorios, `0600` archivos) y limpieza al cerrar. |
| **Historial de comandos** | Consultas SQLite parametrizadas, archivo `0600` / directorio `0700` en Linux, opción para desactivar, límite de retención, sin envío a red, sin logging de comandos y sin ejecución automática. Nota: al igual que el historial del shell, puede contener secretos si se escriben en comandos. |
| **Specs JSON v1** | Datos declarativos puros — nunca ejecutan comandos ni scripts. Validación estricta de esquema, tamaño de archivo, profundidad JSON y número máximo de entradas; los archivos inválidos emiten un aviso localizado sin cerrar la app. |
| **Imágenes embebidas** | Límites estrictos de payload (16 MiB), dimensiones (4096×4096) y total de píxeles verificados antes de decodificar fuera del hilo de UI. No se anuncia soporte de imágenes hasta que el renderizador las dibuje. |
| **Memoria y dependencias** | `#![forbid(unsafe_code)]` en el workspace (cualquier `unsafe` justificado debe aislarse y auditarse), `Cargo.lock` fijado, auditoría de licencias compatibles con Apache-2.0 mediante `deny.toml` (`cargo deny check`) y prohibición explícita de `tokio`. |
