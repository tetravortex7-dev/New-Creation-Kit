# ck-links · module 12

An immutable, read-only dependency view over the addressable forms in one finished ck-store registry. It does not infer Creation Kit policy, scan opaque bytes, or generate native usage callbacks. It does not read or write plugins. The caller supplies the same explicit winner policy that it intends to consume. Optional expected target types are keyed by source record type, internal version and the exact field path. The present built-in ck-fields schema does not establish a comprehensive Fallout reference schema. The fixtures declare their own test fields; they do not prove coverage on real mods.

## Building and reading

1. Build the registry from ck-fields using RetainOwnedFields for an actual field graph (SpanOnly is sufficient for opaque data). LinkGraph::build accepts a compact registry too; its rows explicitly report FieldsNotRetained and cannot establish absence of links.
2. Select winners for all forms before considering the first reference. Emit links only for active winning source versions. Keep the source version handle, complete borrowed FormIdFact (including raw plugin/revision, MAST context and offset), exact repeated or nested FieldPath, and array element number. No recursion or traversal is required to resolve a forward, self, or cyclic link.
3. direct(form_handle) validates store/generation; links() is ordered by canonical source key then decoded field/element order. incoming(stable_key) returns the same edges, preserving all occurrences and that order. It includes attempted references to known keys without an active destination, including absent, deleted and type mismatches. Null and unresolved raw IDs, which have no trustworthy key, have no reverse entry. The exact unresolved reason is carried in fact.resolution; the exact ambiguous/deleted/ignored/unconfirmed policy decision is carried in Winner. Lookup of a field is deliberately separate from edge lookup: missing field, empty reference array, explicit null and opaque body are not interchangeable.
4. row().coverage describes what is known *at the source*; catalog_is_partial concerns incomplete plugin ingestion or unkeyed records, not schema coverage. Absence means absent in this snapshot, never a general claim about the game. No edges are invented for unkeyed source records, historical losing versions, TES4 headers, or group ownership. Source and target handles refer only to registry(), never to a different store of the same numeric session generation.

## Replacing a snapshot

replace() builds the complete candidate before swapping it in. A new registry, revision, generation, or winner policy can therefore change both incoming and outgoing links, and a failure leaves the old graph in place. This baseline rebuilds, rather than claiming partial invalidation. The lifetime of the graph is bounded by its borrowed snapshots; no registry or pointer can be freed beneath it.

## Cost and follow-up

Each form's winner is computed once, not once per incoming edge. Dense registry slot indices access a vector of source rows (sparse snapshots retain a hash map), and public form queries still validate exact store ownership and slot generation. Destination lookup uses the checked SessionFormKey after validating the namespace, source MAST context and local number; stable keys remain the reverse-index identity. See BENCHMARK.md for measured synthetic improvement and limitations. Each link is materialized once; reverse rows contain indices, not cloned facts. Discovery order is explicit rather than relying on hash-map iteration. Typical work is linear in versions, retained fields and reference occurrences apart from upstream key validation and hashing; a cold field_presence query scans only the requested source. A replacement temporarily holds both indices. No separate graph memory budget is currently enforced.

Optimization hypotheses (unmeasured): for large mostly static catalogs, measure reverse-row allocations before replacing small per-target vectors with packed offsets. For frequent small edits, use observed incoming edges to invalidate affected target statuses; source winner changes also invalidate outgoing edges, and a new session/MAST table cannot reuse old version handles. Compare any incremental result against a fresh build across revision and override changes. No editor load-time improvement is claimed.

## Targeted checks

Run from this crate: cargo fmt --check, cargo check --locked --offline --tests, cargo test --locked --offline. Tests generate TES4/GRUP bytes, run the real prep/fields/keys/store chain, and inspect public graph queries. Real mods, native CK E2E, usage event replay and integration benchmarks are outside this module.

## CK 1.11.246 base verification

The optional native profile compares the registry-bound concrete immutable base snapshot, exactly 330776576 bytes, against the pinned SHA-256 before admitting its known builtins. A prepared fingerprint can only be reused for the same snapshot object. An unavailable provider or incorrect length/digest does not grant a match. Digest calculation neither opens a file nor certifies disk coherence; cancellation during preparation still precedes reporting a links error. See the [platform provider](../ck-pal/CONTRACT.md#fingerprinting-immutable-bytes).
