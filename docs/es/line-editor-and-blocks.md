# Editor de línea y bloques de comando

> [English version](../en/line-editor-and-blocks.md)

## Máquina de estados del prompt y bloques

`PromptStateMachine` (`crates/terminal-core/src/prompt/state_machine.rs`) gestiona las transiciones:

```
Raw/NoPrompt ↔ PromptRendering (133;A) → PromptReady (133;B) → Submitting → Running (133;C..D) → Raw/PromptReady
```

- **Guardia estricta de activación**: `editor_active()` devuelve `true` **únicamente** en estado `PromptReady`, con integración detectada y sin pantalla alterna.
- **Captura de prompt y ocultado A→C**: Las celdas estilizadas entre `133;A` y `133;B` se capturan para mostrarlas en la cabecera propia mientras las filas A→C subyacentes se ocultan (`hidden_by_prompt_overlay`) para evitar eco duplicado.
- **Bloques**: `CommandBlockList` registra texto saneado, CWD, prompt capturado, hora de inicio, duración, código de salida (`Succeeded`, `Failed(code)`, `CompletedUnknown`) y rango de filas de salida. Las cabeceras muestran badges localizados de salida, duración y botón de copiar comando.
- **Cancelación y EOF**: `Ctrl+C` en el prompt copia la selección activa del input/stream si existe; si no, limpia el buffer local, cancela el envío pendiente y envía `0x03` al shell. `Ctrl+D` con buffer vacío reenvía `0x04` (EOF).

## Editor de línea en Rust puro (`crates/line-editor`)

`LineEditor` no depende de GPUI e incluye:
- Edición por graphemes Unicode (`unicode-segmentation`), movimiento por palabras, selección, hit-testing de ratón en filas envueltas, selección de palabra con doble clic, línea con triple clic, cortar/copiar/pegar y `Ctrl+A` para seleccionar todo exclusivamente en el editor activo.
- Pila local acotada de undo/redo (`Ctrl+Z` / `Ctrl+Shift+Z`).
- Kill ring estilo Emacs (`Ctrl+K`, `Ctrl+U`, `Ctrl+W`, `Ctrl+Y` yank, `Alt+Y` yank-pop).
- Wrapping por ancho de celdas (`unicode-width`, CJK doble ancho, marcas combinadas, emoji ZWJ) y preedit IME.
- Edición multilínea (`Shift+Enter` inserta `\n`; `Enter` envía usando la estrategia del shell).

## Navegación del historial con ↑/↓

`LineEditor::handle_vertical_key` implementa el comportamiento clásico de shell por recencia:
1. **Prioridad del popup**: Si el popup de autocompletado está abierto, **↑/↓** navegan las sugerencias del popup y nunca disparan el historial.
2. **Buffer vacío o entrada recuperada sin editar**: **↑** carga comandos anteriores por recencia (`last_used_at` DESC, deduplicado). **↓** avanza hacia entradas más recientes y al pasar la más reciente restaura el buffer vacío.
3. **Texto manual o entrada editada**: En cuanto el usuario escribe manualmente o modifica una entrada recuperada, **↑/↓** dejan de navegar el historial (mueven el cursor entre líneas lógicas y filas envueltas visualmente; `Shift+↑/↓` extiende la selección) o no hacen nada si el buffer cabe en una fila.
4. **Persistencia y fallback**: Usa consultas de recientes del historial SQLite cuando está habilitado (Fase 5) y recurre automáticamente a `SessionHistory` en memoria con la misma semántica cuando el historial persistente está desactivado.


## Enrutado de entrada y garantías de foco

- El panel de terminal activo adquiere el foco de teclado tras el primer frame y en cambios de pestaña/panel, clics y al cerrar Ajustes. `render` nunca modifica el foco.
- El editor del prompt reenvía toda tecla no gestionada al pipeline de texto/IME de GPUI en lugar de descartarla, y `EntityInputHandler` implementa rangos UTF-16 con selección y commits de preedit.
- Los atajos de la aplicación provienen del `keymap` configurable en `config.toml`. El modo TUI raw solo respeta bindings marcados `active_in_raw_mode`; las teclas estándar de TUI con un solo modificador (`Ctrl+C`, `Ctrl+D`, `Ctrl+Z`, etc.) nunca se capturan.
- Los eventos de ratón, rueda y selección del grid raw se enrutan solo fuera del modo prompt/bloques; seleccionar salida/comandos del stream o texto del compositor nunca filtra eventos de ratón al PTY. Los atajos de edición (`Ctrl+A/C/X/V`, `Shift+flechas`, borrado por palabra, ↑/↓ visual) se gestionan solo en `handle_editor_key_down`; las TUI raw/de pantalla alterna como opencode siguen recibiendo esas teclas sin cambios. El clic derecho sobre una selección activa del compositor abre `Cortar`/`Copiar`/`Pegar`/`Seleccionar todo`; sobre una selección del stream abre `Copiar` (nunca en modo contraseña ni en TUI raw/alt-screen).


