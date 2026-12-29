# Rust loader rules

- Follow the root [contributor rules](../AGENTS.md), especially task claims, branches from current main, review and verified publication.
- KISS: focused responsibilities, meaningful names and no unnecessary abstractions. Maximum 800 lines per Rust source file; split by cohesive responsibility.
- No comments or documentation comments in Rust source. Put necessary explanations in external documentation.
- Use lightweight crate-specific cargo fmt/check/test commands; do not run full CKPE or full workspace/release builds for one module.
- Preserve prior tests, budgets and historical findings. Apply obvious local optimizations within scope; propose larger cross-module changes with evidence and tradeoffs.
