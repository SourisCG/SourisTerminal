# Especificaciones de autocompletado (JSON v1)

> [English version](../en/completion-specs.md)

SourisTerminal admite especificaciones de autocompletado JSON v1 extensibles y de datos puros cargadas desde:
- Specs empaquetadas (`crates/completion/specs/`): `git`, `cargo`, `docker`, `kubectl`, entre otras.
- Specs de usuario fusionadas encima:
  - Linux: `~/.config/souris-terminal/completions/*.json`
  - Windows: `%APPDATA%\SourisTerminal\completions\*.json`

Las specs son estrictamente datos declarativos — **nunca ejecutan comandos ni scripts** — y se validan con límites estrictos de esquema, tamaño de archivo, profundidad JSON y número de entradas.

*La referencia completa del esquema, tipos de argumento (`none`, `string`, `file`, `directory`, `executable`, `choice`) y guía de creación se amplían en la fase 5.*
