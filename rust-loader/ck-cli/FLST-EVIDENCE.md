# FLST cross-check · 2026-12-27

Standalone validation **refused publication** on both complete selections. Baseline `39f0a8653ecbbe18e4043c81de4b7458bbb391bc`, tested code `3c7703b8d8d3f58692b147603556bd8bdfcf0bce`. See [the original CLI report](README.md) for the four input SHA-256 values, isolated SimSettlements copy, prefix scope, budgets, toolchain and initial failures. These are the same inputs. Installed Sim Settlements is version 4.2.9b. No independent confirmation of the 3-in-1 label.

## What the external reader establishes

FO4Edit 4.1.5f x64 (7C57FA01), local xFOEdit64.exe SHA-256 `5A27B76DC4F6634AC4C3B290434B9BCA0B5D15BB57271F94B81C37DAE85A94AF`. An isolated run selected the base and SimSettlements. A second run added Far Harbor and Nuka-World in the same order as the CLI. An independent test compared all 532 ordered LNAM values against the physical records and checked every file's declared masters and the physical target types. The FO4Edit export is test evidence only. No names or resolved IDs from that export enter the loader.

| Source | Physical facts | FO4Edit observation | Strict Session |
|---|---|---|---|
| Fallout4.esm HC_Rules, FLST 00000876, record 1514811, offset 324660886 | 0 MAST, nine LNAM with prefix 01, first 0100080D | All nine link to Fallout4.esm GLOB HC_Rule_* with the same low 24 bits, first 0000080D HC_Rule_NoFastTravel. Consistent with and without DLC. | 9 UnresolvedId, MasterIndexOutOfRange 1 vs 0 |
| SimSettlements.esm kgSIM_AVTester, FLST 01006349, record 40767, offset 24755663 | One MAST Fallout4.esm. 523 LNAM, all prefix 00. | 359 AVIF owned by Fallout4.esm, 164 distinct AVIF owned by FO4Edit's virtual Fallout4.exe. First 00000310 AbsorbChance, next 000002D5 ActionPoints belongs to the ESM. The owner form appears as 03006349 with both DLC. | 164 AbsentFromRegistry in fallout4.esm, first local 000310 |

Raw IDs are source-relative. The selected file at load slot 01 cannot explain HC_Rules. With Far Harbor in that position, 0100080D there is REFR and 01000810 is WRLD, while the expected base targets are GLOB. The installed `Data\Scripts\Source\Base\Hardcore\HC_ManagerScript.psc` (SHA-256 `971979E4CA1BD21D792B6524EAD6264A2485D8AF797D981EC3C2059C8CDCA36B`) uses HC_Rules as a FormList and casts its members to GlobalVariable at lines 183–184 in a debug function. It establishes intended type, without proving the engine's index conversion or whether the function runs.

