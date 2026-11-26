# R9.7: pernix-bootstrap.ps1 end to end under pwsh (Linux container), loopback server, scratch dirs, stub binaries.
# Plain asserts, no Pester. Stubs are sh scripts named pernix.exe / pernixd.exe, so this needs a unix pwsh.
Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$boot = Join-Path $repo 'src/pernix/bin/pernix-bootstrap.ps1'
$pwsh = (Get-Process -Id $PID).Path
$target = 'x86_64-pc-windows-msvc'
$root = Join-Path ([IO.Path]::GetTempPath()) "pernix-ps1-$PID"
New-Item -ItemType Directory -Path $root | Out-Null
$srv = Join-Path $root 'srv'
New-Item -ItemType Directory -Path $srv | Out-Null
$log = Join-Path $root 'requests.log'

# Loopback HTTP server: GET /<name> serves srv/<name>; srv/<name>.drop sends half the body then closes;
# srv/<name>.stall sends half the body then holds the connection until the .stall file is gone (60 s max).
# srv/<name>.redirect answers 302 to the URL it holds.
$listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
$listener.Start()
$port = $listener.LocalEndpoint.Port
$job = Start-ThreadJob -ArgumentList $listener, $srv, $log -ScriptBlock {
  param($l, $dir, $log)
  while ($true) {
    $c = $l.AcceptTcpClient()
    try {
      $s = $c.GetStream()
      $r = [IO.StreamReader]::new($s, [Text.Encoding]::ASCII, $false, 1024, $true)
      $req = $r.ReadLine()
      while ($true) { $h = $r.ReadLine(); if ([string]::IsNullOrEmpty($h)) { break } }
      $name = ($req -split ' ')[1].TrimStart('/')
      Add-Content -LiteralPath $log -Value $name
      $f = Join-Path $dir $name
      if (Test-Path -LiteralPath "$f.redirect") {
        $to = [IO.File]::ReadAllText("$f.redirect")
        $hd = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 302 Found`r`nLocation: $to`r`nContent-Length: 0`r`nConnection: close`r`n`r`n")
        $s.Write($hd, 0, $hd.Length)
      } elseif (Test-Path -LiteralPath $f -PathType Leaf) {
        $b = [IO.File]::ReadAllBytes($f)
        $n = if (Test-Path -LiteralPath "$f.drop") { [int]($b.Length / 2) } else { $b.Length }
        $hd = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 200 OK`r`nContent-Length: $($b.Length)`r`nConnection: close`r`n`r`n")
        $s.Write($hd, 0, $hd.Length)
        if (Test-Path -LiteralPath "$f.stall") { $n = [int]($b.Length / 2) }
        $s.Write($b, 0, $n)
        $s.Flush()
        for ($i = 0; $i -lt 600 -and (Test-Path -LiteralPath "$f.stall"); $i++) { Start-Sleep -Milliseconds 100 }
      } else {
        $hd = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 404 Not Found`r`nContent-Length: 0`r`nConnection: close`r`n`r`n")
        $s.Write($hd, 0, $hd.Length)
      }
      $s.Flush()
    } finally { $c.Close() }
  }
}

