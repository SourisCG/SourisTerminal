# Integración de shells

> [English version](../en/shell-integration.md)

## Protocolo

SourisTerminal rastrea el ciclo de vida del shell mediante:
- **OSC 133 (`A`, `B`, `C`, `D`)**: Inicio de prompt, fin de prompt/inicio de entrada, inicio de ejecución (con cmdline opcional) y fin de comando (con código de salida).
- **OSC 7**: Notificaciones saneadas del directorio de trabajo actual.
- **OSC 7337**: Espacio privado de SourisTerminal para metadatos auxiliares (`ps2=0|1`, `shell=<tipo>`).

## Shells objetivo en v1 (sin tocar dotfiles)

SourisTerminal nunca modifica los archivos de configuración del usuario:
- **bash** (Linux y WSL): lanzado con un wrapper `--rcfile` temporal que carga `~/.bashrc` del usuario y añade hooks de prompt/preexec.
- **zsh** (Linux y WSL): lanzado con un `ZDOTDIR` temporal que delega en el `ZDOTDIR`/`$HOME` original del usuario.
- **PowerShell 7 (`pwsh`) y Windows PowerShell 5.1**: carga `$PROFILE` y registra hooks de `prompt` y `PSReadLine`, con fallbacks de envío multilínea para PS 5.1.
- **WSL**: instala scripts con permisos restrictivos (`0700`/`0600`) dentro de la distro y lanza vía `wsl.exe`.
- **cmd.exe (best-effort)**: configura `PROMPT` de la sesión con `$E]133;A$E\...$E]133;B$E\`; sin código de salida fiable salvo integración externa como Clink.

*Los scripts completos, notas de alineación de filas y tests con shells reales se completan en la fase 3.*
