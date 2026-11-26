# Installs or upgrades Pernix from manifest.txt beside this script (foreground only, same contract as pernix-bootstrap).
# -PathOnly: add the bin dir to the User Path when missing (Windows only).
param([switch]$PathOnly)

Set-StrictMode -Version 2
$ProgressPreference = 'SilentlyContinue'
$onWindows = -not (Test-Path variable:IsWindows) -or $IsWindows
$state = $null
$stage = $null
$locked = $false

function Say([string]$m) { [Console]::Out.WriteLine("pernix: $m") }
function Fail([string]$m) { Say $m; exit 1 }

$limit = 300
$d = "$env:PERNIX_BOOTSTRAP_DEADLINE_S"
if ($d -match '^[0-9]{1,9}$' -and [int]$d -gt 0 -and [int]$d -lt 300) { $limit = [int]$d }
$clock = [Diagnostics.Stopwatch]::StartNew()
function Left { [int][Math]::Floor($limit - $clock.Elapsed.TotalSeconds) }
function GaveUp([string]$step) { Fail "gave up after $limit s ($step); nothing installed" }

# Runs a binary with at most the remaining time; returns exit code and first output line.
function Bounded([string]$step, [string]$exe, [string[]]$argv) {
  $n = Left
  if ($n -le 0) { GaveUp $step }
  $psi = New-Object Diagnostics.ProcessStartInfo
  $psi.FileName = $exe
  $psi.Arguments = ($argv | ForEach-Object { '"' + $_ + '"' }) -join ' '
  $psi.UseShellExecute = $false
  $psi.CreateNoWindow = $true
  $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $p = [Diagnostics.Process]::Start($psi)
  $p.StandardInput.Close()
  $o = $p.StandardOutput.ReadToEndAsync()
  $e = $p.StandardError.ReadToEndAsync()
  if (-not $p.WaitForExit($n * 1000)) {
    try { $p.Kill() } catch { }
    GaveUp $step
  }
  $p.WaitForExit()
  $first = @(($o.Result + $e.Result) -split "`r?`n")[0]
  @{ rc = $p.ExitCode; first = $first }
}

function IsVer([string]$v) { $v -cmatch '^[0-9]+\.[0-9]+\.[0-9]+$' }
function VCmp([string]$a, [string]$b) {
  $x = $a.Split('.'); $y = $b.Split('.')
  for ($i = 0; $i -lt 3; $i++) {
    if ([decimal]$x[$i] -lt [decimal]$y[$i]) { return 'lt' }
    if ([decimal]$x[$i] -gt [decimal]$y[$i]) { return 'gt' }
  }
  'eq'
}

function BinDir {
  if (-not $env:USERPROFILE) { Fail 'USERPROFILE is not set; nothing installed' }
  $local = if ($env:LOCALAPPDATA) { $env:LOCALAPPDATA } else { Join-Path $env:USERPROFILE 'AppData/Local' }
  Join-Path (Join-Path $local 'Pernix') 'bin'
}

