# Historial de comandos

> [English version](../en/command-history.md)

`crates/command-history` ofrece historial persistente en SQLite diseñado para consultas de autocompletado en menos de 1 ms y navegación clásica ↑/↓ por recencia — sin ninguna E/S de disco en el hilo de UI.

## Almacenamiento, esquema y privacidad

- **Motor**: SQLite embebido (`rusqlite` con `bundled` + `cache`, modo WAL), migración SQL en `crates/command-history/migrations/0001_init.sql`.
- **Ubicación**:
  - Linux: `$XDG_DATA_HOME/souris-terminal/history.sqlite` (por defecto `~/.local/share/souris-terminal/history.sqlite`)
  - Windows: `%LOCALAPPDATA%\SourisTerminal\data\history.sqlite`
- **Columnas**: `command` (PRIMARY KEY), `usage_count`, `first_used_at`, `last_used_at` (ms UTC).
- **Momento de registro**: Se registra estrictamente al recibir `OSC 133;C` — los comandos cancelados (`Ctrl+C`) o vacíos nunca se guardan. No importa archivos de historial del shell en v1.
- **Escritura asíncrona**: Las escrituras se encolan en un canal `flume` atendido por un hilo dedicado `souris-history-writer`.
- **Seguridad**: Solo consultas SQL parametrizadas, permisos Unix `0700` en directorio y `0600` en la base de datos, desactivable (`history_enabled = false`), límite de retención (`history_max_entries`), sin logging de comandos, sin envío a red y sin ejecución automática. *Aviso*: igual que `~/.bash_history`, los comandos escritos con secretos en texto plano pueden quedar registrados salvo que desactives el historial.

## Dos modos independientes de consulta

1. **Autocompletado — Ranking por prefijo literal y frecuencia (`search_prefix`)**:
   - Toma toda la línea hasta el cursor como prefijo literal exacto (búsqueda por rango en `BTreeMap`, **sin fuzzy** para historial en v1).
   - Ordenado por `usage_count DESC`, desempate `last_used_at DESC`.
   - Ejemplo: escribir `p` muestra primero el comando más usado que empieza por `p`; `git c` filtra exactamente los que empiezan por `git c`.
   - El ghost text muestra el sufijo del mejor candidato y el popup muestra el contador de usos (`12×`).
2. **Navegación clásica con ↑/↓ — Orden por recencia (`recent_commands`)**:
   - Independiente del ranking por frecuencia: ordenado estrictamente por `last_used_at DESC` (deduplicado).
   - Activo SOLO cuando el buffer está vacío (o navegando una entrada recuperada sin editar) y el popup de autocompletado está cerrado.
   - **↑** recorre comandos más antiguos; **↓** avanza hacia los más recientes y al pasar el último devuelve el buffer vacío.
   - Escribir texto manualmente o editar una entrada recuperada desactiva la navegación del historial (en multilínea, ↑/↓ mueven el cursor verticalmente entre líneas).
   - Con `history_enabled = false`, ↑/↓ usa automáticamente `SessionHistory` en memoria con la misma semántica.
