# Integración de shells

> [English version](../en/shell-integration.md)

SourisTerminal se integra con shells interactivos **sin modificar ningún dotfile del usuario** (`~/.bashrc`, `~/.zshrc`, `$PROFILE`, etc.). Todos los wrappers se materializan por sesión en un directorio temporal privado con permisos Unix estrictos (`0700` directorios, `0600` archivos) y se eliminan automáticamente al cerrarse la sesión.

## Marcadores de protocolo

`OscTap` (`crates/terminal-core/src/protocol/osc_tap.rs`) escanea el flujo crudo del PTY sin interferir con `rio-vt`:

- `OSC 133;A` — Inicio de prompt (registra la fila inicial de la rejilla).
- `OSC 133;B` — Fin de prompt / inicio de entrada (captura las celdas estilizadas A→B y pasa a `PromptReady`).
- `OSC 133;C[;cmdline=<texto>]` — Pre-ejecución (sanea la línea de comando, abre un `CommandBlock`, oculta la región A→C y pasa el teclado de inmediato a modo raw PTY).
- `OSC 133;D[;exit_code]` — Fin de comando (registra código de salida y duración en el bloque activo).
- `OSC 7;file://<host>/<ruta>` — Actualización del directorio de trabajo (decodificación `%XX` segura y saneada).
- `OSC 7337;shell=<tipo>` y `OSC 7337;ps2=0|1` — Espacio privado de SourisTerminal para el tipo de shell y estado de continuación PS2.

## Shells soportados (v1)

| Shell | Mecanismo de arranque | Envío multilínea | Limitaciones / Notas |
| --- | --- | --- | --- |
| **bash** (Linux y WSL) | `--rcfile <temp>/integration.sh -i` (carga `/etc/bash.bashrc` y `~/.bashrc`) | Bracketed paste (`ESC[200~...ESC[201~\r`) | Usa `PROMPT_COMMAND` + trap `DEBUG`; protegido contra doble carga. |
| **zsh** (Linux y WSL) | `ZDOTDIR` temporal que restaura el `ZDOTDIR`/`$HOME` original y carga `.zshenv`/`.zshrc` | Bracketed paste (`ESC[200~...ESC[201~\r`) | Usa `add-zsh-hook precmd` y `preexec` + `PROMPT`/`PROMPT2`. |
| **PowerShell 7 (`pwsh`)** | `-NoLogo -NoExit -ExecutionPolicy Bypass -File <temp>/integration.ps1` (carga `$PROFILE`) | Bracketed paste | Envuelve `prompt` y el manejador `Enter` de `PSReadLine`. |
| **Windows PowerShell 5.1** | Mismo script wrapper (autodetecta `PSEdition`) | `PowerShell5Fallback` (normalización `\r\n` cuando no hay bracketed paste) | Ruta de fallback dedicada evitando peculiaridades de PSReadLine 5.1. |
| **WSL** | Instala scripts dentro de la distro mediante `install.sh` (`umask 077`, `0700`/`0600`) y lanza vía `wsl.exe` | Bracketed paste | Las rutas UNC (`\\wsl.localhost\<distro>\...`) se mapean para autocompletado. |
| **cmd.exe (best-effort)** | Variable `PROMPT` de sesión configurada con `$E]133;A$E\$P$G$E]133;B$E\` | `CmdFallback` (unión con ` & `) | Sin hook nativo pre-exec ni exit code fiable sin herramientas externas opcionales como Clink. |

*`fish` queda fuera de v1 y funciona en modo terminal raw 100% nativo.*
