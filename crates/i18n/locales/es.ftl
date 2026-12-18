# SourisTerminal — Catálogo de interfaz en español

app-title = SourisTerminal
app-tagline = Terminal acelerada por GPU con bloques de comando y autocompletado inteligente

# Chrome y controles de ventana
tab-new = Nueva pestaña
tab-close = Cerrar pestaña
tab-untitled = Terminal
tab-overflow-tooltip = Mostrar pestañas ocultas ({ $count })
tab-new-current-directory = Nueva pestaña en carpeta actual
tab-new-home-directory = Nueva pestaña en carpeta de inicio
pane-split-right = Dividir a la derecha
pane-split-down = Dividir abajo
pane-close = Cerrar panel
window-minimize = Minimizar
window-maximize = Maximizar
window-restore = Restaurar
window-close = Cerrar

# Menús y ajustes
menu-settings = Ajustes
settings-title = Preferencias
settings-close = Cerrar ajustes
settings-zoom = Nivel de zoom
settings-prompt = Prompt
settings-terminal = Terminal
settings-history = Historial
settings-history-enabled = Guardar historial de comandos
settings-history-max-entries = Máximo de entradas
settings-history-max-invalid = El máximo debe ser 100–1,000,000
settings-history-apply = Aplicar límite
settings-history-clear = Limpiar historial
settings-history-cleared = Historial limpiado
settings-history-autosuggest = Sugerir historial al escribir
settings-history-autosuggest-hint = Desactivado por defecto; añade comandos guardados como sugerencias inline de menor prioridad.
settings-history-hint = El historial se usa solo para navegar con ↑/↓ (más reciente primero); el autocompletado no lo usa.
settings-terminal-show-previous-session = Mostrar sugerencias de sesión anterior
settings-terminal-wsl-distro = Distribución WSL (wsl.exe)
settings-terminal-start-directory = Nueva terminal se abre en
settings-start-current = Carpeta actual
settings-start-home = Carpeta de inicio
settings-window = Ventana
settings-window-columns = Columnas
settings-window-rows = Filas
settings-window-apply = Aplicar tamaño
settings-window-reset = Restablecer a 116×24
settings-window-invalid = Las columnas deben ser 20–500 y las filas 5–200
settings-appearance = Apariencia
settings-keybindings = Atajos
settings-about = Acerca de
settings-prompt-name = Nombre del prompt
settings-prompt-color = Color del prompt
settings-prompt-color-swatch = Establecer color del prompt en { $color }
settings-prompt-symbol = Símbolo del prompt
settings-prompt-show-cwd = Mostrar directorio actual
settings-prompt-show-branch = Mostrar rama Git
settings-prompt-preview = Vista previa
settings-prompt-reset = Restablecer valores
settings-color-invalid = Color inválido; usa #RRGGBB o #RRGGBBAA
settings-enabled = Activado
settings-disabled = Desactivado
settings-version = Versión { $version }
settings-license = Licencia
settings-action-completion = Activar autocompletado
settings-action-cycle-locale = Cambiar idioma
menu-language = Idioma
menu-theme = Tema
menu-cut = Cortar
menu-copy = Copiar
menu-paste = Pegar
menu-select-all = Seleccionar todo
menu-clear = Limpiar historial visual
menu-zoom-in = Acercar
menu-zoom-out = Alejar
menu-zoom-reset = Restablecer zoom
locale-en = Inglés
locale-es = Español
theme-dark = Oscuro
theme-light = Claro

# Estado y estados vacíos
status-ready = Listo
status-running = Ejecutando
status-raw-mode = Modo TUI directo
status-shell-native = Shell nativo (entrada raw)
status-shell-exited = El shell finalizó (código { $code })
status-grid-size = { $cols }×{ $rows }
status-zoom = { $percent }%
empty-terminal-title = Iniciando sesión de shell
empty-terminal-subtitle = Esperando el prompt del shell o salida directa
empty-block-welcome = Listo para comandos
empty-block-hint = Ejecuta un comando abajo para crear tu primer bloque o pulsa ↑ para ver el historial.

