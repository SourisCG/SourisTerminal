# Historial de comandos

> [English version](../en/command-history.md)

`crates/command-history` guarda los comandos ejecutados (registrados al recibir `OSC 133;C`, nunca al cancelar) en una base SQLite embebida en `data_local_dir` con permisos `0600` en archivo y `0700` en directorio en Linux.

- **Ranking para autocompletado por prefijo**: Coincidencia literal de prefijo hasta el cursor ordenada por `usage_count DESC`, desempate `last_used_at DESC` (sin fuzzy para historial en v1).
- **Navegación ↑/↓ por recencia**: Consulta independiente ordenada por `last_used_at DESC` (deduplicada) usada cuando el buffer está vacío; recurre al historial de sesión en memoria si el historial persistente está desactivado.
- **Privacidad y seguridad**: Solo SQL parametrizado, opción para desactivar en `config.toml`, límite de retención, sin logging de comandos y nunca se ejecutan automáticamente.

*El esquema completo, escritor asíncrono y benchmarks se detallan en las fases 5 y 6.*
