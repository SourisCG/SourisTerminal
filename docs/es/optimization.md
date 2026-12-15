# Optimización y presupuestos de rendimiento

> [English version](../en/optimization.md)

## Presupuestos objetivo

- **Latencia percibida de eco de tecla bajo carga**: < 16 ms (un frame a 60 Hz).
- **Fluidez de render**: 60 / 120 fps estables con salida masiva (`cat`, `yes`, redibujados TUI a pantalla completa).
- **CPU en reposo**: ~0% (sin bucles de repintado en idle; notificaciones dirigidas solo por eventos coalescionados de PTY/entrada).
- **Búsqueda de prefijo en historial (decenas de miles de entradas)**: < 1 ms mediante índice en memoria.
- **Popup de autocompletado con fuentes cacheadas**: siguiente frame (< 16 ms) sin E/S de disco en el hilo de UI.

## Técnicas aplicadas

1. **PTY y parseo fuera de UI**: Hilo lector dedicado + cola de escritura no bloqueante (`flume`); lectura por lotes; pegados grandes troceados (`4 KiB`).
2. **Frames coalescionados y salida sincronizada**: Como máximo una notificación de repintado GPUI por frame; soporte de DEC 2026 (`synchronized_output`) hasta cierre o timeout.
3. **Renderizado por filas sucias y caché de shaping**: Dibujar solo celdas visibles; dirty tracking por fila de `rio-vt`; caché LRU de runs de texto por `(texto, estilo, fuente, escala)`.
4. **Autocompletado cancelable en segundo plano**: Cancelación por generación en cada tecla, debounce para el sistema de archivos y caché de ejecutables en `PATH`.
5. **Perfil release**: `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`.

## Benchmarks

Los benchmarks utilizan `criterion` en `crates/*/benches/`. Se añadirán en las fases 2 y 5 y los resultados medidos se documentarán aquí en la fase 6.

```bash
cargo bench --workspace
```
