# New Creation Kit (NCK)

**Un Creation Kit más rápido, escrito en Rust para modders y el desarrollo de mods asistido por IA.**

[English](README.md) · [Русский](README.ru.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [简体中文](README.zh-CN.md)

**[Camino hacia la alfa de Windows](tasks/ALPHA-ROADMAP.md): 19 de 40 etapas aceptadas (47,5 %)**

`███████████████████░░░░░░░░░░░░░░░░░░░░░`

El progreso mide las etapas aceptadas, no la compatibilidad funcional completa con Creation Kit.

New Creation Kit es una reimplementación independiente y de código abierto del flujo de trabajo de Creation Kit, comenzando por Fallout 4. Queremos que los modders dediquen más tiempo a crear y menos a esperar la carga de plugins, buscar registros o repetir operaciones de edición.

## ¿Por qué creamos NCK?

- **Velocidad:** un editor ágil, carga eficiente y procesamiento paralelo donde las mediciones demuestren mejoras.
- **Eficiencia de memoria:** estructuras compactas, límites de recursos previsibles y menor consumo de memoria.
- **Modding con IA:** una capa documentada de comandos y API para la futura interfaz gráfica y las herramientas de IA. Un servidor Model Context Protocol (MCP) previsto permitirá a los asistentes inspeccionar registros del juego, ayudar a realizar cambios, validar resultados y automatizar tareas repetitivas mediante operaciones explícitas y acotadas.
- **Fiabilidad:** preservar los datos y el comportamiento original verificado, permitir deshacer cambios y validar los plugins guardados.
- **Extensibilidad:** componentes modulares en Rust, una vía hacia Linux y perfiles específicos para Skyrim y Starfield.

El editor podrá utilizarse sin IA. La IA será otra forma de acceder a las mismas funciones, no un requisito.

## Estado actual

- Cargador independiente en Rust y CLI experimental.
- Carga de plugins, resolución de archivos maestros, registros indexados, procedencia de versiones físicas, diagnósticos y límites de memoria.
- Inspección y comparación parcial de registros, edición transaccional limitada con deshacer/rehacer y SaveAs/reapertura verificados, además de soporte para ciertos archivos y tablas de cadenas.

El núcleo está en desarrollo activo. La paridad funcional completa, edición arbitraria, edición de escenas, GUI de producción y MCP **todavía no se han implementado**. El diseño visual no está definido y el soporte de archivos en Linux aún no se ha verificado. Consulta la [hoja de ruta](ROADMAP.md) para conocer las capacidades aceptadas y sus pruebas.

## Rendimiento

Resultados de pruebas A/B controladas del cargador independiente:

| Optimización | Tiempo medio | Mejora |
|---|---:|---:|
| [Claves compactas](rust-loader/ck-cli/OPT-01.md) | 20.446 → 16.751 s | −18.1% |
| [Procesamiento paralelo por lotes](rust-loader/ck-cli/OPT-03.md) | 14.783 → 13.145 s | −11.1% |
| [Memoria del almacén](rust-loader/ck-cli/OPT-09.md) | 9.034 → 7.122 s | −21.2% |

Son experimentos independientes sobre entradas y configuraciones documentadas, no una aceleración acumulada con respecto al editor original de Bethesda o la futura GUI. [Mediciones completas](ROADMAP.md#benchmarks-standalone-loader-not-native-creation-kit).

## Hacia dónde vamos

1. Completar el núcleo de Fallout 4: compatibilidad de datos, edición fiable, validación y recursos.
2. Exponer el núcleo mediante MCP para desarrollar mods con IA.
3. Crear un editor gráfico rápido en Rust sobre la misma capa de comandos.
4. Separar el comportamiento específico de cada juego en perfiles, añadir Skyrim y Starfield, y abordar las diferencias Windows/Linux según el [mapa de portabilidad](PORTABILITY.md).

## Contribuye

Damos la bienvenida a desarrolladores Rust, modders, testers y colaboradores que utilicen herramientas de IA.

Consulta la [lista de tareas](tasks/TASKS.md) ([tasks/](tasks/), [reports/](reports/)) con estados Ready, In progress y Done y la [hoja de ruta](ROADMAP.md). Revisa los [issues](https://github.com/tetravortex7-dev/New-Creation-Kit/issues) y [pull requests](https://github.com/tetravortex7-dev/New-Creation-Kit/pulls) antes de asumir una tarea libre. Sigue [AGENTS.md](AGENTS.md) y envía cambios mediante fork y PR. El núcleo es prioritario; las revisiones externas se programan una vez establecido, y toda integración requiere revisión independiente y pruebas satisfactorias.

Sigue el [procedimiento de asignación](tasks/TASKS-BACKLOG.md#claim-and-ownership-confirmation): no empieces sin confirmación del mantenedor ni dupliques tareas ya asignadas.

Compila a partir de los manifiestos Cargo de [rust-loader/](rust-loader/). Consulta [CLI](rust-loader/ck-cli/README.md), contratos de componentes, [API](API.md), [referencia de errores](API_ERRORS.md) y [evidencias de ingeniería inversa](reverse.md). Utiliza archivos de una instalación legal en modo de solo lectura; guarda únicamente copias desechables y verifica los originales.

## Licencia y origen

NCK es independiente de Bethesda y no distribuye binarios propietarios del editor, archivos de juego ni código C++ de CKPE. El cargador Rust se importó del fork original de CKPE en el commit `7c39fe07e354907b99bfa70cbf1da383e9427387`. [HISTORY-MAP.tsv](HISTORY-MAP.tsv) conserva la correspondencia del historial y se mantiene la [licencia LGPL-3.0](LICENSE).