function Check([bool]$ok, [string]$msg) { if (-not $ok) { throw $msg } }
function Requests { if (Test-Path -LiteralPath $log) { @(Get-Content -LiteralPath $log).Count } else { 0 } }
function Sha([string]$p) { (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash.ToLowerInvariant() }

# Serves both stub binaries of version $v; pernix.exe emulates `daemon install --from <stage>` (P8).
function Publish([string]$v) {
  $d = "#!/bin/sh`necho 'pernixd $v'`n"
  $p = @"
#!/bin/sh
echo "`$*" >>"`$STUB_LOG"
[ "`${STUB_EXIT:-0}" = 0 ] || { echo "stub failed" >&2; exit "`$STUB_EXIT"; }
[ "`$1 `$2 `$3" = "daemon install --from" ] || exit 9
mkdir -p "`$LOCALAPPDATA/Pernix/bin" "`$USERPROFILE/.pernix"
cp "`$4/pernix.exe" "`$4/pernixd.exe" "`$LOCALAPPDATA/Pernix/bin/"
echo '{}' >"`$USERPROFILE/.pernix/service.json"
"@
  [IO.File]::WriteAllText((Join-Path $srv "pernix-$v-$target.exe"), $p)
  [IO.File]::WriteAllText((Join-Path $srv "pernixd-$v-$target.exe"), $d)
}

# Writes a fresh plugin dir with the bootstrap and a manifest for $v; $edit adjusts asset lines.
function Plugin([string]$v, [scriptblock]$edit = { param($l) $l }) {
  $dir = Join-Path $root "plugin-$([guid]::NewGuid())"
  New-Item -ItemType Directory -Path $dir | Out-Null
  Copy-Item -LiteralPath $boot -Destination $dir
  $lines = @('format 1', "version $v")
  foreach ($b in 'pernix', 'pernixd') {
    $file = "$b-$v-$target.exe"
    $f = Join-Path $srv $file
    $sum = if (Test-Path -LiteralPath $f) { Sha $f } else { '0' * 64 }
    $lines += "asset $target $b $file $sum http://127.0.0.1:$port/$file"
  }
  $lines = @(& $edit $lines)
  [IO.File]::WriteAllLines((Join-Path $dir 'manifest.txt'), [string[]]$lines)
  Join-Path $dir 'pernix-bootstrap.ps1'
}

function NewHome([string]$name) {
  $h = Join-Path $root $name
  $p = Join-Path $h 'profile'
  $l = Join-Path $h 'local'
  New-Item -ItemType Directory -Path $p, $l | Out-Null
  @{ profile = $p; local = $l; bin = Join-Path $l 'Pernix/bin'; data = Join-Path $p '.pernix'; stub = Join-Path $h 'stub.log' }
}

function Use($h) {
  $env:USERPROFILE = $h.profile
  $env:LOCALAPPDATA = $h.local
  $env:STUB_LOG = $h.stub
}

function Run([string]$ps1, [string[]]$extra = @()) {
  $before = Requests
  $out = (& $pwsh -NoProfile -NonInteractive -File $ps1 @extra 2>&1 | Out-String).Trim()
  @{ rc = $LASTEXITCODE; out = $out; requests = (Requests) - $before }
}

function BinState($h) {
  if (-not (Test-Path -LiteralPath $h.bin)) { return '' }
  (Get-ChildItem -LiteralPath $h.bin | Sort-Object Name | ForEach-Object { "$($_.Name)=$(Sha $_.FullName)" }) -join ';'
}

function Clean($h) {
  $st = Join-Path $h.data 'bootstrap'
  $left = @(Get-ChildItem -LiteralPath $st -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'stage.*' -or $_.Name -eq 'lock' })
  Check ($left.Count -eq 0) "left behind: $(($left | ForEach-Object Name) -join ', ')"
}

$env:PROCESSOR_ARCHITECTURE = 'AMD64'
Remove-Item Env:PROCESSOR_ARCHITEW6432 -ErrorAction SilentlyContinue
Remove-Item Env:PERNIX_BOOTSTRAP_DEADLINE_S -ErrorAction SilentlyContinue
Remove-Item Env:STUB_EXIT -ErrorAction SilentlyContinue
Publish '1.0.0'
Publish '2.0.0'
$h = NewHome 'main'
Use $h
$v1 = Plugin '1.0.0'

