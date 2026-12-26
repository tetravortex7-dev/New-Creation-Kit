# Rust loader development rules

- KISS. Keep modules focused on one responsibility. Avoid needless abstractions and repeated work.
- Maximum 800 lines per Rust source file. Split by cohesive responsibility rather than artificially padding or squeezing lines.
- No comments or documentation comments in Rust source code. Use clear names and external documentation for necessary explanations.
- Use a lightweight, module-specific build/check and run the relevant tests. Do not run a full CKPE build or full Rust workspace/release build for an individual module.
- Each module gets a separate feature branch from `feat/rust-loader`. Merge into that integration trunk only after its contract and tests pass. Keep stable CKPE master unchanged until integrated E2E succeeds.
- Preserve prior tests and historical findings. Perform obvious local optimizations as the modules are implemented; defer broad performance optimization to the integrated pipeline review.
- Proactively identify optimization opportunities in every module. Report concrete alternatives, the expected benefit and trade-offs, with evidence or clearly labeled hypotheses. Apply obvious local improvements within the current approved scope; propose larger cross-module changes for the integrated review rather than silently changing unrelated modules.
