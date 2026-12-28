# Files that are broken, empty, in another encoding, locked or cut short: the
# app starts, says so, and never writes over what the user has.
. (Join-Path $PSScriptRoot 'common.ps1')

New-Item -ItemType Directory -Force $cfgDir | Out-Null
$data = Join-Path $env:LOCALAPPDATA 'Keywright'
$vault = Join-Path $data 'clipboard.vault'
$mine = "[general]`nwelcome_done = true`noffer_install = false`nlanguage = `"en`"`ncheck_updates = false`n[windows]`nzones = `"thirds`"`n"
Set-Content $settings $mine
function Start-App { $script:p = Start-Process $exe '--background' -PassThru; if (-not (Up)) { throw 'the app did not start' } }
function Quit { [void](T 'quit'); if (-not $p.WaitForExit(15000)) { $fails.Add('the app did not quit'); $p.Kill() } }
function Status { (T 'status').out }
function Log { Get-Content $logFile -Raw -ErrorAction SilentlyContinue }
function Say($ok, $what) { if ($ok) { "ok: $what" } else { $fails.Add($what); "FAILED: $what" } }

# --- a mistake typed in the settings while the app was closed ---
Start-App; Say ((Status) -notmatch 'config error') 'good settings are accepted'; Quit
$bad = $mine -replace 'zones = "thirds"', 'zones = '
Set-Content $settings $bad -NoNewline
Start-App
Say ((Status) -match 'config error') 'the mistake is reported at start'
Say ((Get-Content $settings -Raw) -eq $bad) 'the file with the mistake is left as it is'
Say ((Get-Content (Join-Path $cfgDir 'settings.broken.toml') -Raw) -eq $bad) 'a copy of it is kept'
Quit
Say ((Get-Content $settings -Raw) -eq $bad) 'quitting leaves it as it is too'
Start-App
# Something changed from the app: what was good before is still there.
[void](T 'run','look.style:paper'); Start-Sleep 2
$now = Get-Content $settings -Raw
Say ($now -match 'zones = "thirds"' -and $now -match 'background = "paper"') 'the last good settings go on'
Quit

# --- empty, and full of zeros, as after a power cut ---
foreach ($k in 'empty', 'zeros') {
  if ($k -eq 'empty') { [IO.File]::WriteAllBytes($settings, @()) } else { [IO.File]::WriteAllBytes($settings, (New-Object byte[] 900)) }
  Start-App; Say ((Status) -notmatch 'config error') "a file left $k is no mistake of the user"
  Say ((Get-Content $settings -Raw) -match 'zones = "thirds"') "settings survive a file left $k"
  Quit
}

# --- saved by Notepad as Unicode, and with a mark at the start ---
foreach ($enc in 'Unicode', 'utf8BOM') {
  Set-Content $settings $mine -Encoding $enc
  Start-App; Say ((Status) -notmatch 'config error') "settings saved as $enc are read"; Quit
}
Set-Content $settings $mine

# --- what earlier versions wrote ---
$snips = Join-Path $cfgDir 'snippets.toml'
foreach ($old in Get-ChildItem (Join-Path $PSScriptRoot '../../crates/keywright-core/tests/old') -Directory) {
  Remove-Item (Join-Path $cfgDir '*.good.*'), (Join-Path $cfgDir '*.broken.*') -ErrorAction SilentlyContinue
  Copy-Item (Join-Path $old 'settings.toml') $settings -Force; Copy-Item (Join-Path $old 'snippets.toml') $snips -Force
  Start-App; $s = Status
  # Any change makes the app write the file in its own way.
  [void](T 'run','look.style:paper'); Start-Sleep 2; Quit
  $now = Get-Content $settings -Raw
  Say ($s -notmatch 'config error' -and $now -match 'background = "paper"' -and $now -match 'hyper_key = "f13"' -and $now -match 'notepad.exe' -and $now -match 'max_items = 77') "files of $($old.Name) go on"
}
Remove-Item $snips, (Join-Path $cfgDir '*.good.*') -ErrorAction SilentlyContinue
Set-Content $settings $mine

