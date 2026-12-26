# Sequential L golden fixture

Input SHA-256: 0b2143a162af85cbe7f292fe5b8020f975b4299cbf7fe23504c73505eb370758.
The synthetic input contains TES4 plus a MISC group with three records: plain, zlib-compressed, and empty.
expected.txt is emitted by the actual reference, not produced by the Rust parser or the fixture generator.
Rows contain seq_index, file_offset, payload_offset, type4, form_id, flags, payload_size,
declared_uncompressed_size, is_compressed, then a colon and the entire body in hex.

To reproduce on Windows, use a clean CKPE-Load-Lab checkout at
2f3226e7c5f08819c28e2999430568d19ebfdb5d ($L), WinLibs GNU C++ and its trusted zlib1.dll 1.3.2.
From this fixture directory, use a separate temporary build output ($exe) and compare without overwriting the golden:

    $cc = (Get-Command g++).Source
    $z = Join-Path (Split-Path $cc) 'zlib1.dll'
    & $cc -std=c++20 -O1 -DNOMINMAX -DWIN32_LEAN_AND_MEAN "-I$L/include" dump_l.cpp "$L/src/tes_format.cpp" "$L/src/zlib_runtime.cpp" "$L/src/loader_probe.cpp" "$L/src/readonly_prep_pipeline.cpp" -o $exe
    if ($LASTEXITCODE) { throw 'Compile failed' }
    & $exe plugin.bin actual.txt $z
    if ($LASTEXITCODE) { throw 'Reference failed' }
    if ((Get-FileHash actual.txt).Hash -ne (Get-FileHash expected.txt).Hash) { throw 'Mismatch' }

LF output SHA-256: 33356b5f9366f4e2ebba59db3a57ab92452757d22a02f19157d1bb751ac50471.
