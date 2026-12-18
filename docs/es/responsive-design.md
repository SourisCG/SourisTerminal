# Diseño responsive

> [English version](../en/responsive-design.md)

SourisTerminal concentra todos los cálculos de diseño responsive en funciones puras testeadas sin GUI (`crates/ui/src/layout/responsive.rs`, `crates/ui/src/terminal/{layout,metrics}.rs`, `crates/ui/src/panes/{tabs,splits}.rs`), verificadas por `crates/ui/tests/{grid_layout,layout_metrics,popup_placement,responsive}.rs`.

## Métricas de celda, DPI alto y zoom

- `CellMetrics::compute` calcula ancho y alto lógicos de celda a partir del tamaño base de fuente, `scale_factor` del monitor (escalado fraccional Wayland/X11 en Linux; PerMonitorV2 en Windows) y nivel de zoom (`50%`–`300%`, pasos de `10%` con `Ctrl+=` / `Ctrl+-` / `Ctrl+0` o desde Ajustes).
- Las celdas se ajustan a píxeles físicos enteros (`round(raw * scale) / scale`) para mantener nitidez en monitores 1×, 1.25×, 1.5× y 2×.
- Al cambiar de DPI o zoom se invalida `GlyphRunCache` y se recalcula el reflow inmediatamente en todos los paneles abiertos.
- `GridDimensions::from_viewport` siempre garantiza un mínimo seguro de `1×1` celdas.

## Redimensionado en vivo y coalescencia de PTY

- `ResizeCoalescer` (intervalo mínimo `32 ms`) mantiene reflow visual instantáneo al arrastrar la ventana o paneles mientras coalesciona los avisos de tamaño al PTY (`TIOCSWINSZ`/ConPTY) para no saturar TUIs ni shells.
- El reflow funciona en pantalla normal, pantalla alterna (`DECSET 1049`) y en el editor/cabeceras de bloque.

## Chrome adaptable, pestañas, splits y popups

| Componente | Comportamiento responsive |
| --- | --- |
| **Tamaño mínimo** | Mínimo de ventana `360 × 240` px lógicos (`MIN_WINDOW_WIDTH`, `MIN_WINDOW_HEIGHT`). |
| **Breakpoints** | `Compact` (< 640 px), `Medium` (640..1080 px), `Expanded` (≥ 1080 px). En modo compacto se ocultan botones secundarios de split en la barra superior y se ajusta el truncado de cabeceras. |
| **Barra de pestañas** | Pestañas segmentadas planas a altura completa estilo Warp que comparten la superficie de la barra de título con separadores verticales sutiles y superficie más clara en la activa (sin siluetas curvas Chrome, pills redondeadas, puntos de estado ni punto de acento a la izquierda de la barra): `tab_width_for_title_width`/`fit_tab_widths` mantienen compactos los títulos cortos, permiten que la activa crezca hasta ~220 px (las inactivas largas topan en ~180 px), conservan los anchos cuando todo cabe y reducen proporcionalmente solo el exceso sobre el mínimo de 84 px bajo presión (`Full`/`Compact`/`Overflow`). `tab_strip.rs` gestiona la geometría/easing de slots; los títulos largos se truncan con elipsis y tooltip con el título completo al hover. `AnimatedStrip` interpola posición/ancho (180 ms ease-out cúbico) para transiciones estructurales de apertura/cierre/reordenado/renombrado/overflow; las pestañas recién abiertas aplican al instante los cambios de ancho por título/cwd hasta su primer prompt (fade-in de 90 ms) y el `+` las acompaña sin animarse, evitando movimiento en cascada al arrancar. Al arrastrar, la pestaña se levanta en una vista previa plana redondeada que sigue al puntero mientras los vecinos se deslizan continuamente a sus huecos. Las pestañas muestran `×` circular al hover/activa con tooltip de cerrar pestaña, rueda sobre la barra para ciclar pestañas y clic medio para cerrar. El overflow muestra el contador localizado `tab-overflow-tooltip` (con tooltip) y abre un popup Warp responsive con scroll interno; al seleccionar una se promueve a la primera posición y la última visible pasa a oculta. Clic derecho en `+` ofrece acciones explícitas de nueva pestaña en carpeta actual/inicio. |
| **Paneles divididos** | Árbol binario recursivo `SplitNode` (`Horizontal`/`Vertical`) con `MIN_PANE_WIDTH` (160 px) y `MIN_PANE_HEIGHT` (96 px) y proporciones acotadas (`0.15..=0.85`). Los divisores son asas arrastrables de 6 px (cursor `ew`/`ns`, acento al hover) con actualización continua de la proporción y doble clic para volver a 50/50; cada panel de una pestaña dividida muestra un botón `×` en la esquina (además de `Ctrl+Shift+W` para el panel/pestaña activa). |
| **Popups y overlays** | `compute_popup_placement` voltea automáticamente arriba/abajo respecto al cursor, hace clamp dentro de los márgenes y calcula el límite de elementos visibles con scroll. Paleta de comandos, barra de búsqueda en bloques, búsqueda de historial, formulario de parámetros de workflows y selector de rama Git usan paneles Warp redondeados con botones anterior/siguiente/cerrar y tooltips cuando aplica. |
| **Compositor y chrome** | Una tarjeta de compositor flotante y centrada (ancho máximo 820 px) se sitúa sobre el borde inferior con contexto/pistas de teclado integradas y borde de acento al enfocar; se elimina la barra de estado fija inferior (`statusbar_height = 0`), mientras que los indicadores de tamaño de rejilla y zoom viven en Ajustes → Ventana/Apariencia. Todos los botones de solo icono de barra, pestañas, paneles, overlays y acciones de bloque exponen tooltips explicativos al hover. |
- Redimensionar ventana/splits en vivo usa los anchos observados del frame anterior escalados sincrónicamente por la ratio del viewport, de modo que el último frame del drag ya pinta el wrap/escala final sin repintado posterior. Un debounce de settle de 90 ms coalesce el tamaño final; mientras `PromptReady` oculta el grid del PTY tras el stream de bloques, el resize del PTY se difiere hasta el siguiente envío de comando (sin wake-up, sin redibujado SIGWINCH del prompt y sin parpadeo final). Los snapshots de solo-resize que no cambian celdas/bloques visibles no generan repintados extra.


## Tamaño inicial de ventana (rejilla por defecto 116×24)

- La ventana se abre con una rejilla de terminal de **116 columnas × 24 filas** por defecto (`[window] columns = 116, rows = 24` en `config.toml`), convertida a píxeles lógicos de contenido usando las métricas reales de la fuente monoespaciada, el chrome de la app (barra de pestañas plana, altura del compositor flotante derivada de la fuente y bordes) y el factor de escala de la ventana, y acotada al área visible del monitor activo y al tamaño mínimo de ventana.
- La pestaña de Ajustes incluye una sección **Ventana** con campos editables `Columnas` y `Filas` (20–500 columnas, 5–200 filas), **Aplicar tamaño** (redimensiona la ventana actual usando métricas/chrome medidos) y **Restablecer a 116×24**; los cambios se guardan en `config.toml` y se usan en siguientes arranques.
- El cálculo usa píxeles lógicos de GPUI y la semántica de tamaño de contenido de `Window::resize` tanto en Win32 (marco nativo fuera del contenido, DPI PerMonitorV2) como en Wayland/X11 CSD, con `PlatformDisplay::visible_bounds()` excluyendo barra de tareas/dock.