## Superficie unificada estilo Warp

- El grid del terminal es siempre la única fuente de verdad para scrollback, salida, selección y fidelidad TUI; se eliminó el cambio dual entre tarjetas y grid.
- Las cabeceras de comando (cwd, comando, duración, código de salida) se dibujan inline sobre el grid nativo, y el compositor se acopla abajo solo en `PromptReady`.
- El popup de autocompletado usa el solver responsive compartido (flip/clamp/scroll), y el compositor comparte métricas de fuente, zoom y DPI con el terminal.
- Cerrar una pestaña cierra todos sus paneles y procesos, el desbordamiento mantiene visible la pestaña activa y cicla pestañas ocultas al pulsar, y los splits respetan tamaños mínimos.
- El estado activo del prompt alimenta la barra de estado (PromptReady, Running, TUI raw, fallback de shell nativo, Exited), y los resizes diferidos del PTY se aplican automáticamente tras el coalescing.


## Stream de bloques estilo Warp, dock inferior y modo contraseña

- Las sesiones de shell normales renderizan un **stream virtualizado y desplazable de bloques de comando**: cada bloque muestra una cabecera de contexto (`cwd`, rama Git, duración, estado de salida y acciones copiar/colapsar), la línea de comando resaltada y la salida con estilos ANSI. Mientras el comando corre, el bloque activo transmite filas de salida en vivo más el cursor relativo/forma de cursor (límite ~16 ms / 60 fps, omitiendo frames parciales de salida sincronizada DEC 2026) y se finaliza en `OSC 133;D`; las salidas grandes se acotan con aviso localizado de truncado. Las TUI de pantalla alterna siempre usan el grid nativo raw. Arrastrar con el ratón selecciona texto parcial de comandos/salidas entre varios bloques (doble clic palabra, triple clic línea, `Shift+clic` extiende); `Ctrl+C`/`Ctrl+Shift+C` copia la selección activa, incluida la del input del compositor.
- El dock inferior de comandos es **de ancho completo y plano** (solo borde superior, sin márgenes flotantes, tarjeta redondeada ni sombra). Permanece acoplado en modo shell normal: editor activo en `PromptReady`, estado “Ejecutando…” deshabilitado mientras corren comandos y campo de contraseña enmascarado cuando se detecta un prompt de contraseña.
- La franja de contexto muestra el `cwd` acortado y, dentro de un repositorio Git, **solo el nombre de la rama** (o hash corto en detached HEAD) leído directamente de `.git/HEAD`/worktrees sin lanzar `git`.
- Los **prompts de contraseña** (`sudo`, `su`, `passwd`, `ssh`, `git`, `gpg`, inglés/español/comunes) fuera de pantalla alterna cambian el dock a modo contraseña enmascarado: la entrada se muestra con `*`, admite edición/IME/pegar/backspace/`Ctrl+U`/`Ctrl+W`, se envía con `Enter`, se cancela con `Ctrl+C`, nunca se escribe en el grid/historial/bloques/logs y no se puede copiar al portapapeles.


## Identidad de prompt propia y pestaña de Ajustes

