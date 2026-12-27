param([Parameter(Mandatory=$true)][string]$Source, [switch]$BuildOnly, [string]$Comparison, [string]$Repeat = '1')
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot\..
$base = (git show 401d4f15fb21cbf8de8e5889fe6a39317b52e453:rust-loader/ck-init/src/lib.rs | Out-String).Replace("`r`n", "`n")
if ($LASTEXITCODE -ne 0) { throw 'Baseline unavailable' }
$oldA = '        while self.step()?.is_some() {}'
$newA = "        self.rows.reserve_exact(self.plan.order().len() - self.rows.len());`n" + $oldA
$oldB = '        let mut links = links.iter().filter(|link| link.path.leaf().tag == LNAM);'
$newB = "        let capacity = links.len();`n" + $oldB
$oldBPush = '                slots.push(ListSlot {'
$newBPush = "                if slots.is_empty() { slots.reserve_exact(capacity); }`n" + $oldBPush
if (!$base.Contains($oldA) -or !$base.Contains($oldB) -or !$base.Contains($oldBPush)) { throw 'Baseline markers changed' }
$a = $base.Replace($oldA,$newA)
$b = $base.Replace($oldB,$newB).Replace($oldBPush,$newBPush)
$ab = $b.Replace($oldA,$newA)
$dir = Join-Path (Get-Location) 'examples\bench_init_generated'
if ($BuildOnly) {
    if (Test-Path -LiteralPath $dir) { throw 'Generated benchmark directory already exists' }
    New-Item -ItemType Directory -Path $dir | Out-Null
    try {
        foreach ($v in @('base','a','b','ab')) { Set-Content -LiteralPath (Join-Path $dir "$v.rs") -Value (Get-Variable $v -ValueOnly) -Encoding utf8 }
        Copy-Item -LiteralPath 'bench\driver.rs' -Destination (Join-Path $dir 'main.rs')
        cargo build --locked --offline --release --example bench_init_generated
        if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
    } finally {
        foreach ($v in @('base.rs','a.rs','b.rs','ab.rs','main.rs')) { Remove-Item -LiteralPath (Join-Path $dir $v) -ErrorAction SilentlyContinue }
        Remove-Item -LiteralPath $dir
    }
} else {
    if ((Get-FileHash -LiteralPath $Source -Algorithm SHA256).Hash -ne 'a3fa1e66d75f80f33f864bf471d25b27f48c1cdbb97acb55c4df83b64ccee1d9') { throw 'Unexpected master revision' }
    # Metadata is sampled before the executable starts, not while the timed path runs.
    python -c "import ctypes as c,time; k=c.windll.kernel32; a=(c.c_ulonglong*3)(); b=(c.c_ulonglong*3)(); m=(c.c_ulonglong*8)(); m[0]=64; k.GetSystemTimes(c.byref(a,0),c.byref(a,8),c.byref(a,16)); time.sleep(1); k.GetSystemTimes(c.byref(b,0),c.byref(b,8),c.byref(b,16)); k.GlobalMemoryStatusEx(c.byref(m)); t=(b[1]-a[1])+(b[2]-a[2]); print('cpu_pct=%.2f ram_total_bytes=%d ram_available_bytes=%d'%((1-(b[0]-a[0])/t)*100,m[1],m[2]))"
    Get-Process | Where-Object { $_.ProcessName -match 'cargo|rustc|neon|astra' } | Select-Object ProcessName,Id,CPU,WorkingSet64 | Out-String
    & 'target\release\examples\bench_init_generated.exe' $Source $Comparison $Repeat
    if ($LASTEXITCODE -ne 0) { throw 'Benchmark failed' }
}
