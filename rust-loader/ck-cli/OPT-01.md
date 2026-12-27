# Opt 01: one compact physical form index

Base commit 700384520f780fe2c09c84ef3afc9600109e7875. Branch opt/01-compact-keys. This experiment removes the duplicate stable-key hash table; the existing session key (generation, class, slot, local) is the compact identity. Stable lookups translate the namespace through the immutable plugin catalog. A form retains its original stable key, canonical lexical ordering, source facts, provenance and physical version handles. Regular and light slot 0 remain distinct. One removed hash bucket and duplicate stable key are no longer charged; the retained stable key is still charged. No built-in becomes a physical record.

76 ordinary tests (Store, Links, Session, Edit, Save, CLI) and four installed-data tests passed. The exact 532 native observations, 173 strict-mode diagnostics, two profile selections, and byte-identical save/failure scenarios were unchanged. Tests preserve equality of stable lookups, compact lookups, case-insensitive alias lookup, policy mismatch, and unknown namespace; existing overlays, grouping and generation tests remain.

## External sequential ABBA, logical P0

Same immutable four-file selection, no CK launch, dev opt-level=1, debug=0, incremental=0. Compiler and CK process check before the benchmark. A standalone runner pins its own process to affinity mask 1 before spawning each CLI, so their inherited affinity is checked before completion. Input hashes match before and after. No profiling in the loader's hot path. Background CPU is aggregate system CPU minus the tested process's CPU. Available physical memory before and after is recorded; it is not peak process RAM.

A: 9fbc255f9e3ede35736dc682762224e511e95a3e73b2567a42d7cbde9f966068

B: 4f7b6c41eee0229aa4cccaf293bca487c2e67e44f44cb88c92d1dc6c2754da17

| Run | Wall ms | CPU ms | PrepareStore ms | Publish ms | Background CPU ms | Available MiB before/after |
|---|---:|---:|---:|---:|---:|---:|
| 1 A | 19140 | 16812 | 15955 | 17621 | 13141 | 5842/5975 |
| 2 B | 16123 | 14672 | 14071 | 15670 | 9500 | 5975/5741 |
| 3 B | 17378 | 14609 | 15131 | 16882 | 16438 | 5741/5944 |
| 4 A | 21751 | 17391 | 18967 | 20732 | 26688 | 5944/5912 |

A mean wall 20.446s vs B 16.751s (−3.695s, 18.1%). CPU 17.102s vs 14.641s (−2.461s, 14.4%). PrepareStore 17.461s vs 14.601s (−2.860s). Both directions favor B, but A2 had more background activity; the wall delta should not be treated as an isolated or guaranteed performance effect. No valid comparison with native editor loading has been made. Full selection retained-memory accounting decreased by 280,343,704 bytes, from 2,688,110,083 to 2,407,766,379; this is not a measured working-set reduction. Review before integrating.

Raw results, logs, the runner and saved baseline binary are kept under target/opt-01 for review. Test fixtures removed: 984 bytes (0.001 MB rounded). Source files and earlier evidence retained; no push.
