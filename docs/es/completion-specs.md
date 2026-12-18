# Motor de autocompletado y specs JSON v1

> [English version](../en/completion-specs.md)

## Fuentes y ranking combinado

`crates/completion` combina cuatro fuentes estructuradas en un hilo de trabajo cancelable (generación `AtomicU64` por tecla + debounce de `20 ms` para el sistema de archivos), más una ruta rápida sin E/S en memoria para specs:

1. **Specs JSON v1**: Subcomandos anidados, opciones (`-f`, `--flag`) y argumentos tipados (`none`, `string`, `file`, `directory`, `executable`, `choice`) puntuados con `nucleo-matcher`.
   - **Ramas Git** (fuente dinámica): en posiciones de argumento de rama para `git checkout`, `switch`, `merge`, `rebase`, `cherry-pick`, `reset`, `branch -d/-D/-m/-M/-c/-C/--delete/--move/--copy/--set-upstream-to` y comandos de refs, devuelve ramas locales y remotas cacheadas leídas de `.git` (`HEAD`, refs sueltas, `packed-refs`, worktrees). Las ramas actual/locales se ordenan antes que las remotas; el fuzzy usa `nucleo-matcher`; se suprimen rutas genéricas en posición de rama (las rutas siguen completándose tras `checkout --`). Las formas de rama nueva (`checkout -b`, `switch -c`) no sugieren ramas existentes. Para `git switch`, una rama remota única sin local inserta el nombre local de tracking; el resto de comandos inserta la ref completa `origin/rama`.