$cases = [ordered]@{
  'fresh' = {
    $r = Run $v1
    Check ($r.rc -eq 0) "rc $($r.rc): $($r.out)"
    Check ($r.out -ceq 'pernix: installed 1.0.0') "out: $($r.out)"
    Check ($r.requests -eq 2) "requests $($r.requests)"
    $calls = @(Get-Content -LiteralPath $h.stub)
    Check ($calls.Count -eq 1 -and $calls[0] -clike 'daemon install --from *stage.*') "stub calls: $calls"
    Check ($calls[0] -notlike '*--respect-uninstall*') 'foreground passed --respect-uninstall'
    Check ((& (Join-Path $h.bin 'pernixd.exe') --version) -ceq 'pernixd 1.0.0') 'bin not v1'
    Clean $h
  }
  'idempotent' = {
    $r = Run $v1
    Check ($r.rc -eq 0 -and $r.out -eq '' -and $r.requests -eq 0) "rc $($r.rc) requests $($r.requests): $($r.out)"
    Check (@(Get-Content -LiteralPath $h.stub).Count -eq 1) 'install ran again'
  }
  'upgrade' = {
    $r = Run (Plugin '2.0.0')
    Check ($r.rc -eq 0 -and $r.out -ceq 'pernix: installed 2.0.0' -and $r.requests -eq 2) "rc $($r.rc) requests $($r.requests): $($r.out)"
    Check ((& (Join-Path $h.bin 'pernixd.exe') --version) -ceq 'pernixd 2.0.0') 'bin not v2'
    Clean $h
  }
  'never downgrade' = {
    $was = BinState $h
    $r = Run $v1
    Check ($r.rc -eq 0 -and $r.out -eq '' -and $r.requests -eq 0) "rc $($r.rc) requests $($r.requests): $($r.out)"
    Check ((BinState $h) -ceq $was) 'bin changed'
  }
  'bad checksum' = {
    Publish '3.0.0'
    $was = BinState $h
    $calls = @(Get-Content -LiteralPath $h.stub).Count
    $ps1 = Plugin '3.0.0' { param($l) $l -replace '^(asset \S+ pernixd \S+ )[0-9a-f]{64}', ('$1' + 'a' * 64) }
    $r = Run $ps1
    $file = "pernixd-3.0.0-$target.exe"
    $got = Sha (Join-Path $srv $file)
    Check ($r.rc -eq 1) "rc $($r.rc)"
    Check ($r.out -ceq "pernix: checksum mismatch for ${file}: expected $('a' * 64), got $got; nothing installed") "out: $($r.out)"
    Check (@(Get-Content -LiteralPath $h.stub).Count -eq $calls) 'stub executed'
    Check ((BinState $h) -ceq $was) 'bin changed'
    Clean $h
  }
  'missing checksum' = {
    $was = BinState $h
    foreach ($edit in @(
        { param($l) $l | Where-Object { $_ -notmatch ' pernixd ' } },
        { param($l) $l -replace '^(asset \S+ pernixd \S+ )[0-9a-f]{64}', '$1' },
        { param($l) $l -replace '^(asset \S+ pernixd \S+ )[0-9a-f]', '$1' })) {
      $r = Run (Plugin '3.0.0' $edit)
      Check ($r.rc -eq 1 -and $r.requests -eq 0) "rc $($r.rc) requests $($r.requests)"
      Check ($r.out -ceq "pernix: manifest has no checksum for $target pernixd; nothing installed") "out: $($r.out)"
    }
    Check ((BinState $h) -ceq $was) 'bin changed'
  }
  '404' = {
    $was = BinState $h
    $ps1 = Plugin '3.0.0' { param($l) $l -replace "/pernixd-3.0.0-$target.exe$", '/gone.exe' }
    $r = Run $ps1
    Check ($r.rc -eq 1) "rc $($r.rc)"
    Check ($r.out -clike "pernix: download failed for pernixd-3.0.0-$target.exe (*404*); nothing installed") "out: $($r.out)"
    Check ((BinState $h) -ceq $was) 'bin changed'
    Clean $h
  }
  'drop mid-body' = {
    $was = BinState $h
    $file = "pernixd-3.0.0-$target.exe"
    [IO.File]::WriteAllText((Join-Path $srv "$file.drop"), '')
    try { $r = Run (Plugin '3.0.0') } finally { Remove-Item -LiteralPath (Join-Path $srv "$file.drop") }
    Check ($r.rc -eq 1) "rc $($r.rc)"
    Check ($r.out -clike "pernix: download failed for $file (*); nothing installed") "out: $($r.out)"
    Check ((BinState $h) -ceq $was) 'bin changed'
    Clean $h
  }
  'redirect to http refused' = {
    $was = BinState $h
    $file = "pernixd-3.0.0-$target.exe"
    # Same listener, but not the http://127.0.0.1:<port>/ form the URL rule allows.
    $to = "http://localhost:$port/moved-$file"
    Copy-Item -LiteralPath (Join-Path $srv $file) -Destination (Join-Path $srv "moved-$file")
    [IO.File]::WriteAllText((Join-Path $srv "$file.redirect"), $to)
    try { $r = Run (Plugin '3.0.0') } finally { Remove-Item -LiteralPath (Join-Path $srv "$file.redirect"), (Join-Path $srv "moved-$file") }
    Check ($r.rc -eq 1) "rc $($r.rc): $($r.out)"
    Check ($r.out -ceq "pernix: refusing URL $to (https only); nothing installed") "out: $($r.out)"
    Check ((BinState $h) -ceq $was) 'bin changed'
    Clean $h
  }
  'stalled body hits deadline' = {
    $was = BinState $h
    $file = "pernixd-3.0.0-$target.exe"
    [IO.File]::WriteAllText((Join-Path $srv "$file.stall"), '')
    $env:PERNIX_BOOTSTRAP_DEADLINE_S = '5'
    $t = [Diagnostics.Stopwatch]::StartNew()
    try { $r = Run (Plugin '3.0.0') } finally {
      Remove-Item Env:PERNIX_BOOTSTRAP_DEADLINE_S
      Remove-Item -LiteralPath (Join-Path $srv "$file.stall")
    }
    Check ($t.Elapsed.TotalSeconds -lt 12) "took $($t.Elapsed.TotalSeconds) s"
    Check ($r.rc -eq 1) "rc $($r.rc)"
    Check ($r.out -ceq 'pernix: gave up after 5 s (download); nothing installed') "out: $($r.out)"
    Check ((BinState $h) -ceq $was) 'bin changed'
    Clean $h
  }
  'install start failure' = {
    Publish '4.0.0'
    [IO.File]::WriteAllText((Join-Path $srv "pernix-4.0.0-$target.exe"), "not a program`n")
    $was = BinState $h
    $r = Run (Plugin '4.0.0')
    Check ($r.rc -eq 1) "rc $($r.rc)"
    Check ($r.out -clike 'pernix: install failed (*)' -and $r.out -notmatch '\n') "out: $($r.out)"
    Check ((BinState $h) -ceq $was) 'bin changed'
    Clean $h
  }
  'unsupported' = {
    $env:PROCESSOR_ARCHITECTURE = 'x86'
    try { $r = Run (Plugin '3.0.0') } finally { $env:PROCESSOR_ARCHITECTURE = 'AMD64' }
    Check ($r.rc -eq 1 -and $r.requests -eq 0) "rc $($r.rc) requests $($r.requests)"
    Check ($r.out -ceq 'pernix: unsupported platform Windows/x86') "out: $($r.out)"
  }
  'exit 75' = {
    $h2 = NewHome 'busy'
    $env:STUB_EXIT = '75'
    Use $h2
    try { $r = Run $v1 } finally { Remove-Item Env:STUB_EXIT; Use $h }
    Check ($r.rc -eq 0 -and $r.out -eq '') "rc $($r.rc): $($r.out)"
    Check (@(Get-Content -LiteralPath $h2.stub).Count -eq 1) 'install not called'
    Check ((BinState $h2) -eq '') 'bin written'
    Clean $h2
  }
  'path only skipped off Windows' = {
    $was = [Environment]::GetEnvironmentVariable('Path', 'User')
    $r = Run $v1 @('-PathOnly')
    Check ($r.rc -eq 0 -and $r.out -eq '' -and $r.requests -eq 0) "rc $($r.rc) requests $($r.requests): $($r.out)"
    Check ([Environment]::GetEnvironmentVariable('Path', 'User') -eq $was) 'user Path changed'
  }
}

$failed = 0
try {
  foreach ($k in $cases.Keys) {
    try { & $cases[$k]; Write-Output "ok - $k" }
    catch { $failed++; Write-Output "not ok - ${k}: $($_.Exception.Message)" }
  }
} finally {
  $listener.Stop()
  Remove-Job -Job $job -Force
  Remove-Item -LiteralPath $root -Recurse -Force
}
Write-Output "$($cases.Count - $failed)/$($cases.Count) passed"
exit [int]($failed -gt 0)