- SourisTerminal ignora el perfil visual del prompt del shell (`PS1`, oh-my-posh, starship, colores, celdas capturadas) al renderizar el dock y los bloques; solo usa metadatos `OSC 133/7/7337` para la estructura. El fallback raw y el grid de TUI en pantalla alterna siguen mostrando la salida del PTY sin modificar.
- La identidad del prompt pertenece a SourisTerminal y es configurable en `config.toml` bajo `[prompt]` (`name`, `color` hex, `symbol`, `show_cwd`, `show_branch`) con valores por defecto `name = "Souris"`, `color = "#89b4fa"`, `symbol = "❯"`, `show_cwd = true`, `show_branch = true`. Nombres/símbolos se sanean (controles/bidi eliminados, acotados) y colores inválidos caen al acento del tema.
- Los bloques de comando renderizan **solo la línea de comando** (símbolo/color propios + comando resaltado) y su salida, con acciones compactas de duración/estado/copiar/colapsar; no se muestra el nombre del prompt ni cabecera cwd/rama por bloque. El dock inferior muestra el nombre configurado, cwd/rama opcionales y el símbolo de entrada configurado. En `PromptReady`, el pill de rama es clicable: abre un popup buscable con ramas locales y remotas (actual/locales primero, badges de remota, navegación y filtrado por teclado, selección con ratón, scroll interno) y al elegir una ejecuta `git switch` con quoting seguro por el camino normal de envío de bloques sin borrar el borrador del compositor. La rama se refresca al terminar los comandos (`OSC 133;D`); las ramas solo remotas crean una rama local de tracking con `git switch -c <local> --track <remoto>/<rama>`.
- Las pestañas de terminal resuelven su título con prioridad **renombrado manual > título OSC 0/2 (opencode, etc.) > nombre de carpeta del cwd > nombre de terminal/prompt** (`Souris` por defecto en home/carpeta predeterminada de Windows). Las pestañas usan anchos compactos medidos según contenido (84–220 px activa / 180 px inactiva; los títulos cortos quedan compactos y la activa reclama espacio extra cuando hay sitio) y siluetas curvas a altura completa estilo Chrome/Warp con icono pequeño más el punto de acento a la izquierda de la barra; los títulos largos usan fundido final estilo Chrome y tooltip con el título completo al hover. Las pestañas nuevas aplican instantes los cambios de ancho por título/cwd hasta que el shell llega a su primer prompt (solo un fade-in sutil) para que el arranque no lance animaciones en cascada; después se animan apertura/cierre/reordenado/ancho, el arrastre sigue al cursor mientras los vecinos se deslizan a su posición, `×` circular al hover/activa, rueda sobre la barra para ciclar pestañas, clic medio para cerrar, doble clic para renombrar inline (`Enter` confirma, `Escape` restaura el título anterior, vacío vuelve al automático), y las pestañas ocultas se abren en un popup desplazable estilo hover que promueve la seleccionada al frente; el botón de engranaje / `Ctrl+,` abre una **pestaña de Ajustes** real con secciones laterales estilo Warp: Prompt (nombre/color/validación hex/swatches/símbolo/toggles/vista previa/reset), Terminal (directorio inicial), Ventana (columnas/filas), Apariencia (idioma/tema/zoom), Atajos (lista de solo lectura) y Acerca de. Los cambios se aplican en vivo a todos los paneles (incluido el título de la ventana del SO, que sigue al nombre del perfil) y se persisten en `config.toml` con permisos restrictivos.

## Parpadeo del caret y salida de bloques responsive

- Los carets del dock/editor/contraseña parpadean (~530 ms) solo con foco y se muestran sólidos en cada pulsación; los frames ocultos mantienen ancho constante para que el texto no se desplace. En modo contraseña el caret se coloca en la posición real enmascarada (entre los `*` correctos) y queda por encima del texto.
- La salida de los bloques se pinta con un elemento GPU por celdas usando `CellMetrics`/`GlyphRunCache` escaladas. Cada bloque calcula su ancho natural de contenido (recortando espacios por defecto finales, conservando fondos/estilos/wide chars) y se escala uniformemente para caber en el ancho disponible en vez de partir líneas; redimensionar no deja espacio vacío persistente de un ancho mayor anterior. La caché usa `(bloque, versión)` (filas + ancho natural); el grid raw/TUI en alt-screen mantiene el resize nativo por celdas.
- Los comandos largos del prompt se parten de forma segura en líneas de continuación; las columnas de wrap se calculan del ancho real en píxeles de la caja de entrada (descontando paddings del dock/input y prefijo del prompt) y no de las columnas del PTY; el recorte de tokens usa límites perezosos para evitar underflow con filas anteriores. El viewport del compositor se limita a 8 filas envueltas visibles con scroll de rueda, scrollbar sutil y auto-seguimiento del caret al escribir/navegar; clics y selección con scroll contabilizan el offset.