# --- the history: damaged, then a key of another PC ---
Start-App; foreach ($k in 1..3) { Set-Clipboard "kept text $k"; Start-Sleep -Milliseconds 400 }; Start-Sleep 2; Quit
Say (Test-Path $vault) 'the history is on disk'
$b = [IO.File]::ReadAllBytes($vault); $b[60] = $b[60] -bxor 0xFF; [IO.File]::WriteAllBytes($vault, $b)
Start-App; Set-Clipboard 'after the damage'; Start-Sleep 3
$aside = Get-ChildItem $data -Filter 'clipboard.damaged*'
Say ($aside -and [Linq.Enumerable]::SequenceEqual([byte[]][IO.File]::ReadAllBytes($aside[0].FullName), [byte[]]$b)) 'the damaged history was set aside whole'
Say ((Log) -match 'vault: ') 'the log tells about it'
Quit
$key = Join-Path $data 'vault.key'; $vb = [IO.File]::ReadAllBytes($vault)
[IO.File]::WriteAllBytes($key, [byte[]](1..200))
$env:KEYWRIGHT_TEST_NET = '1'
Start-App; Set-Clipboard 'cannot be kept'; Start-Sleep 3
Say ([Linq.Enumerable]::SequenceEqual([byte[]][IO.File]::ReadAllBytes($vault), [byte[]]$vb)) 'without the key the history is not touched'
Say ((Get-Item $key).Length -eq 200) 'the key is not replaced by itself'
[void](T 'run','settings.page:home'); Start-Sleep 3; Shot '01-no-key'
Press $setTitle 'Begin new files'; Set-Clipboard 'kept again'; Start-Sleep 3; Shot '02-new-files'
Say (-not [Linq.Enumerable]::SequenceEqual([byte[]][IO.File]::ReadAllBytes($vault), [byte[]]$vb)) 'new files begin when asked'
Say (@(Get-ChildItem $data -Filter 'vault.damaged*').Count -gt 0 -and @(Get-ChildItem $data -Filter 'clipboard.damaged*').Count -gt 1) 'the old key and history are kept'
Quit

# --- settings.toml held by another program for a moment ---
Start-App
$h = [IO.File]::Open($settings, 'Open', 'ReadWrite', 'None')
[void](T 'run','look.style:paper'); Start-Sleep 1; $h.Close()
Say ((T 'status').code -eq 0) 'a locked file does not stop the app'
[void](T 'run','look.toggle_mode'); Start-Sleep 2
Say ((Get-Content $settings -Raw) -match 'background = "paper"') 'what could not be written then is written later'

# --- someone who opens the pipe and says nothing ---
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$quiet = @(1..3 | ForEach-Object { $c = New-Object IO.Pipes.NamedPipeClientStream '.', "keywright-$sid", 'InOut'; $c.Connect(3000); $c })
$sw = [Diagnostics.Stopwatch]::StartNew(); $r = T 'status'
"status with three silent clients: exit $($r.code) in $($sw.ElapsedMilliseconds) ms"
Say ($r.code -eq 0 -and $sw.ElapsedMilliseconds -lt 3000) 'silent clients do not block the others'
$quiet | ForEach-Object { $_.Dispose() }

# --- killed in the middle of writing, again and again ---
$rnd = New-Object Random 7
foreach ($k in 1..10) {
  foreach ($j in 1..4) { Set-Clipboard "round $k text $j"; [void](T 'run','look.toggle_mode') }
  Start-Sleep -Milliseconds $rnd.Next(0, 900)
  $p.Kill(); [void]$p.WaitForExit(5000); Clear-Content $logFile
  Start-App
  if ((Status) -match 'config error') { $fails.Add("round ${k}: settings broken after a kill") }
  if ((Log) -match 'vault: ') { $fails.Add("round ${k}: a vault was broken after a kill") }
}
Say ((Get-Content $settings -Raw) -match 'zones = "thirds"') 'settings are whole after ten kills'
Quit
if (Test-Path (Join-Path $data 'crash-report.txt')) { Get-Content (Join-Path $data 'crash-report.txt') }
Done
