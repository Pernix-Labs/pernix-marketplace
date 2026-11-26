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
function Cause($err) {
  $x = $err.Exception
  while ($x.InnerException) { $x = $x.InnerException }
  @("$($x.Message)" -split "`r?`n")[0]
}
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
  try { $p = [Diagnostics.Process]::Start($psi) } catch { throw "cannot start ${exe}: $(Cause $_)" }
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

# https, or plain http only to 127.0.0.1 with a port (loopback tests).
function UrlOk([string]$u) { $u -cmatch '^https://' -or $u -cmatch '^http://127\.0\.0\.1:[0-9]+/' }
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

# Reads and writes HKCU\Environment Path raw, so %VAR% entries and REG_EXPAND_SZ survive.
function AddPath([string]$dir) {
  $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
  try {
    $cur = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    $want = $dir.TrimEnd('\')
    foreach ($e in $cur -split ';') {
      if ($e.TrimEnd('\') -eq $want -or [Environment]::ExpandEnvironmentVariables($e).TrimEnd('\') -eq $want) { return }
    }
    $kind = if ($null -ne $key.GetValue('Path')) { $key.GetValueKind('Path') } else { [Microsoft.Win32.RegistryValueKind]::ExpandString }
    $new = (@($cur.TrimEnd(';'), $dir) | Where-Object { $_ -ne '' }) -join ';'
    $key.SetValue('Path', $new, $kind)
  } finally { $key.Close() }
  # Deleting an unset variable broadcasts WM_SETTINGCHANGE so new shells see the Path.
  [Environment]::SetEnvironmentVariable('PERNIX_PATH_REFRESH', $null, 'User')
}

# Waits on a request task until $end (stopwatch ms); aborts the request on timeout.
function Await($req, $task, [double]$end) {
  $ms = [int][Math]::Max(0, $end - $clock.Elapsed.TotalMilliseconds)
  if (-not $task.Wait($ms)) { $req.Abort(); throw 'timed out' }
  $task.Result
}

# Downloads $url to $out within min(120 s, time left): every wait, headers and each body chunk, is bounded.
function Fetch([string]$url, [string]$out) {
  $n = Left
  if ($n -le 0) { GaveUp download }
  if ($n -gt 120) { $n = 120 }
  $end = $clock.Elapsed.TotalMilliseconds + $n * 1000
  $req = [Net.WebRequest]::Create($url)
  $req.Timeout = $n * 1000
  $req.ReadWriteTimeout = $n * 1000
  $req.MaximumAutomaticRedirections = 5
  $resp = $null; $f = $null
  try {
    $resp = Await $req $req.GetResponseAsync() $end
    $u = $resp.ResponseUri.AbsoluteUri
    if (-not (UrlOk $u)) { Fail "refusing URL $u (https only); nothing installed" }
    $s = $resp.GetResponseStream()
    $f = [IO.File]::Create($out)
    $buf = New-Object byte[] 65536
    $total = 0
    while (($k = Await $req $s.ReadAsync($buf, 0, $buf.Length) $end) -gt 0) { $f.Write($buf, 0, $k); $total += $k }
    if ($resp.ContentLength -ge 0 -and $total -ne $resp.ContentLength) {
      throw "connection closed after $total of $($resp.ContentLength) bytes"
    }
  } finally {
    if ($f) { $f.Close() }
    if ($resp) { $resp.Close() }
  }
}

try {
  $ErrorActionPreference = 'Stop'
  if ($PathOnly) {
    if ($onWindows) { try { AddPath (BinDir) } catch { Fail "cannot add the bin dir to the user Path ($(Cause $_))" } }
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
    if (-not (UrlOk $u)) {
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
    try { Fetch $w.url $out } catch {
      if ((Left) -le 0) { GaveUp download }
      Fail "download failed for $($w.file) ($(Cause $_)); nothing installed"
    }
    try { $got = (Get-FileHash -LiteralPath $out -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() }
    catch { Fail "cannot hash $($w.file); nothing installed" }
    if ($got -cne $w.sum) { Fail "checksum mismatch for $($w.file): expected $($w.sum), got $got; nothing installed" }
  }
  if (-not $onWindows) { & chmod 0755 (Join-Path $stage 'pernix.exe') (Join-Path $stage 'pernixd.exe') }

  if ((Left) -lt 60) { GaveUp install }
  try { $r = Bounded install (Join-Path $stage 'pernix.exe') @('daemon', 'install', '--from', $stage) }
  catch { Fail "install failed ($(Cause $_))" }
  if ($r.rc -eq 75) { exit 0 }
  if ($r.rc -ne 0) { Fail "install failed (exit $($r.rc)): $($r.first)" }
  Remove-Item -LiteralPath (Join-Path $state 'last.txt') -Force -ErrorAction SilentlyContinue

  # Same as the sh script: a Path failure does not undo a finished install.
  if ($onWindows) { try { AddPath $bin } catch { } }
  Say "installed $version"
  exit 0
} catch {
  Fail "unexpected error ($(Cause $_)); nothing installed"
} finally {
  if ($stage) { Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue }
  if ($locked) { Remove-Item -LiteralPath $lock -Force -ErrorAction SilentlyContinue }
}
