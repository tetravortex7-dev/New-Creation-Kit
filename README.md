# New Creation Kit

Independent Rust project for a compatible, responsive Creation Kit workflow, beginning with Fallout 4. The loader remains under `rust-loader/`. Current CLI supports tested partial record paths; full editing and UI replacement remain planned work.

## Current status

- **Available:** the standalone Rust loader, experimental CLI and explicitly documented partial record inspection/editing workflows.
- **Not implemented:** a complete standalone Rust editor GUI, full editing parity, and an MCP server. The visual/UI design has not yet been defined; no finalized mockups or production interface exist. These are roadmap goals, not released features.

The loader was developed in the existing CKPE fork and imported at original commit `7c39fe07e354907b99bfa70cbf1da383e9427387`. Only the `rust-loader/` history was imported; CKPE C++ source, proprietary editor binaries, game files, private prompt logs and temporary build outputs were excluded. `HISTORY-MAP.tsv` maps the original commit IDs to the independent repository. The original fork and license remain preserved; the inherited LGPL-3.0 license is retained here. Historical benchmark notes may reference the original fork IDs.

First build from the existing individual Cargo manifests. Read the module contracts and the CLI README under `rust-loader/`. Use real fixtures read-only, save only disposable copies, and verify output before merging changes.

Long-term: an independent, compatible Rust editor with a responsive UI and a shared command layer for GUI and MCP, verified against the original Creation Kit behavior.

## Contribute

For a Linux port, see the [Windows/Linux portability map](PORTABILITY.md) with confirmed OS-specific boundaries, independent work items and cross-platform acceptance tests. Linux file-backed support is not yet verified.

See the [contributor roadmap](ROADMAP.md) for accepted implementations, the full 54-block functional map, open work, benchmark evidence, and contribution guidelines. Pick a Ready item from the [task queue](TASKS.md) and coordinate it in [GitHub Issues](https://github.com/tetravortex7-dev/New-Creation-Kit/issues) before implementing it. The detailed reverse-engineering evidence is in [reverse.md](reverse.md). Check existing issues and pull requests before claiming work; keep the task status current. Contributions via forks and PRs are welcome. The core functionality is the current priority; external PR reviews are queued until the core is established, and only independently reviewed, tested contributions may be merged.

## External interface

See [API reference](API.md) and [error reference](API_ERRORS.md) for the current document interface, command syntax, and future MCP/UI contract.