function AddPath([string]$dir) {
  $cur = [Environment]::GetEnvironmentVariable('Path', 'User')
  if ($null -eq $cur) { $cur = '' }
  $have = @($cur -split ';' | ForEach-Object { $_.TrimEnd('\') })
  if ($have -contains $dir.TrimEnd('\')) { return }
  $new = (@($cur.TrimEnd(';'), $dir) | Where-Object { $_ -ne '' }) -join ';'
  [Environment]::SetEnvironmentVariable('Path', $new, 'User')
}

try {
  if ($PathOnly) {
    if ($onWindows) { AddPath (BinDir) }
    exit 0
  }

  $arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { "$env:PROCESSOR_ARCHITECTURE" }
  $target = switch -CaseSensitive ($arch) {
    'AMD64' { 'x86_64-pc-windows-msvc' }
    'ARM64' { 'aarch64-pc-windows-msvc' }
    default { $null }
  }
  if (-not $target) { Fail "unsupported platform Windows/$arch" }
  $bin = BinDir
  $data = Join-Path $env:USERPROFILE '.pernix'

  $mf = Join-Path $PSScriptRoot 'manifest.txt'
  try { $lines = @([IO.File]::ReadAllLines($mf)) } catch { Fail "cannot read manifest $mf; nothing installed" }
  $format = ''; $version = ''; $assets = 0; $bad = ''
  $want = @{}
  foreach ($line in $lines) {
    $f = @($line.Trim() -split '\s+') + @('', '', '', '', '', '')
    switch -CaseSensitive ($f[0]) {
      '' { }
      'format' { $format = $f[1] }
      'version' { $version = $f[1] }
      'asset' {
        $assets++
        if ($f[1] -ceq $target -and ($f[2] -ceq 'pernix' -or $f[2] -ceq 'pernixd')) {
          $want[$f[2]] = @{ file = $f[3]; sum = $f[4]; url = $f[5] }
        }
      }
      default { $bad = "unknown line '$($f[0])'" }
    }
  }
  if (-not $bad -and $format -cne '1') { $bad = "format '$format'" }
  if (-not $bad -and -not (IsVer $version)) { $bad = "version '$version'" }
  if ($bad) { Fail "bad manifest $mf ($bad); nothing installed" }
  if ($assets -eq 0) { exit 0 }
  foreach ($x in 'pernix', 'pernixd') {
    $w = $want[$x]
    if (-not $w -or $w.sum -cnotmatch '^[0-9a-f]{64}$' -or -not $w.url) {
      Fail "manifest has no checksum for $target $x; nothing installed"
    }
  }

  $state = Join-Path $data 'bootstrap'
  try { New-Item -ItemType Directory -Force -Path $state -ErrorAction Stop | Out-Null }
  catch { $state = $null; Fail "cannot create $data/bootstrap; nothing installed" }
  $old = (Get-Date).AddMinutes(-10)
  Get-ChildItem -LiteralPath $state -Force -ErrorAction SilentlyContinue |
    Where-Object { ($_.Name -like 'stage.*' -or $_.Name -eq 'lock') -and $_.LastWriteTime -lt $old } |
    ForEach-Object { Remove-Item -LiteralPath $_.FullName -Recurse -Force -ErrorAction SilentlyContinue }
  $lock = Join-Path $state 'lock'

  $pernixd = Join-Path $bin 'pernixd.exe'
  if (Test-Path -LiteralPath $pernixd -PathType Leaf) {
    $first = ''
    try { $first = (Bounded probe $pernixd @('--version')).first } catch { }
    $have = if ($first -clike 'pernixd *') { $first.Substring(8) } else { '' }
    if (-not (IsVer $have)) {
      $shown = if ($first) { $first } else { 'no output' }
      Fail "cannot read installed version ($shown); nothing changed"
    }
    switch (VCmp $have $version) {
      'gt' { exit 0 }
      'eq' { if (Test-Path -LiteralPath (Join-Path $data 'service.json') -PathType Leaf) { exit 0 } }
    }
  }
  if (Test-Path -LiteralPath $lock) { exit 0 }

  try { New-Item -ItemType Directory -Path $lock -ErrorAction Stop | Out-Null } catch { exit 0 }
  $locked = $true
  foreach ($x in 'pernix', 'pernixd') {
    $u = $want[$x].url
    if ($u -cnotmatch '^https://' -and $u -cnotmatch '^http://127\.0\.0\.1:[0-9]+/') {
      Fail "refusing URL $u (https only); nothing installed"
    }
  }
  [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor 3072
  $stage = Join-Path $state "stage.$PID"
  try { New-Item -ItemType Directory -Path $stage -ErrorAction Stop | Out-Null }
  catch { $s = $stage; $stage = $null; Fail "cannot create $s; nothing installed" }

  foreach ($x in 'pernix', 'pernixd') {
    $w = $want[$x]
    $out = Join-Path $stage "$x.exe"
    $n = Left
    if ($n -le 0) { GaveUp download }
    if ($n -gt 120) { $n = 120 }
    try {
      Invoke-WebRequest -UseBasicParsing -Uri $w.url -OutFile $out -TimeoutSec $n -MaximumRedirection 5 -ErrorAction Stop
    } catch {
      if ((Left) -le 0) { GaveUp download }
      $cause = @("$($_.Exception.Message)" -split "`r?`n")[0]
      Fail "download failed for $($w.file) ($cause); nothing installed"
    }
    try { $got = (Get-FileHash -LiteralPath $out -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() }
    catch { Fail "cannot hash $($w.file); nothing installed" }
    if ($got -cne $w.sum) { Fail "checksum mismatch for $($w.file): expected $($w.sum), got $got; nothing installed" }
  }
  if (-not $onWindows) { & chmod 0755 (Join-Path $stage 'pernix.exe') (Join-Path $stage 'pernixd.exe') }

  if ((Left) -lt 60) { GaveUp install }
  $r = Bounded install (Join-Path $stage 'pernix.exe') @('daemon', 'install', '--from', $stage)
  if ($r.rc -eq 75) { exit 0 }
  if ($r.rc -ne 0) { Fail "install failed (exit $($r.rc)): $($r.first)" }
  Remove-Item -LiteralPath (Join-Path $state 'last.txt') -Force -ErrorAction SilentlyContinue

  if ($onWindows) { AddPath $bin }
  Say "installed $version"
  exit 0
} finally {
  if ($stage) { Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue }
  if ($locked) { Remove-Item -LiteralPath $lock -Force -ErrorAction SilentlyContinue }
}