3. **Rutas del sistema de archivos**: Listado acotado no recursivo (máximo 512 entradas, caché con TTL corto, seguro frente a bucles de symlinks, filtro de archivos ocultos `.`, expansión de `~/` y mapeo UNC WSL `\\wsl.localhost\<distro>\...`). En paneles WSL el autocompletado relativo/absoluto/`~/` permanece en espacio de rutas Linux (separadores `/` y `$HOME` Linux) mientras las lecturas del host pasan por `\\wsl.localhost\<distro>\...`. Solo se sugieren rutas cuando un spec declara un argumento `file`/`directory` o el token actual es una ruta explícita (`/`, `\`, `.`, `./`, `~/`, `C:\`); los comandos desconocidos nunca caen al listado del directorio actual.
4. **Ejecutables en `PATH`**: Escaneo cacheado de `PATH` respetando bits `+x` en Unix y `PATHEXT` en Windows (`.EXE`, `.CMD`, `.BAT`, `.PS1`, `.COM`), puntuado con `nucleo-matcher`. Los paneles WSL escanean el `PATH` Linux de la distro por UNC y nunca ofrecen ejecutables del host Windows; los nombres del `PATH` de Windows se deduplican sin distinguir mayúsculas.

El análisis de línea y el quoting dependen de la shell: escapes POSIX para bash/zsh/WSL, backtick y comillas simples duplicadas en PowerShell, caret y separador `&` en `cmd` (preservando redirecciones `2>&1`/`&>`), y las barras invertidas permanecen literales en rutas Windows. Las rutas, ejecutables y ramas aceptadas con espacios o metacaracteres se entrecomillan para la shell destino; el autocompletado de directorios conserva el separador tecleado y usa `\` por defecto en PowerShell/cmd nativo y `/` en POSIX/WSL.

El orden de prioridad es `GitBranch → Spec → Path → Executable`. Los candidatos se deduplican entre fuentes conservando el origen de mayor prioridad. El historial de comandos **no** es fuente de autocompletado: se usa solo para la navegación clásica con ↑/↓ por recencia.

## Interacción por teclado

- **Al escribir**: Actualiza el ghost text de inmediato desde fuentes en memoria y refresca el popup en segundo plano.
- **`Ctrl+Space`**: Abre explícitamente el popup de autocompletado (muestra estado vacío traducido si no hay coincidencias).
- **`↑` / `↓`**: Navega los elementos del popup (siempre tiene prioridad sobre el historial ↑/↓ mientras el popup está abierto).
- **`Tab` / `Enter` (con popup abierto) / `→` (al final con ghost text)**: Acepta la sugerencia seleccionada.
- **`Esc`**: Cierra el popup sin modificar el texto.
- **Visualización**: Las filas del popup muestran solo el texto del candidato a insertar. El tipo y la descripción aparecen únicamente en un tooltip al hacer hover (estilo VS Code), nunca inline en la fila ni en un pie persistente.
- **Scroll del popup**: Cuando los candidatos superan las filas visibles, el popup muestra una scrollbar vertical, admite rueda del ratón sobre la lista y reserva la altura del pie para que las pistas de teclas sigan visibles.
- **Detalle hover responsive**: La caja de hover se adapta al ancho/alto de la ventana, ajusta el texto de la descripción y usa un área desplazable interna con su propia scrollbar si la descripción es demasiado alta.

## Cómo añadir especificaciones JSON v1 personalizadas

Coloca archivos `.json` en:
- **Linux**: `~/.config/souris-terminal/completions/*.json`
- **Windows**: `%APPDATA%\SourisTerminal\config\completions\*.json`

Las specs del usuario se fusionan sobre las empaquetadas (que cubren más de 240 comandos de shells Linux/Windows y ecosistemas de desarrollo) permitiendo extender comandos existentes sin duplicarlos.

Campos raíz opcionales: `kind` (`command`, `builtin`, `cmdlet`, `alias`), `shells` (`bash`, `zsh`, `pwsh`, `powershell`, `cmd`, `wsl-bash`, `wsl-zsh`, `wsl`), `platforms` (`linux`, `windows`, `wsl`) y `aliases`. Las specs con `shells`/`platforms` se filtran según la shell detectada del panel antes de sugerir candidatos.

### Ejemplo de esquema

```json
{
  "version": 1,
  "command": "git",
  "description": "Control de versiones distribuido",
  "flags": [
    { "names": ["-C"], "arg": "directory", "description": "Ejecutar en otra ruta" }
  ],
  "subcommands": {
    "commit": {
      "description": "Registrar cambios",
      "flags": [
        { "names": ["-m", "--message"], "arg": "string", "description": "Mensaje de commit" },
        { "names": ["--amend"], "arg": "none", "description": "Enmendar el último commit" }
      ],
      "args": [{ "type": "file" }]
    }
  }
}
```

### Garantías de seguridad y validación

- **Datos puros únicamente**: Las specs nunca ejecutan comandos ni scripts; los campos desconocidos se rechazan estrictamente (`#[serde(deny_unknown_fields)]`).
- **Límites estrictos**: Tamaño máximo `512 KiB`, profundidad JSON máxima `16`, profundidad de subcomandos `6`, máximo `10,000` entradas por archivo y saneado de caracteres de control y bidi en descripciones.
- **Aislamiento de fallos**: Los archivos de usuario inválidos muestran un aviso localizado (`error-spec-invalid`) y se omiten sin cerrar la terminal.


## Filtrado por shell y corpus de comandos empaquetado

- Cada consulta de autocompletado lleva el contexto de shell del panel activo (`bash`, `zsh`, `pwsh`, `powershell`, `cmd`, WSL bash/zsh y la plataforma anfitriona). Las specs declaran `shells`, `platforms`, `kind` (`command`, `builtin`, `cmdlet`, `alias`) y `aliases` opcionales.
- Los cmdlets de PowerShell solo aparecen en PowerShell, los builtins de cmd solo en cmd y los builtins POSIX solo en bash/zsh/WSL; WSL acepta specs de plataforma `linux` y `wsl` (así `dnf`/`systemctl`/`apt` siguen disponibles) y rechaza las exclusivas de `windows`. Las specs de CLIs externas siguen visibles entre shells cuando aplican. Si no se detecta la shell, solo se muestran sugerencias agnósticas de rutas/ejecutables.
- El corpus empaquetado cubre más de 240 comandos con subcomandos/flags/choices completos: git, gh, dnf, apt, pacman/rpm/dpkg/snap, flatpak, systemctl/journalctl, herramientas Linux de sistema, cargo, npm/pnpm/yarn/bun/deno/node, maven, gradle, tauri, godot, VS Code (`code`/`code-insiders`), opencode, Java, Python (`python`, pip/pipx/poetry/uv/pyenv/pytest/ruff/mypy/black/tox/flask/django-admin, pipenv/conda/mamba/uvicorn/gunicorn/celery/jupyter), PHP (php/composer/artisan/laravel/phpunit/phpstan/psalm/pint/symfony), herramientas JS (`npx`, `tsc`, `eslint`, `prettier`, `webpack`, `nvm`), cmdlets de PowerShell (archivos, procesos, servicios, jobs, red, discos, usuarios, archivos comprimidos, CIM, tareas programadas) y utilidades de cmd/Windows incluyendo `winget`, `choco`, `scoop` y `wsl`.
- El escaneo de ejecutables del PATH añade directorios comunes de usuario (`~/.local/bin`, `~/.cargo/bin`, pnpm/go/deno/bun, `%APPDATA%\npm`); los paneles WSL escanean los directorios `wsl_path` informados por el wrapper de la distro.
- El análisis de línea desenvuelve asignaciones iniciales y wrappers (`sudo`, `doas`, `env`, `command`, `exec`, `nohup`, `time`, `nice`, `ionice`, `timeout`, `stdbuf`, `xargs`, `setsid`) para que `sudo dnf install pkg --opt` complete el comando efectivo `dnf` con sus subcomandos/flags anidados. Los flags funcionan antes/después de argumentos posicionales, `--flag=valor` completa choices in-place y `--` desactiva sugerencias de flags manteniendo la finalización posicional/archivos.
