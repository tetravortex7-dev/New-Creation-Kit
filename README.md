# New Creation Kit (NCK)

**A faster Creation Kit, built in Rust for modders and AI-assisted mod development.**

[English](README.md) · [Русский](README.ru.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [简体中文](README.zh-CN.md)

New Creation Kit is an independent, open-source reimplementation of the Creation Kit workflow, starting with Fallout 4. We want modders to spend more time creating and less time waiting for plugins to load, searching through records or repeating routine editing operations.

## Why we're building NCK

- **Speed:** a responsive editor, efficient loading and parallel processing wherever measured improvements justify it.
- **Memory efficiency:** compact data structures, predictable resource limits and lower memory consumption.
- **Modding with AI:** a documented command/API layer that both the future graphical editor and AI tools can use. A planned Model Context Protocol (MCP) server will let assistants inspect game records, help make changes, validate results and automate repetitive workflows through explicit, bounded operations.
- **Reliability:** preserve game data and original behavior where verified; make changes reversible and validate saved plugins before use.
- **Extensibility:** modular Rust components, a path toward Linux support, and game-specific profiles for future support of Skyrim and Starfield.

The editor should work for people who never use AI. AI is an additional way to work with the same editor capabilities, not a requirement.

**First alpha target:** [40-slice development strategy](tasks/ALPHA-ROADMAP.md). NCK is currently pre-pre-alpha; the initial release is planned as a bounded Windows Fallout 4 authoring workflow, not full Creation Kit parity.

## What works today

- Standalone Rust loader and experimental CLI.
- Plugin loading, master resolution, indexed records, physical provenance, diagnostics and bounded memory.
- Partial record inspection and comparison, restricted transactional editing with undo/redo and verified SaveAs/reopen, plus selected archive and string-table support.

The core is still under active development. Full Creation Kit feature parity, arbitrary editing, scene editing, a production GUI and MCP are **not yet implemented**; visual/UI design is not finalized. Linux file-backed support is not yet verified. See the [roadmap](ROADMAP.md) for accepted capabilities and evidence rather than treating partial support as complete.

## Performance

Selected controlled A/B results for the standalone loader:

| Optimization | Mean wall time | Improvement |
|---|---:|---:|
| [Compact keys](rust-loader/ck-cli/OPT-01.md) | 20.446 → 16.751 s | 18.1% lower |
| [Parallel batching](rust-loader/ck-cli/OPT-03.md) | 14.783 → 13.145 s | 11.1% lower |
| [Store memory](rust-loader/ck-cli/OPT-09.md) | 9.034 → 7.122 s | 21.2% lower |

These are separate measured experiments on recorded fixtures and configurations, not a cumulative speedup versus Bethesda's original editor or the future GUI. See the [full benchmark evidence](ROADMAP.md#benchmarks-standalone-loader-not-native-creation-kit).

## Where we're going

1. Complete the Fallout 4 core: data compatibility, reliable editing, validation and resource workflows.
2. Expose the core through MCP for AI-assisted mod development.
3. Build a fast Rust graphical editor on the same command layer.
4. Separate game-specific behavior into profiles, then extend to Skyrim and Starfield; address Windows/Linux differences as documented in the [portability map](PORTABILITY.md).

## Contribute

We welcome Rust developers, modders, testers and contributors using AI coding tools.

Start with the [task queue](tasks/TASKS.md) ([tasks/](tasks/), [reports/](reports/)), which distinguishes Ready, In progress and Done, and the [functional roadmap](ROADMAP.md). Check [issues](https://github.com/tetravortex7-dev/New-Creation-Kit/issues) and [pull requests](https://github.com/tetravortex7-dev/New-Creation-Kit/pulls) before claiming a Ready task. Follow [AGENTS.md](AGENTS.md) and submit changes via a fork and PR. Core functionality has priority; external PR reviews are queued until the core is established, and merges require independent review and passing tests.

Follow the [claim protocol](tasks/TASKS-BACKLOG.md#claim-and-ownership-confirmation): do not begin until the maintainer confirms your claim. An already claimed task must not be duplicated.

Build from the individual Cargo manifests under [rust-loader/](rust-loader/). Consult the [CLI notes](rust-loader/ck-cli/README.md), crate contracts, [API reference](API.md), [error reference](API_ERRORS.md) and [reverse-engineering evidence](reverse.md). Use legally installed game fixtures read-only; save only disposable copies and verify originals.

## License and origins

NCK is independent of Bethesda and does not distribute proprietary editor binaries, game files or CKPE C++ source. The Rust loader was imported from the original CKPE fork at commit `7c39fe07e354907b99bfa70cbf1da383e9427387`; [HISTORY-MAP.tsv](HISTORY-MAP.tsv) maps the original history. The inherited [LGPL-3.0 license](LICENSE) is retained.
