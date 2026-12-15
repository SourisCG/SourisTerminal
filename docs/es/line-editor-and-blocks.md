# Editor de línea y bloques de comando

> [English version](../en/line-editor-and-blocks.md)

## Máquina de estados del prompt y bloques

- Las celdas estilizadas del prompt capturadas entre `OSC 133;A` y `OSC 133;B` se renderizan en la cabecera propia del bloque; las filas A→C subyacentes de la rejilla se ocultan para evitar eco duplicado.
- Cada ejecución crea un `CommandBlock` que guarda el prompt capturado, el comando saneado, directorio de trabajo, hora de inicio, duración, código de salida y rango de filas de salida.

## Editor puro en Rust y navegación de historial con ↑/↓

`crates/line-editor` implementa edición por graphemes Unicode, cursor/selección, undo/redo local, kill ring, wrapping por celdas, composición IME y navegación clásica con ↑/↓:
- **Cuando el buffer está vacío** (o navegando una entrada recuperada sin modificar) y el popup de autocompletado está cerrado, **↑** carga comandos anteriores por recencia (`last_used_at` DESC, deduplicado) y **↓** avanza hacia los más recientes hasta devolver el buffer vacío.
- **Si el usuario escribe texto manualmente o edita una entrada recuperada**, ↑/↓ dejan de navegar el historial (mueven el cursor verticalmente en multilínea o no hacen nada en línea simple).
- **Si el popup de autocompletado está abierto**, ↑/↓ navegan las sugerencias del popup con prioridad sobre el historial.

*Los comandos completos de edición e integración en UI se expanden en las fases 3 y 5.*