The 164 external IDs span 000002BC–00000389. Forty **other** low IDs below 0x800 in this list resolve to physical AVIF. A range fallback would conflate them. The report had no unresolved LinksTo values, no null slots and no evidence of an intentional sentinel. FO4Edit presented Fallout4.exe even though its isolated Data directory contained only plugins. Its virtual definitions do not establish an active CK registry. The [xEdit hardcoded forms discussion](https://github.com/TES5Edit/TES5Edit/issues/267) explains the separate question of verifying such entries in CK.

## Native evidence boundary at the initial checkpoint

The subsequent [stock CK experiment](NATIVE-FLST.md) now establishes the pre-load AVIF inventory and both lists' ordered members. This section preserves the earlier evidence boundary.

Reviewed the available CKPE.Fallout4 sources under CKPE-Load-Review/UIA-Native-Build/source (base-input-manifest source a2abacd8f7a411190facae232cf48d7fcac91268). BGSListForm.h describes the array of form pointers. ActorValueInfo.h describes the form layout. TESFile.h/.cpp and TESForm.h do not provide validated input-to-target results for these lists. This local source snapshot differs from the CLI revision. The available historical usage trace is a cell use census, without FLST slot outcomes. A text-only check of candidate name tokens in the installed executables found 200 of the 204 low-ID names in each. String presence lacks an ID binding, absence of a particular spelling does not establish a missing form. CreationKit.exe 1.11.246.0 SHA-256 `88ABBB8DD6CB9E3F81DF62E25B7878463CCF22B2D56A656D92074DDA20127E1A`. No CK launch, hooks or live object access.

A separate authorized native experiment would have to establish, on this editor build, the built-in AVIF inventory before loading the master and the actual ordered bound slots after loading. Compare the base alone, then the four-file order. Capture owner, physical index, target ID, type, defining provider, any omitted or null slot and warnings. Distinguish file-defined overrides from built-ins. Check a genuinely absent target and an out-of-range prefix outside the observed set as controls. Without those observations, general clamping, low-ID fabrication, or reclassifying blocked rows as NativeOnly would hide errors. The current registry can publish a bound slot only with a verified winner VersionHandle. No such handles exist for the virtual file.

## Reproduction

Use the environment and hash checks from [README](README.md) in PowerShell. For a fresh external-reader run use a new private directory. Keep the two-file exploratory output separate. The four-file test needs only the following export. For this console experiment the installed FO4Edit tool was copied to the lab, and only the private Module Selection list was confirmed.

```powershell
$lab="$PWD\target\flst-evidence"
$x="$HOME\Documents\FO4Edit"
if(Test-Path $lab){throw 'Use a new lab for another export, or reuse the checked evidence for the test below'}
New-Item -ItemType Directory "$lab\Data","$lab\Cache","$lab\Backups","$lab\Edit Scripts" | Out-Null
[IO.File]::Copy("$x\xFOEdit64.exe","$lab\xFOEdit64.exe",$false)
foreach($g in @($f,$c,$n,$s)){
    $new=Join-Path "$lab\Data" (Split-Path $g -Leaf)
    [IO.File]::Copy($g,$new,$false)
    if((Get-FileHash $g).Hash -ne (Get-FileHash $new).Hash){throw 'copy mismatch'}
}
Copy-Item -LiteralPath ck-cli\InspectFour.pas -Destination "$lab\Edit Scripts"
Set-Content -LiteralPath "$lab\Fallout4.ini" -Encoding ascii -Value @('[General]','sLanguage=en')
Set-Content -LiteralPath "$lab\plugins-four.txt" -Encoding ascii -Value @('*Fallout4.esm','*DLCCoast.esm','*DLCNukaWorld.esm','*SimSettlements.esm')
$opts=@('-fo4','-IKnowWhatImDoing',"-D:$lab\Data","-I:$lab\Fallout4.ini","-P:$lab\plugins-four.txt","-C:$lab\Cache","-B:$lab\Backups",'-DontCache','-nobuildrefs','-noloadarchives','-autoload','-script:InspectFour.pas','-autoexit')
Start-Process -FilePath "$lab\xFOEdit64.exe" -WorkingDirectory $lab -ArgumentList $opts -Wait
```

The installed tool used the existing local ACK Module Selection rule for the private list. No script writes to the inputs. No BA2 titles were needed to check raw identity, LinksTo, type and owning file. Output `links-four.txt` SHA-256 `CC8AD9B037F322E6287EB5E09D7906E01B66C88020A3D201ADA973F5C3C2D036`. The executable, ESM copies and exported rows are excluded from Git.

## Verification at 3c7703b

```powershell
$lab="$PWD\target\flst-evidence"
$env:CK_CLI_EVIDENCE=$lab
cargo fmt --manifest-path $m --check
cargo fmt --manifest-path ck-session/Cargo.toml --check
cargo check --manifest-path $m --offline --locked --tests
cargo build --manifest-path $m --offline --locked
cargo test --manifest-path $m --locked --offline --test fo4edit -- --ignored --nocapture
foreach($crate in 'ck-store','ck-session','ck-usage','ck-edit','ck-save','ck-cli'){
    cargo test --locked --offline --manifest-path "$crate/Cargo.toml" --quiet
    if($LASTEXITCODE){throw $crate}
}
$ErrorActionPreference='Stop'
if (Get-Process -Name cargo,rustc,link,cl,msbuild,xFOEdit64,ck-cli -ErrorAction SilentlyContinue){throw 'busy'}
$env:CK_CLI_DATA=$d
$env:CK_CLI_SIM_COPY=$copy
$test=Get-ChildItem "$env:CARGO_TARGET_DIR\debug" -Recurse -File -Filter installed-*.exe | Sort-Object LastWriteTime -Descending | Select-Object -First 1
function Measure-CliRun([string]$label,[string[]]$plugins) {
    $out="$PWD\target\$label.out"
    $err="$PWD\target\$label.err"
    $argv=@('--full','--english-tables', ('"'+$d+'"')) + @($plugins | ForEach-Object {'"'+$_+'"'})
    $proc=Start-Process -FilePath $exe -ArgumentList $argv -WindowStyle Hidden -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
    $peak=0L
    while(!$proc.WaitForExit(200)) {
        $proc.Refresh()
        $peak=[Math]::Max($peak,$proc.PeakWorkingSet64)
    }
    $proc.WaitForExit()
    "run=$label exit=$($proc.ExitCode) peak_ws=$peak"
    Get-Content $out,$err
}
Measure-CliRun 'prefix-flst' @($small)
Measure-CliRun 'master-flst' @($f)
Measure-CliRun 'full-flst' @($f,$c,$n,$copy)
& $test.FullName --ignored --nocapture
"regression_exit=$LASTEXITCODE"
```

77 regular tests passed (23 Store, 18 Session, 17 Usage, 8 Edit, 9 Save, 2 CLI). The extra FO4Edit comparison and the installed CLI rejection test passed separately. The latter requires exit 1 and no Publish. Negative cases include a nonzero missing local ID, a null, an out-of-range prefix with an otherwise present local ID, and preservation of the old generation. The first failure now includes the specific retained resolution reason or the expected namespace and local ID. Only displayed diagnostics inspect the retained field context. Neither the strict keys nor links, winner, validation or publication rules changed.

After offline builds and tests exited, checked for active Cargo, rustc, linker, MSBuild, FO4Edit and loader processes. An initial busy guard stopped before any CLI work. The subsequent check was clear. No concurrent compiler was terminated. The sequence ran the existing binaries with the README dev profile, English tables, original base and DLC, and a verified single-link copy of the Vortex mod. Input hashes were checked again after all runs.

| Run | Exit | Forms | Partial FLST | NativeOnly | Inactive | Blocked / diagnostics | Total ms | Sampled peak working set B |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Prefix | 0 | 5578 | 0 | 5578 | 0 | 0 / 0 | 50 | shorter than sampling period |
| Base | 1 | 1549276 | 273 | 1549002 | 0 | 1 / 9 | 12026 | 2924306432 |
| Four | 1 | 2169344 | 929 | 2167900 | 513 | 2 / 173 | 30675 | 4323999744 |
| Four, installed test | 1 | 2169344 | 929 | 2167900 | 513 | 2 / 173 | 28860 | unmeasured |

All 495042383 input bytes, 2171203 records, 137793 groups, 2171199 versions, 935 parsed bodies, 2170268 opaque records, zero unkeyed, 36908 links, 9 tables and 156658 entries. Cumulative ms for the first four-file run were 270 after framing, 318 entering PrepareStore, 27910 exiting it, 27937 after Strings, 28388 after Links, 28735 entering Validate, 29163 at validation results. The strict failure reached the caller at 30675 ms after candidate teardown. These are individual CLI observations. No CK E2E or controlled speed comparison.

Optimization candidates for later review after UI and native E2E. PrepareStore accounted for 27592 ms in this run. Measure allocation and indexing of wholly opaque summaries separately from decode before changing ownership. Framing including snapshots consumed 270 ms. Fusing a repeated walk could save at most a fraction of that interval and would need to preserve preflight diagnostics and counters. Reuse the duplicate master plan only with identical source identity, order, policy and lifetime. Keep field diagnostics at phase boundaries. Do not infer general speed from the difference between runs.

Shared Codex limits measured at local 14:26 +05 on 2026-12-27 showed 51% remaining over 5 hours and 77% over one week. No per-task attribution. Ignored `target` held 725118653 bytes including 531682636 in `target/flst-evidence` and the three *-flst output/error pairs. No dump or game file added to Git.
