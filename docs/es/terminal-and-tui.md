# Emulación de terminal y compatibilidad TUI

> [English version](../en/terminal-and-tui.md)

## Motor e hilos dedicados de PTY

SourisTerminal envuelve `rio-vt` (`0.5.x`, `default-features = false`) detrás de `TerminalEngine` (`crates/terminal-core/src/engine/mod.rs`) junto con `portable-pty` (`0.9`) en hilos dedicados del sistema con canales `flume` (**sin `tokio`**):

- **Hilo lector (`souris-pty-reader`)**: lee bloques de 16 KiB del PTY, ejecuta `OscTap`, avanza `RioAdapter`, actualiza la máquina de estados del prompt, reenvía de inmediato las respuestas a consultas VT a la cola de escritura del PTY y notifica un canal `bounded(1)` coalescionado para que GPUI repinte como máximo una vez por lote y consuma ~0% de CPU en reposo.
- **Hilo escritor (`souris-pty-writer`)**: drena los bytes salientes en fragmentos acotados de `4 KiB` (`PTY_PASTE_CHUNK_BYTES`) para que pegados grandes nunca bloqueen el hilo de UI.
- **Variables de entorno**: `TERM=xterm-256color`, `COLORTERM=truecolor`, `TERM_PROGRAM=SourisTerminal`.
- **Nota sobre Windows ConPTY**: `portable-pty` usa ConPTY en Windows 10/11. En Windows 11 22H2+ con soporte de `PSEUDOCONSOLE_PASSTHROUGH_MODE`, el modo passthrough mejora la fidelidad de secuencias VT (como teclado Kitty y estilos de subrayado); SourisTerminal mantiene compatibilidad tanto con ConPTY estándar como con passthrough.

## Invariante estricta de compatibilidad TUI

El editor propio del prompt y los overlays de autocompletado se activan **únicamente** en `PromptState::PromptReady` con integración activa y sin pantalla alterna. Cuando hay un comando en ejecución (`OSC 133;C`), pantalla alterna activa (`DECSET 1049`) o sin integración, **el 100% del teclado pasa en crudo al PTY**.

Los atajos reservados de la aplicación (`Ctrl+Shift+C/V`, `Ctrl+Shift+T/W/D/E`, `Ctrl+=/Ctrl+-/Ctrl+0`) están verificados por tests unitarios para no robar nunca teclas de TUIs (`Ctrl+C`, `Ctrl+D`, `Ctrl+Z`, `Ctrl+R`, `Ctrl+W`, `Ctrl+B`, `Alt+*`, teclas de función).

## Protocolos de entrada y terminal soportados

| Área | Capacidades soportadas |
| --- | --- |
| **Teclado** | Teclas legacy VT/xterm, cursor de aplicación (`DECCKM`), teclado numérico de aplicación (`DECKPAM`), `modifyOtherKeys` niveles 1 y 2, **protocolo Kitty keyboard** completo (pila push/pop + los 5 flags: disambiguate, tipos de evento press/repeat/release vía `on_key_down`/`on_key_up` de GPUI, alternate keys, all keys as escapes y associated text). |
| **Ratón y rueda** | Modos `1000` (clic), `1002` (arrastre), `1003` (movimiento), `1005` (UTF-8), `1006` (SGR extendido), fallback X10, modificadores Shift/Alt/Ctrl y rueda arriba/abajo. Mantener `Shift` permite selección local aun con captura de ratón activa. |
| **Pegado y foco** | Bracketed paste (`DECSET 2004`) saneado contra cierres prematuros y controles, eventos de foco (`DECSET 1004` `CSI I`/`CSI O`). |
| **Consultas VT** | DA1 (`CSI c`), DA2 (`CSI > c`), DSR (`CSI 5 n`), CPR (`CSI 6 n`), DECRQM (`CSI ? Pm $ p`), XTWINOPS (`14t`/`18t`), colores dinámicos (`OSC 4/10/11/12`), consulta Kitty keyboard (`CSI ? u`). |
| **Renderizado** | 16/256/truecolor 24-bit, negrita/tenue/cursiva/inverso/oculto/tachado, subrayados simple/doble/ondulado/punteado/discontinuo con color propio, caracteres anchos/emoji/marcas combinadas, formas de cursor (bloque/barra/subrayado/hueco), scrollback, selección (arrastre, doble clic palabra, triple clic línea), salida sincronizada DEC 2026 con expiración y reflow al redimensionar. |
| **Imágenes** | Los eventos gráficos sixel/kitty/iTerm2 están acotados por `ImageLimits` (16 MiB payload, 4096×4096, 16M píxeles); **el soporte de imágenes no se anuncia en DA1** hasta que el renderizador de sprites las dibuje. |

## Renderizador GPU de rejilla

`TerminalGridElement` (`crates/ui/src/terminal/grid_element.rs`) dibuja únicamente las filas visibles:
1. Coalesciona celdas consecutivas con igual fondo en un único quad GPU.
2. Agrupa celdas consecutivas con el mismo estilo de texto en runs y cachea su shaping en `GlyphRunCache` (`lru`, 4096 entradas por defecto) indexado por `(texto, fuente, tamaño, escala, colores, estilo)`.
3. Pinta cursor y selección como overlays GPU.
