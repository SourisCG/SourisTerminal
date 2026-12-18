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
- `OSC 7337;wsl_distro=<nombre>`, `OSC 7337;wsl_home=<ruta-linux>` y `OSC 7337;wsl_path=<lista-con-dos-puntos>` — Metadatos WSL saneados emitidos por las shells Unix dentro de WSL para que el host Windows mapee rutas Linux a `\\wsl.localhost\\<distro>\\...` y escanee el `PATH` Linux de la distro sin filtrar ejecutables de Windows.

## Shells soportados (v1)

| Shell | Mecanismo de arranque | Envío multilínea | Limitaciones / Notas |
| --- | --- | --- | --- |
| **bash** (Linux y WSL) | `--rcfile <temp>/integration.sh -i` (carga `/etc/bash.bashrc` y `~/.bashrc`) | Bracketed paste (`ESC[200~...ESC[201~\r`) | Usa `PROMPT_COMMAND` + trap `DEBUG`; protegido contra doble carga. |
| **zsh** (Linux y WSL) | `ZDOTDIR` temporal que restaura el `ZDOTDIR`/`$HOME` original y carga `.zshenv`/`.zshrc` | Bracketed paste (`ESC[200~...ESC[201~\r`) | Usa `add-zsh-hook precmd` y `preexec` + `PROMPT`/`PROMPT2`. |
| **PowerShell 7 (`pwsh`)** | `-NoLogo -NoProfile -NoExit -ExecutionPolicy Bypass -Command ". '<temp>/integration.ps1'"` (dot-sourced en ámbito global; el script carga `$PROFILE` exactamente una vez salvo `SOURIS_SKIP_USER_RC=1`) | Bracketed paste | Envuelve `prompt`, importa PSReadLine si está disponible y envuelve `PSConsoleHostReadLine` sin sobrescribir atajos del usuario; los perfiles nunca se cargan dos veces; si faltan marcas cae a modo raw. |
| **Windows PowerShell 5.1** | Mismo script wrapper (autodetecta `PSEdition`) con arranque `-NoProfile` dot-sourced | `PowerShell5Fallback` (normalización `\r\n` cuando no hay bracketed paste) | Ruta de fallback dedicada evitando peculiaridades de PSReadLine 5.1; hosts sin `PSConsoleHostReadLine` permanecen en la rejilla raw hasta disponer de hook `133;C`. |
| **WSL** | `wsl.exe [-d <distro>] -- sh -c ...` copia los scripts dentro de la distro con `install.sh` (`umask 077`, `0700`/`0600`), opcionalmente hace `cd` al cwd Linux solicitado (`~` o ruta absoluta) y lanza bash/zsh con su wrapper | Bracketed paste | Emite distro, `$HOME` y `$PATH` Linux por OSC 7337; el host mapea el cwd Linux a UNC para Git y rutas, escanea el `PATH` Linux por UNC y hereda el cwd Linux en nuevas pestañas/splits. |
| **cmd.exe (best-effort)** | Variable `PROMPT` de sesión configurada con `$E]133;A$E\$P$G$E]133;B$E\` | `CmdFallback` (unión con ` & `) | Sin hook nativo pre-exec, bloques ni exit code fiable. El editor propio registra directamente los comandos enviados en el historial ↑/↓ y rastrea comandos simples únicos `cd`/`chdir` (opcional `/d`, ruta con o sin comillas) para cwd/Git; comandos compuestos (`&`, `&&`, `|`), expansión `%VAR%`/`!VAR!`, rutas relativas a unidad `D:foo`, `pushd`/`popd` y otros builtins no se rastrean a propósito. |

*`fish` queda fuera de v1 y funciona en modo terminal raw 100% nativo.*


## Perfiles modificados y fallbacks

- Los dotfiles del usuario se cargan sin cambios; SourisTerminal nunca sombrea builtins como `source`/`.`.
- Los frameworks de prompt personalizados, cambios dinámicos de `PS1`/`PROMPT`, `PROMPT_COMMAND` como array o string, alias y sobrescrituras de `ZDOTDIR` en `.zshenv` están cubiertos por tests de integración.
- Si faltan marcas o una shell no ofrece hooks fiables de pre-ejecución, el panel permanece automáticamente en modo PTY raw al 100 % para que la escritura y las TUI nunca se bloqueen.
- Las sesiones WSL instalan los scripts dentro de la distro con permisos `0700`/`0600` y lanzan bash o zsh con el wrapper adecuado; `cmd.exe` sigue documentado como best-effort con historial directo al enviar y seguimiento simple de `cd`/`chdir`.
- Los perfiles de PowerShell se cargan exactamente una vez por el wrapper dot-sourced porque el lanzador pasa `-NoProfile`; `SOURIS_SKIP_USER_RC=1` mantiene la integración hermética para tests.
- Configuración WSL (`config.toml`, también editable en vivo en Ajustes → Terminal → Distribución WSL, que aplica a nuevas pestañas/reinicios y persiste el campo):

```toml
shell = "wsl.exe"
wsl_distro = "Ubuntu-22.04" # opcional; por defecto usa la distro WSL predeterminada
```

`wsl_distro` se sanea (sin separadores de ruta, dos puntos ni controles); sin `wsl.exe` no se usa.
- Si `ble.sh` ya está instalado y adjunto por el perfil del usuario, SourisTerminal se engancha a `_ble_edit_PROMPT_COMMAND` después de los hooks de prompt (p. ej. oh-my-posh) y fuerza un redibujado del prompt en lugar de desactivar u omitir `ble.sh`; los dotfiles nunca se editan.
