# New Creation Kit (NCK)

**An open-source Creation Kit in Rust, made for modders.**

[English](README.md) · [Русский](README.ru.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [简体中文](README.zh-CN.md)

**[Road to Windows alpha](tasks/ALPHA-ROADMAP.md): 19/40 accepted slices (47.5%)**

`███████████████████░░░░░░░░░░░░░░░░░░░░░`

Progress tracks accepted roadmap slices, not full Creation Kit feature parity.

NCK is an independent project to rebuild the Creation Kit workflow, starting with Fallout 4. Our goal is simple: less time waiting for plugins to load, looking for records and repeating the same steps; more time making mods.

## Why we're building NCK

- **Faster:** we want a responsive editor, faster loading and parallel processing where tests show a real benefit.
- **Less memory:** we use compact data structures and clear resource limits to keep memory use under control.
- **AI is optional:** the same documented commands and API will serve the editor and AI tools. A planned Model Context Protocol (MCP) server will let AI assistants read records, help edit and check mods, and automate routine work using clearly limited operations.
- **Reliable:** we preserve game data and tested original behavior. Changes should be reversible, and saved plugins should be checked before use.
- **Easy to extend:** the Rust code is split into components. We plan Linux support and separate game profiles for Skyrim and Starfield.

You will be able to use the editor without AI.

**Current status: pre-pre-alpha.** The [40-slice alpha plan](tasks/ALPHA-ROADMAP.md) aims for a working Fallout 4 modding workflow on Windows, not a complete replacement for Bethesda's editor yet.

## What works today

- A standalone Rust loader and an experimental command-line interface (CLI).
- Loading plugins, resolving master files, indexing records, tracking where records come from, reporting problems and limiting memory use.
- Reading and comparing some records; making limited changes that either apply in full or not at all, with undo and redo; saving a copy and checking it opens again. Some archives and string tables are supported.

The core is still in development. Arbitrary editing, scene editing, a production GUI, MCP and full Creation Kit feature parity are not ready. The interface design is not final, and file-backed support on Linux has not been verified. The [roadmap](ROADMAP.md) lists what has actually been tested and what is still missing.

## Performance

We measured these improvements in separate tests of our standalone loader:

| Optimization | Mean wall time | Improvement |
|---|---:|---:|
| [Compact keys](rust-loader/ck-cli/OPT-01.md) | 20.446 → 16.751 s | 18.1% lower |
| [Parallel batching](rust-loader/ck-cli/OPT-03.md) | 14.783 → 13.145 s | 11.1% lower |
| [Store memory](rust-loader/ck-cli/OPT-09.md) | 9.034 → 7.122 s | 21.2% lower |

Each result is a separate measured comparison with its own recorded test data and settings. These percentages cannot be added together and are not a comparison with Bethesda's original Creation Kit or our future GUI. See the [full benchmark evidence](ROADMAP.md#benchmarks-standalone-loader-not-native-creation-kit).

## Where we're going

1. Finish the Fallout 4 core: compatible data, safe editing, validation and resource handling.
2. Add MCP so AI tools can work with the core.
3. Build a fast graphical editor in Rust, using the same commands.
4. Separate game-specific behavior into profiles, then add Skyrim and Starfield. See the [portability map](PORTABILITY.md) for Windows/Linux differences.

## Contribute

Rust developers, modders, testers and people who use AI coding tools are welcome.

1. Pick a Ready task from the [task queue](tasks/TASKS.md). All tasks are in [tasks/](tasks/); test reports are in [reports/](reports/). See the [functional roadmap](ROADMAP.md) for the bigger picture.
2. Check [issues](https://github.com/tetravortex7-dev/New-Creation-Kit/issues) and [pull requests](https://github.com/tetravortex7-dev/New-Creation-Kit/pulls) to avoid doing the same work as someone else.
3. Follow the [claim protocol](tasks/TASKS-BACKLOG.md#claim-and-ownership-confirmation). Wait for the maintainer to confirm your claim before starting. Do not claim a task that is already taken or Done.
4. Read [AGENTS.md](AGENTS.md), fork the repository and submit a pull request.

The core comes first. External PR reviews are queued until the core is established. Changes are merged only after an independent review and successful tests.

Each Rust component under [rust-loader/](rust-loader/) has its own Cargo manifest. Start with the [CLI notes](rust-loader/ck-cli/README.md) and the component contracts. See the [API reference](API.md), [error reference](API_ERRORS.md) and [reverse-engineering evidence](reverse.md). Use legally installed game files in read-only mode, save changes only to disposable copies and verify that originals remain unchanged.

## License and origins

NCK is independent of Bethesda. We do not distribute proprietary editor binaries, game files or CKPE C++ source. The Rust loader was imported from the original CKPE fork at commit `7c39fe07e354907b99bfa70cbf1da383e9427387`; [HISTORY-MAP.tsv](HISTORY-MAP.tsv) links the original history. The inherited [LGPL-3.0 license](LICENSE) remains in place.
