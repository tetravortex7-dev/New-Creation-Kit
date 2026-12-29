# New Creation Kit development rules

## External API documentation

- After implementing each module, update the root `API.md` and `API_ERRORS.md` to match the actual external API before independent review and merge into `main`.
- Document each added or changed external operation: purpose, accepted parameters and constraints, return values, error variants, their causes, and concrete caller recovery actions. Keep descriptions concise and consistent with the implementation.
- Cover only externally callable APIs used by the CLI and intended for future UI/MCP integration; do not document private crate internals as public interfaces. Explicitly identify any unsupported or planned behavior.
- A module is not complete until its external API and error documentation have been checked against the code. If no external contract changes, verify both files and record that no update is needed; do not invent API changes.

## Physical record evidence

- For typed FACT reads, keep the observed versions and field widths, omissions and duplicates in `reverse.md`. Check the physical header of each contribution before decoding and retain its provenance. Do not infer support across gaps in the version list.
- When a typed result enum grows, check the public raw GMST DATA budget boundary and document any shift without increasing the limits.
