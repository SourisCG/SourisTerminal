# Optimización y presupuestos de rendimiento

> [English version](../en/optimization.md)

## Presupuestos objetivo frente a resultados medidos

Medidos en Linux (`x86_64-unknown-linux-gnu`, Rust `1.100.1`, perfil `--bench` optimizado con `criterion 0.8`):

| Benchmark | Carga | Presupuesto objetivo | Media medida | Estado |
| --- | --- | --- | --- | --- |
| `terminal_parse/rio_vt_colored_flood_1000_lines` | 1,000 líneas ANSI truecolor + negrita + snapshot | 60/120 fps fluidos (< 16 ms) | **762.7 µs** (~**108.8 MiB/s**) | Cumple |
| `terminal_parse/osc_tap_scan_1000_lines` | Escaneo streaming OSC 133/7/7337 en 1,000 líneas | Sobrecoste mínimo | **167.8 µs** (~**494.4 MiB/s**) | Cumple |
| `rio_vt_resize_reflow_120x40_to_80x24` | Reflow encoger + expandir en 500 líneas | < 2 ms | **174.8 µs** | Cumple |
| `history_prefix_lookup_50k_entries` | Búsqueda literal de prefijo (`"git c"`) sobre **50,000** entradas | **< 1 ms** | **477.4 µs** (0.48 ms) | Cumple |
| `history_recency_top_100_from_50k` | Top-100 recientes para ↑/↓ sobre **50,000** entradas (`select_nth_unstable_by`) | **< 1 ms** | **966.4 µs** (0.97 ms) | Cumple |
| `completion_in_memory_fast_path` | Historial (10k entradas) + specs JSON (cero E/S de disco) | Siguiente frame (< 16 ms) | **491.1 µs** (0.49 ms) | Cumple |
| `completion_full_sync_query` | Consulta completa spec + rutas (`git commit --a`) | Siguiente frame (< 16 ms) | **35.2 µs** | Cumple |
| `nucleo_fuzzy_score_1000_candidates` | Puntuación fuzzy de 1,000 flags con `nucleo-matcher` | < 8 ms | **2.72 ms** | Cumple |

## Optimizaciones arquitectónicas

1. **PTY y parseo fuera de UI**: Hilos dedicados `souris-pty-reader` (lecturas de 16 KiB) y `souris-pty-writer` (pegados troceados de 4 KiB) con canales `flume` (**cero `tokio`**).
2. **CPU ~0% en reposo**: GPUI espera asíncronamente sobre un canal coalescionado `flume::bounded(1)`; no existen timers de polling ni repintados en idle.
3. **Salida sincronizada y dirty tracking**: Respeta DEC 2026 (`synchronized_output`) con timeout de expiración y el dirty tracking por fila de `rio-vt`.
4. **Rejilla GPU y caché de shaping**: `TerminalGridElement` dibuja solo celdas visibles, agrupa fondos adyacentes en un único quad y cachea líneas en `GlyphRunCache` (`lru`, 4,096 entradas) indexado por `(texto, fuente, tamaño, escala, colores, estilo)`.
5. **Autocompletado e historial no bloqueantes**: Escrituras SQLite en `souris-history-writer`; escaneos de disco/`PATH` en `souris-completion-worker` con cancelación `AtomicU64` y debounce de 20 ms; `PrefixIndex::recent_commands` usa selección parcial lineal (`select_nth_unstable_by`).
6. **Redimensionado coalescionado**: `ResizeCoalescer` (intervalo mínimo 32 ms) mantiene reflow visual instantáneo mientras limita los ioctl al PTY (`TIOCSWINSZ`/ConPTY).
7. **Perfiles de compilación**:
   - `[profile.dev]` usa `debug = "line-tables-only"` y `[profile.dev.package."*"] debug = false`, reduciendo el peso de `target/` en ~80% (~3 GB frente a ~15 GB) y bajando el enlazado incremental de tests a ~4 segundos.
   - `[profile.release]` usa `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`, `panic = "abort"`.

## Cómo reproducir benchmarks y perfilado

```bash
# Ejecutar todos los benchmarks criterion (modo rápido o corrida estadística completa)
cargo bench --bench parse --bench resize --bench prefix_ranking --bench completion --bench ranking -- --quick
cargo bench --bench parse --bench resize --bench prefix_ranking --bench completion --bench ranking

# Perfilado CPU en Linux con perf (opcional)
perf record --call-graph dwarf cargo bench --bench parse -- --profile-time 5
perf report
```


## Notas de endurecimiento recientes

- La superficie unificada estilo Warp renderiza el grid nativo como única vista del terminal, evitando instantáneas/tarjetas duplicadas de filas de salida y manteniendo selección/scrollback fieles.
- Los resizes coalescionados del PTY programan ahora un flush diferido de 40 ms para aplicar siempre el tamaño final del arrastre aunque no lleguen más frames.
- Las consultas de autocompletado llevan un `ShellContext` ligero por panel; el filtrado se hace en memoria sobre un registro de 240+ specs ya parseado, y los escaneos de rutas/PATH en segundo plano siguen fuera del hilo de UI con cancelación por generación.
- Los directorios de herramientas del usuario (`~/.local/bin`, `~/.cargo/bin`, pnpm/go/deno/bun, `%APPDATA%\npm`) se incluyen en el índice de ejecutables para que instancias lanzadas desde el escritorio vean CLIs instalados por el perfil.
