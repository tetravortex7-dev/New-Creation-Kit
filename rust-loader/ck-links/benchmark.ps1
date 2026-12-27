param([int]$Forms=30000,[int]$Pairs=6,[switch]$AllThree,[switch]$Final)
$ErrorActionPreference='Stop'
Set-Location -LiteralPath $PSScriptRoot
$baseline=(git show 0b4acbf444384760e64266036eb826b3acb07533:rust-loader/ck-links/src/lib.rs) -join "`n"
if($LASTEXITCODE -ne 0){throw 'baseline unavailable'}
$dest=Join-Path $PSScriptRoot 'examples\links_bench_generated'
if(Test-Path -LiteralPath $dest){throw 'benchmark workspace already exists'}
New-Item -ItemType Directory -Path $dest | Out-Null
function Substitute($s,$a,$b){if(!$s.Contains($a)){throw ('Missing baseline match: '+$a)}; $s.Replace($a,$b)}
try {
[IO.File]::WriteAllText((Join-Path $dest 'baseline.rs'),$baseline)
function dense($s){
$a=@'
sources: HashMap<FormHandle, SourceLinks>,
'@
$b=@'
sources: Rows,
'@
$s=Substitute $s $a $b
$a=@'
sources: HashMap::with_capacity(forms.len()),
'@
$b=@'
sources: Rows::new(forms),
'@
$s=Substitute $s $a $b
$a=@'
graph.sources[&form]
'@
$b=@'
graph.sources.get(form)
'@
$s=Substitute $s $a $b
$a=@'
graph.sources.get_mut(&form).unwrap()
'@
$b=@'
graph.sources.get_mut(form)
'@
$s=Substitute $s $a $b
$a=@'
&self.sources[&handle]
'@
$b=@'
self.sources.get(handle)
'@
$s=Substitute $s $a $b
$a=@'
self.sources[&handle].winner
'@
$b=@'
self.sources.get(handle).winner
'@
$s=Substitute $s $a $b
$a=@'
pub struct LinkGraph<'a> {
'@
$b=@'
enum Rows {
    Dense(Vec<Option<SourceLinks>>),
    Sparse(HashMap<FormHandle, SourceLinks>),
}

impl Rows {
    fn new(forms: &[FormHandle]) -> Self {
        if forms.iter().all(|h| (h.slot_index() as usize) < forms.len()) {
            Self::Dense((0..forms.len()).map(|_| None).collect())
        } else {
            Self::Sparse(HashMap::with_capacity(forms.len()))
        }
    }

    fn insert(&mut self, h: FormHandle, row: SourceLinks) {
        match self {
            Self::Dense(rows) => {
                assert!(rows[h.slot_index() as usize].replace(row).is_none());
            }
            Self::Sparse(rows) => { rows.insert(h,row); }
        }
    }

    fn get(&self, h: FormHandle) -> &SourceLinks {
        match self {
            Self::Dense(rows) => rows[h.slot_index() as usize].as_ref().unwrap(),
            Self::Sparse(rows) => &rows[&h],
        }
    }

    fn get_mut(&mut self, h: FormHandle) -> &mut SourceLinks {
        match self {
            Self::Dense(rows) => rows[h.slot_index() as usize].as_mut().unwrap(),
            Self::Sparse(rows) => rows.get_mut(&h).unwrap(),
        }
    }
}

pub struct LinkGraph<'a> {
'@
$s=Substitute $s $a $b
$s
}
function reserve($s){
$a=@'
let mut opaque_fields = Vec::new();
'@
$b=@'
let (refs, opaque) = match version.parse_state {
            VersionParseState::Parsed { form_ref_count, opaque_field_count, .. } => (form_ref_count as usize, opaque_field_count as usize),
            _ => return Err(LinkError::InvalidSource(version.handle)),
        };
        if refs == 0 && opaque == 0 {
            return Ok(Coverage::Parsed {schema: *schema_coverage, opaque_fields: Vec::new()});
        }
        self.links.reserve(refs);
        let mut opaque_fields = Vec::with_capacity(opaque);
'@
$s=Substitute $s $a $b
$s
}
function session($s){
$a=@'
self.registry.form_handle_by_stable_key(&r.stable_key)
'@
$b=@'
self.registry.form_handle_by_session_key(session).map_err(|_| invalid())?
'@
$s=Substitute $s $a $b
$s
}
foreach($name in @('dense','reserve','session')){[IO.File]::WriteAllText((Join-Path $dest ($name+'.rs')), (& $name $baseline))}
[IO.File]::WriteAllText((Join-Path $dest 'combined.rs'), $(if($AllThree){session (reserve (dense $baseline))}else{session (dense $baseline)}))
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'benchmark.rs.txt') -Destination (Join-Path $dest 'main.rs')
$env:LINKS_FORMS="$Forms";$env:LINKS_PAIRS="$Pairs"
$env:LINKS_FINAL=[string][bool]$Final
cargo run --offline --locked --release --example links_bench_generated
if($LASTEXITCODE){throw "benchmark exited $LASTEXITCODE"}
} finally {
if((Resolve-Path -LiteralPath $dest).Path -eq (Join-Path $PSScriptRoot 'examples\links_bench_generated') -and -not (Get-Item -LiteralPath $dest).Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) {Remove-Item -LiteralPath $dest -Recurse -Force}
}
