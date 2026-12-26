# ck-masters (Module 02) Contract

Controlling architecture specification: `ASTRA-FINAL-PLAN.md` (§3.2, §4.2, §6.4, §8.1, §9).

## Scope and Ownership

- **Library (`ck_masters`)**: pure, `#![forbid(unsafe_code)]`, no filesystem/network/process I/O, depends only on `ck-format` (`std`-only, zero external third-party crates).
- **Inputs**:
  - `PluginMetadata` extracted directly from `ck_format::Tes4Header` (or header-only slice parse via `extract_plugin_metadata_from_bytes`) preserving exact `MAST`/`DATA` order, spans, `u64` values, raw bytes, `HEDR`, and raw `TES4` flags.
  - Explicit `PluginCatalog` of available plugin candidates with optional `SourceRevision`.
  - Explicit `PluginSelection` with ordered selected entries and zero or one active plugin.
  - Explicit `MasterPolicy` (name comparison version, `MAST` NUL handling, implicit dependency policy, `AllowSaveESM` / `AllowMasterESP` / active-dependent rules, base master protection list, and slot capacity limits).
  - Optionally, a supplied externally observed CK load order (`validate_supplied_order`).
- **Outputs**:
  - `LoadOrderPlan` with explicit `OrderProvenance` (`StandaloneInputOrderTies` vs `ValidatedSuppliedCkOrder`), ordered `ResolvedPlugin` entries, per-plugin `ResolvedMasterRef` in original `MAST` sequence, `SlotCountSummary`, and non-fatal `PlanDiagnostic` entries.
  - Structured `MasterError` with `dependency_path` for every graph, identity, collision, role, slot-limit, or supplied-order failure.
- **Explicit non-goals for Module 02**:
  - FormID remapping, `StableFormKey`, `SessionFormKey`, `RuntimeFormId`, `FormHandle`, and ESL 12-bit key encoding (deferred to Module 03 `keys`).
  - Native CK integration, C ABI, or launching CK (deferred to Module 04+).
  - Inventing unverified native CK tie-breaking rules, runtime slot numbers, or BA2/loose resource precedence (deferred to Module 10).

## Identity and Collision Rules

- `PluginKey` identifies a logical plugin by full filename (with extension) and `NamePolicyVersion`. It never contains a runtime slot, load-order position, pointer, install path, or content hash.
- Full normalized name equality is always checked (`(policy, canonical_name)`), never hash-only equality.
- Raw original casing (`raw_name`) and raw `MAST` bytes (`RawMasterName`) are preserved verbatim.
- Non-ASCII bytes (`>= 0x80`), control bytes, interior NULs, path separators (`/` or `\`), empty names, and missing extensions are rejected explicitly as `InvalidPluginName` / `InvalidMasterName` rather than silently guessing codepage or locale case-folding.
- Two physical catalog candidates with the same raw name fail with `DuplicateCatalogCandidate`.
- Two physical catalog candidates differing only by ASCII case fail with `CatalogCaseCollision` under every name policy.
- `PluginCatalog::lookup_key` explicitly enforces `key.policy() == catalog.policy()` and returns `MasterErrorKind::PolicyMismatch` on cross-policy keys.
- Reachable closure expansion and cycle detection use an explicit heap-backed iterative DFS (`Vec<DfsFrame>`) with deterministic `MAST` traversal order, preventing call-stack overflow on arbitrarily deep dependency chains.

## Ordering Modes

1. **Standalone (`resolve_standalone`)**:
   - Deterministic Kahn topological sort over the reachable dependency closure.
   - Precedence is strictly determined by `MAST` edges; `MAST` tables are never sorted and regular/light lists are never merged to guess order.
   - Ties among simultaneously ready plugins break deterministically by input rank (explicit selection index first, then first-seen `(selection_order, mast_order)` for implicit catalog dependencies).
   - Output is tagged `OrderProvenance::StandaloneInputOrderTies`, and emits `PlanDiagnostic::StandaloneTieBreakUsed` whenever more than one plugin was simultaneously ready.
2. **Supplied Known CK Order (`validate_supplied_order`)**:
   - Validates the exact same catalog, selection, dependency graph, role, and slot-capacity invariants.
   - Independently verifies the supplied order has valid names, no duplicates, exact set equality with the required dependency closure, and satisfies `pos(master) < pos(plugin)` for every `MAST` edge.
   - Output is tagged `OrderProvenance::ValidatedSuppliedCkOrder` without claiming Rust derived native CK tie-breaking semantics.

## Slot Capacity Profile (Configurable, No Runtime Slot Assignment)

Default `SlotLimits::fallout4_default()`:

- `max_regular_plugins`: `254` (regular capacity `0x00..=0xFD`, excluding `0xFE` light space and `0xFF` dynamic forms).
- `max_light_plugins`: `4096` (12-bit light capacity `0x000..=0xFFF`).
- `max_masters_per_plugin`: `253` (ensures local master indices `0..M` and self index `M` stay within `0x00..=0xFD`).

These are explicit capacity validations on `PluginSlotClass` (`Regular` vs `Light`); no runtime slot numbers or FormID masks are assigned in Module 02.
