# Historial de comandos

> [English version](../en/command-history.md)

`crates/command-history` ofrece historial persistente en SQLite usado **solo** para la navegación clásica ↑/↓ por recencia — sin ninguna E/S de disco en el hilo de UI. El autocompletado (popup/ghost text) no usa el historial a propósito, así un typo puntual nunca queda por encima de sugerencias estructuradas.

## Almacenamiento, esquema y privacidad

- **Motor**: SQLite embebido (`rusqlite` con `bundled` + `cache`, modo WAL), migración SQL en `crates/command-history/migrations/0001_init.sql`.
- **Ubicación**:
  - Linux: `$XDG_DATA_HOME/souris-terminal/history.sqlite` (por defecto `~/.local/share/souris-terminal/history.sqlite`)
  - Windows: `%LOCALAPPDATA%\SourisTerminal\data\history.sqlite`
- **Columnas**: `command` (PRIMARY KEY), `usage_count`, `first_used_at`, `last_used_at` (ms UTC).
- **Momento de registro**: Las shells con integración completa registran estrictamente al recibir `OSC 133;C` — los comandos cancelados (`Ctrl+C`) o vacíos nunca se guardan. `cmd.exe` no tiene hook pre-exec nativo, así que el editor de prompt propio registra directamente los comandos enviados al confirmar la ejecución (omitiendo igualmente líneas vacías y prompts cancelados). No importa archivos de historial del shell en v1.
- **Defaults y Ajustes**: La retención por defecto es de **10,000** comandos únicos. Ajustes → **Historial** ofrece activar/desactivar en vivo, máximo de entradas (100–1,000,000, recortando al instante) y **Limpiar historial** (borra memoria + filas SQLite); los valores se guardan en `config.toml` (`history_enabled`, `history_max_entries`). Activar un almacén que arrancó desactivado abre perezosamente la base SQLite y carga las entradas previas.
- **Escritura asíncrona**: Las escrituras se encolan en un canal `flume` atendido por un hilo dedicado `souris-history-writer`.
- **Seguridad**: Solo consultas SQL parametrizadas, permisos Unix `0700` en directorio y `0600` en la base de datos, desactivable (`history_enabled = false`), límite de retención (`history_max_entries`), sin logging de comandos, sin envío a red y sin ejecución automática. *Aviso*: igual que `~/.bash_history`, los comandos escritos con secretos en texto plano pueden quedar registrados salvo que desactives el historial.

## Navegación con ↑/↓ — Orden por recencia (`recent_commands`)

1. Ordenado estrictamente por `last_used_at DESC` (deduplicado); los contadores de frecuencia permanecen en el esquema por compatibilidad pero no guían la navegación ni el autocompletado.
   - Activo SOLO cuando el buffer está vacío (o navegando una entrada recuperada sin editar) y el popup de autocompletado está cerrado.
   - **↑** recorre comandos más antiguos; **↓** avanza hacia los más recientes y al pasar el último devuelve el buffer vacío.
   - Escribir texto manualmente o editar una entrada recuperada desactiva la navegación del historial (en multilínea, ↑/↓ mueven el cursor verticalmente entre líneas).
   - Con el historial desactivado, ↑/↓ usa automáticamente `SessionHistory` en memoria con la misma semántica.