# Sesión anterior
previous-session-title = Sesión anterior de { $time }
previous-session-count = { $count } comandos guardados
previous-session-hint = Haz clic en un comando para ponerlo en el prompt.
previous-session-dont-show = No mostrar de nuevo

# Prompt y bloques
block-copy-command = Copiar comando
block-copy-output = Copiar salida
block-copy-block = Copiar bloque
block-rerun = Reejecutar
block-bookmark = Marcar
block-unbookmark = Quitar marca
block-hidden-lines = { $count } líneas ocultas
block-collapse = Contraer
block-expand = Expandir
block-output-truncated = { $count } líneas anteriores omitidas
block-exit-ok = Salida 0
block-exit-error = Salida { $code }
block-duration-ms = { $ms } ms
block-duration-s = { $seconds } s
prompt-placeholder = Escribe un comando…
prompt-continuation = Continuación (PS2)
prompt-hint-keys = Enter ejecutar · Shift+Enter nueva línea · Ctrl+Space completar · Ctrl+R historial
prompt-run-commands = Ejecuta comandos
prompt-running = Ejecutando…
prompt-password = Contraseña
prompt-password-placeholder = Escribe la contraseña…
prompt-password-hint-keys = Enter enviar · Ctrl+C cancelar

# Autocompletado
completion-empty = Sin sugerencias
completion-hint-keys = Tab aceptar · ↑↓ navegar · Esc cerrar
completion-kind-branch = Rama
completion-kind-spec = Comando
completion-kind-flag = Opción
completion-kind-path = Ruta
completion-kind-executable = Ejecutable

# Búsqueda en historial
history-search-title = Buscar en el historial
history-search-placeholder = Escribe para filtrar el historial…
history-search-empty = Sin comandos coincidentes
history-search-hint-keys = ↑↓ navegar · Enter insertar · Esc cerrar

# Búsqueda en bloques
block-search-title = Buscar en bloques
block-search-placeholder = Buscar…
block-search-empty = Sin coincidencias
block-search-count = { $current } de { $total }
block-search-hint-keys = Enter siguiente · Shift+Enter anterior · Esc cerrar

# Paleta de comandos
palette-title = Paleta de comandos
palette-placeholder = Escribe un comando…
palette-empty = Sin acciones coincidentes
palette-hint-keys = ↑↓ navegar · Enter ejecutar · Esc cerrar

# Selector de rama Git
git-branch-switch-title = Cambiar rama
git-branch-search-placeholder = Filtrar ramas…
git-branch-loading = Cargando ramas…
git-branch-empty = No se encontraron ramas
git-branch-none = No hay repositorio Git en esta carpeta
git-branch-error = No se pudieron leer las ramas Git
git-branch-current = Actual
git-branch-remote = Remota
git-branch-hint-keys = ↑↓ navegar · Enter cambiar · Esc cerrar

# Errores y diálogos de seguridad
error-pty-spawn = No se pudo iniciar el shell: { $reason }
error-config-load = No se pudo cargar la configuración: { $reason }
error-spec-invalid = Especificación de autocompletado inválida ({ $file }): { $reason }
security-osc52-denied = Solicitud de lectura del portapapeles bloqueada por la política de seguridad
security-osc8-confirm = ¿Abrir enlace externo { $url }?
action-find-blocks = Buscar en bloques
action-history-search = Buscar historial
action-command-palette = Paleta de comandos
action-previous-block = Bloque anterior
action-next-block = Bloque siguiente
action-clear-blocks = Limpiar bloques
action-rerun-last-block = Reejecutar último bloque
action-reload-workflows = Recargar workflows
palette-workflow-label = Workflow · { $name }
workflow-prompt-title = Parámetros del workflow · { $name }
workflow-prompt-placeholder = Valor…
workflow-prompt-hint-keys = Tab/↑↓ cambiar campo · Enter ejecutar · Esc cancelar
action-toggle-theme = Cambiar tema
action-restart-shell = Reiniciar shell
action-dismiss = Cerrar
action-confirm = Confirmar
action-cancel = Cancelar
action-close = Cerrar
action-previous-match = Coincidencia anterior
action-next-match = Coincidencia siguiente
