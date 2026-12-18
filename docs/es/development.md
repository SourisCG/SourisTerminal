# Guía de desarrollo (Linux y Windows)

> [English version](../en/development.md)

## Requisitos previos

### Comunes
- Toolchain de Rust `stable` (versión mínima soportada: **1.98**, edición **2024**; `rust-toolchain.toml` selecciona `stable` con `rustfmt` y `clippy`).
- [`cargo-deny`](https://embarkstudios.github.io/cargo-deny/) (`cargo install cargo-deny`) para auditar licencias, vulnerabilidades y dependencias prohibidas.

### Linux (Wayland / X11 + wgpu)
Instala las librerías de desarrollo del sistema requeridas por GPUI (`=0.3.0`):

**Ubuntu / Debian**:
```bash
sudo apt-get update
sudo apt-get install -y \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxcb-xkb-dev \
  libfontconfig1-dev libfreetype-dev libvulkan-dev libasound2-dev pkg-config
```

**Fedora**:
```bash
sudo dnf install -y \
  libxkbcommon-devel libxkbcommon-x11-devel wayland-devel \
  libxcb-devel fontconfig-devel freetype-devel vulkan-loader-devel alsa-lib-devel pkgconf-pkg-config
```

### Windows (Win32 + DirectWrite + Direct3D 11)
- **Visual Studio 2022 Build Tools** (carga de trabajo de desarrollo de escritorio con C++).
- **Windows 10/11 SDK** (incluye DirectWrite, Direct3D 11 y el compilador de shaders `fxc.exe` necesario para compilaciones release del renderizador Windows de GPUI).
- Comprueba que `fxc.exe` esté accesible en `PATH` o en el directorio estándar de Windows Kits al compilar con `--release`.

## Comandos habituales

```bash
# Comprobar formato
cargo fmt --all -- --check

# Lints estrictos (advertencias como errores)
cargo clippy --workspace --all-targets -- -D warnings

# Ejecutar todos los tests (todos viven en crates/*/tests/)
cargo test --workspace

# Auditar licencias, advisories y crates prohibidos (incluye prohibición de tokio)
cargo deny check

# Compilar binarios release optimizados
cargo build --release --workspace

# Comprobación rápida CLI sin abrir ventana
cargo run --bin souris-terminal -- --version
cargo run --bin souris-terminal -- --check-config
cargo run --bin souris-terminal -- --dump-default-config
```

## Reglas del repositorio

- **Tamaño reducido en `target/`**: `[profile.dev]` y `[profile.bench]` utilizan `debug = "line-tables-only"` para los crates propios y `debug = false` para las dependencias externas, reduciendo el tamaño de `target/` en ~80% y acelerando el enlazado manteniendo trazas archivo:línea en panics y símbolos de perfilado. Ejecuta `cargo clean` si cambias de versión de toolchain.

- **Todo el código en inglés**: identificadores, comentarios, doc comments, tests, scripts, claves JSON, errores internos y mensajes de commit.
- **Cero tests inline en `src/`**: los tests viven exclusivamente en `crates/<crate>/tests/` y prueban vía API pública. Los benchmarks viven en `crates/<crate>/benches/`.
- **Cero textos hardcodeados en la UI**: cada texto visible se añade a `crates/i18n/locales/en.ftl` y `crates/i18n/locales/es.ftl` y se registra en `MessageId`.
- **Documentación bilingüe espejada**: actualiza tanto `docs/en/` como `docs/es/` (y `README.md` / `README.es.md`) en el mismo commit de fase.

## Configuración del perfil de prompt

```toml
[prompt]
name = "Souris"
color = "#89b4fa"
symbol = "❯"
show_cwd = true
show_branch = true
```

Estos valores se editan en vivo desde la pestaña de Ajustes (engranaje o `Ctrl+,`) y se guardan en `config.toml`. Las personalizaciones del prompt del shell se ignoran en los bloques estilo Warp y el dock inferior.


## Configuración de ventana

```toml
[window]
columns = 116
rows = 24

[terminal]
start_directory = "current" # o "home"
show_previous_session = true # tarjeta de sesión anterior en stream vacío

# Sobrescrituras opcionales de shell (claves raíz)
# shell = "/bin/zsh"
# shell = "wsl.exe"
# wsl_distro = "Ubuntu-22.04" # se usa cuando shell lanza wsl.exe
```

Los valores por defecto abren la app con una rejilla de terminal 116×24 y nuevas pestañas/splits en el directorio actual del panel activo (`home` usa la carpeta de inicio del usuario / predeterminada de Windows). Ambos se editan en vivo en Ajustes → Ventana y Ajustes → Terminal y se guardan en `config.toml` en Linux (`~/.config/souris-terminal/config.toml`) y `%APPDATA%\SourisTerminal\config\config.toml` en Windows. Los paneles WSL detectan la distro por metadatos de integración (o la clave opcional `wsl_distro`, editable en Ajustes → Terminal), mapean rutas Linux a UNC para Git/autocompletado, escanean el `PATH` Linux de la distro y heredan el cwd Linux en nuevas pestañas/splits. Clic derecho en `+` abre acciones explícitas de nueva pestaña en carpeta actual/inicio, y el botón de overflow abre una lista desplazable de pestañas ocultas que promueve la elegida a la primera posición. El título de la ventana del SO sigue al `[prompt] name` configurado (`Souris` por defecto) y se actualiza en vivo desde Ajustes → Prompt.

## Sesiones locales y workflows

- **Diario de sesión**: los metadatos de bloques terminados (comando, cwd, rama, duración, código de salida, inicio — sin salida) se guardan en `~/.local/share/souris-terminal/sessions.json` en Linux y `%LOCALAPPDATA%\SourisTerminal\data\sessions.json` en Windows con permisos Unix `0700`/`0600`, reteniendo las últimas cinco sesiones (hasta 200 registros cada una). Solo se registra con `history_enabled = true`; Ajustes → Historial → Limpiar historial también borra el diario. La tarjeta de sesión anterior aparece en un stream vacío y se puede descartar o desactivar con `[terminal] show_previous_session`.
- **Workflows**: coloca `workflows.json` en `~/.config/souris-terminal/workflows.json` (Linux) o `%APPDATA%\SourisTerminal\config\workflows.json` (Windows):

```json
{
  "workflows": [
    { "name": "Deploy", "description": "Reiniciar despliegue", "command": "kubectl rollout restart deploy/{{service}}" }
  ]
}
```

Los workflows son plantillas declarativas validadas/saneadas (máx. 100, marcadores `{{param}}`); al elegirlos en la paleta (`Ctrl+Shift+P`) se inserta el comando o se abre un formulario de parámetros enfocado, y **Recargar workflows** recarga el archivo sin reiniciar. Nada se ejecuta automáticamente.
