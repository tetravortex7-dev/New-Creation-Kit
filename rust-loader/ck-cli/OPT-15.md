# Opt 15 - canonical traversal of the paged index

Base 667c250d2fabb65609340b7fd4916cb7a0ff75d8. Finalization sorts only the same small plugin index vector by actual PluginKey::cmp (policy then canonical name). Each validated plugin slot selects a separate root. Sparse entries already have ascending offsets. Dense entries are visited by offset, skipping zero. Thus the three levels emit increasing local IDs, including custom light widths. Each unique populated location maps back to its original form_order handle. Alias and override resolution already happened on insertion. Unkeyed records have no location. No new full pass, physical reordering or retained allocation. The count check uses vector lengths.

The previous preflight, fallible output reserve, optional capacity accounting and in-place stable-key comparator fallback remain. The old pack helper is test-only to preserve Opt13 assertions. For four plugins and 2,169,344 forms the requested scratch drops from 17,354,768 B to 8 B. This does not reduce measured process peak. New traversal test covers dense directory levels, sparse and singleton boundaries, dense leaf holes, empty slot, custom 24-bit light maximum, class isolation and invalid generation/slot.

## Clean CLI

Same offline dev opt-level 1, debug 0, incremental 0. W4/B128, P-only 0x5f. Reused Opt14 external timer with separate binaries and reports. SHA-256 of four ESMs and both executables checked before and after each series. Two-second pre-window up to 1.5 background cores, starting RAM >=4400 MiB within 256 MiB of series reference, 640 MiB guard. One rejected pre-window, no discarded launches.

A 53b086b2d34d0bc0f283ff0c037b19eae7789cc762bf1bfbb6c69d3ad809baa4

B 6b6857fb4752b15a2acc3cddf646d2f0a4ef8c11c315dba88ff0bbd874ff9bd6

|Series|Wall ms|CPU ms|PrepareStore ms|Publish ms|Other CPU ms|WS MiB|Private MiB|Min available MiB|
|---|---:|---:|---:|---:|---:|---:|---:|---:|
|ABBA A|5301|6953|3442|5011|3312|2996|4111|3851|
|ABBA B|5269|7109|3390|4983|2656|2995|4111|3977|
|ABBA B|5337|6906|3531|5147|2656|2997|4111|4139|
|ABBA A|5521|6969|3615|5309|5719|2996|4111|3954|
|BAAB B|5298|7188|3525|5095|4297|2997|4111|3890|
|BAAB A|5486|7312|3672|5293|5859|2996|4112|3800|
|BAAB A|5568|7344|3750|5376|8344|2997|4111|3810|
|BAAB B|5147|6906|3380|4949|3500|2996|4112|3902|

ABBA wall A 5411 -> B 5303 ms, BAAB 5527 -> 5222.5 ms. Overall 5469 -> 5262.75 ms (-3.77%), child CPU 7144.5 -> 7027.25 ms (-1.64%), PrepareStore 3619.75 -> 3456.5 ms (-4.51%). Wall and PrepareStore improved in 4/4 adjacent pairs, child CPU in 3/4. ABBA mean CPU rose 46.5 ms. Other CPU averaged 5808.5 -> 3277.25 ms, lower for B in every pair. The full wall delta includes uncontrolled background variation. Mean peak WS 2996.25 MiB and sampled private 4111.25 MiB identical. All eight published 2,169,344 forms, 2,171,199 versions, zero blocked/diagnostics, 2,281,145,947 retained bytes. Standalone partial coverage only.

Separate diagnostic ABBA, timer around canonical vector allocation and construction only, in order 106.051 / 16.796 / 18.233 / 97.030 ms. A mean 101.541 -> B 17.515 ms (-84.026 ms, -82.75%). No diagnostic runs included in clean results. Both source files restored byte-for-byte. Use saved candidate.exe for the measured binary, since a subsequent clean rebuild has a different executable hash.

## Verification

Offline ck-store 44 passed, ck-cli 3 ordinary and 4 installed passed sequentially on installed fixtures with W4/B128. Original assertions unchanged. Separate optional external fixtures and native CK not run. Raw scripts, binaries, JSON, test output and numbered logs in local rust-loader/target/opt-15. No push or merge.
