# The app end to end: CLI, tray, modules, every window (with screenshots).
. (Join-Path $PSScriptRoot 'common.ps1')

# --- CLI without the app ---
& $exe print-defaults | Set-Content keys.toml
Expect (T 'check','keys.toml') 0 'check defaults'
Expect (T 'status') 3 'status while not running'
Expect (T 'frobnicate') 2 'unknown verb'

# --- start ---
# Skip the first-run welcome window so "idle" means no window at all.
New-Item -ItemType Directory -Force (Join-Path $env:APPDATA 'Keywright') | Out-Null
Set-Content (Join-Path $env:APPDATA 'Keywright\settings.toml') "[general]`nwelcome_done = true`n"
$t0 = Get-Date
$p = Start-Process $exe -PassThru
$ok = $false
for ($i = 0; $i -lt 40; $i++) { Start-Sleep -Milliseconds 250; if ((T 'status').code -eq 0) { $ok = $true; break } }
if (-not $ok -or $p.HasExited) { throw "tray app did not come up (exited: $($p.HasExited))" }
$line = "### Start to local API ready: {0:N0} ms" -f ((Get-Date) - $t0).TotalMilliseconds; Write-Host $line; $line >> $env:GITHUB_STEP_SUMMARY
Start-Sleep 5
$idle = Mem $p
$line = "### Idle private memory (no window): {0:N1} MB" -f $idle; Write-Host $line; $line >> $env:GITHUB_STEP_SUMMARY
# Idle CPU over 30 s, as Task Manager shows it (share of all logical cores) and of one core.
$p.Refresh(); $c0 = $p.TotalProcessorTime; $w0 = Get-Date; Start-Sleep 30; $p.Refresh()
$cpu = ($p.TotalProcessorTime - $c0).TotalMilliseconds / ((Get-Date) - $w0).TotalMilliseconds * 100
$line = "### Idle CPU over 30 s: {0:N3} % of the machine ({1:N3} % of one core, {2} cores)" -f ($cpu / [Environment]::ProcessorCount), $cpu, [Environment]::ProcessorCount
Write-Host $line; $line >> $env:GITHUB_STEP_SUMMARY

# --- core ---
Expect (T 'pause') 0 'pause'; Start-Sleep 1
$r = T 'status'; Expect $r 0 'status after pause'; if ($r.out -notmatch 'paused') { throw 'pause did not apply' }
Expect (T 'resume') 0 'resume'
Soft (T 'run','no.such_action') 1 'unknown action'
$second = Start-Process $exe -PassThru -Wait
if ($second.ExitCode -ne 0 -or $p.HasExited) { throw 'single instance broken' }

# --- hot reload: keys.toml (advanced mode), settings.toml, snippets.toml ---
$cfgDir = Join-Path $env:APPDATA 'Keywright'
New-Item -ItemType Directory -Force $cfgDir | Out-Null
Set-Content (Join-Path $cfgDir 'settings.toml') "[keyboard]`nadvanced_file = true`n"; Start-Sleep 2
foreach ($f in @(@{n='keys.toml'; bad="schema_version = 1`n[base]`ncaps = 'no_such_key'"; good=(Get-Content keys.toml -Raw)},
                 @{n='settings.toml'; bad="[windows]`nsnap_distance = 'far'"; good="[windows]`nzones = 'thirds'`n"},
                 @{n='snippets.toml'; bad="[[snippet]]`ntrigger = 1"; good="[[snippet]]`ntrigger = ':tz'`nreplace = 'Keywright'`n"})) {
  $path = Join-Path $cfgDir $f.n
  Set-Content $path $f.bad; Start-Sleep 2
  $r = T 'status'; Soft $r 0 "status, broken $($f.n)"; if ($r.out -notmatch 'config error') { $fails.Add("broken $($f.n) not reported") }
  Set-Content $path $f.good; Start-Sleep 2
  $r = T 'status'; Soft $r 0 "status, fixed $($f.n)"; if ($r.out -match 'config error') { $fails.Add("fixed $($f.n) not reloaded") }
}

# --- opening snippets.toml (once froze the PC): an editor opens, the app keeps answering ---
$sw0 = [Diagnostics.Stopwatch]::StartNew()
Soft (T 'run','snippets.open') 0 'open snippets.toml'
# Quick actions that change nothing visible (the others restart
# Explorer, lock the PC or ask for confirmation).
Soft (T 'run','system.flush_dns') 0 'flush DNS'
Soft (T 'run','system.clean_temp') 0 'clean temp'
Soft (T 'run','system.copy_ip') 0 'copy IP'
Soft (T 'run','system.public_ip') 0 'public IP (network may be blocked; must not crash)'; Start-Sleep 3
# Power: battery (CI machines usually have none) and plan switching
# (switched twice to come back when there are only two).
[void](T 'run','power.battery')
$plans0 = (powercfg /getactivescheme) -join ''
[void](T 'run','power.next_plan'); Start-Sleep 1
$plans1 = (powercfg /getactivescheme) -join ''
"power plan: $plans0 -> $plans1"
if ($plans1 -ne $plans0) { [void](powercfg /setactive (($plans0 -split ' ') | Where-Object { $_ -match '^[0-9a-f-]{36}$' })) }
if ($p.HasExited) { throw 'app crashed on power or ghost actions' }
# Start with Windows: the Run value must name this exe, and turning
# it on clears a "Disabled" left in Task Manager.
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$approved = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'
New-Item -Force $approved | Out-Null
New-ItemProperty -Force $approved -Name Keywright -PropertyType Binary -Value ([byte[]](3,0,0,0,0,0,0,0,0,0,0,0)) | Out-Null
Soft (T 'run','autostart.toggle') 0 'autostart on'
$cmd = (Get-ItemProperty $run -ErrorAction SilentlyContinue).Keywright
if ($cmd -ne "`"$exe`" --background") { $fails.Add("autostart value is '$cmd', expected the running exe") }
if ((Get-ItemProperty $approved -ErrorAction SilentlyContinue).Keywright) { $fails.Add('autostart left the Task Manager Disabled flag') }
Soft (T 'run','autostart.toggle') 0 'autostart off'
if ((Get-ItemProperty $run -ErrorAction SilentlyContinue).Keywright) { $fails.Add('autostart value still there after turning it off') }
# Update check: a real HTTPS request through WinHTTP. While the
# repository is private GitHub answers 404; the app must report it,
# not crash.
Soft (T 'run','app.check_updates') 0 'check for updates'; Start-Sleep 5
if ($p.HasExited) { throw 'app crashed checking for updates' }
$editor = $null
for ($k = 0; $k -lt 40 -and -not $editor; $k++) {
  Start-Sleep -Milliseconds 250
  $editor = Get-Process | Where-Object { $_.MainWindowTitle -match 'snippets' } | Select-Object -First 1
}
$ask = Get-Process OpenWith -ErrorAction SilentlyContinue
if ($ask) { Shot '01-open-with-dialog'; $fails.Add('Windows asked which app should open snippets.toml'); $ask | Stop-Process -Force }
$sw1 = [Diagnostics.Stopwatch]::StartNew(); $r = T 'status'; $answer = $sw1.ElapsedMilliseconds
"snippets.toml opened in: $(if ($editor) { $editor.ProcessName } else { 'nothing found' }); status answered in $answer ms"
if ($r.code -ne 0 -or $answer -gt 2000) { $fails.Add("app stopped answering after opening snippets.toml ($answer ms)") }
if (-not $editor) { $fails.Add('no editor window showed snippets.toml') } else { Shot '01-snippets-editor'; Stop-Process -Id $editor.Id -Force }
if ($p.HasExited) { throw 'app crashed opening snippets.toml' }

# --- clipboard history: stored, and encrypted at rest ---
$secret = 'keywright-smoke-' + [guid]::NewGuid()
Set-Clipboard $secret; Start-Sleep 2
$vault = Join-Path $env:LOCALAPPDATA 'Keywright\clipboard.vault'
if (-not (Test-Path $vault)) { $fails.Add('clipboard.vault not written') }
else {
  $raw = [System.IO.File]::ReadAllBytes($vault)
  $txt = [System.Text.Encoding]::UTF8.GetString($raw) + [System.Text.Encoding]::Unicode.GetString($raw)
  if ($txt.Contains($secret)) { $fails.Add('clipboard vault holds plain text!') } else { 'clipboard vault: encrypted (secret not found in bytes)' }
}
# An image (like a screenshot) must reach the history as an encrypted PNG blob.
$blobs = Join-Path $env:LOCALAPPDATA 'Keywright\blobs'
$before = @(Get-ChildItem $blobs -Filter *.vault -ErrorAction SilentlyContinue).Count
$img = New-Object System.Drawing.Bitmap 320, 200
$gi = [System.Drawing.Graphics]::FromImage($img); $gi.Clear([System.Drawing.Color]::FromArgb(255, 200, 116, 42)); $gi.FillEllipse([System.Drawing.Brushes]::White, 60, 40, 200, 120); $gi.Dispose()
[System.Windows.Forms.Clipboard]::SetImage($img); $img.Dispose(); Start-Sleep 3
$after = @(Get-ChildItem $blobs -Filter *.vault -ErrorAction SilentlyContinue).Count
"image blobs: $before -> $after"
if ($after -le $before) { $fails.Add('image copied to the clipboard did not reach the history') }

# --- window actions on Notepad ---
$winsBefore = [W]::Visible([uint32]$p.Id)  # settings is open (the second launch showed it)
$n = Start-Process notepad -PassThru; Start-Sleep 3; $n.Refresh()
$h = $n.MainWindowHandle
if ($h -eq [IntPtr]::Zero) { $fails.Add('notepad has no window') } else {
  [void][W]::SetForegroundWindow($h); Start-Sleep 1
  $scr = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  # Zones are thirds: two moves left always reach the left edge.
  Soft (T 'run','window.zone_left') 0 'zone left'; Start-Sleep 1
  Soft (T 'run','window.zone_left') 0 'zone left again'; Start-Sleep 1
  $rc = New-Object W+RECT; [void][W]::GetWindowRect($h, [ref]$rc)
  "notepad after zone_left: $($rc.Left),$($rc.Top) $($rc.Right - $rc.Left)x$($rc.Bottom - $rc.Top) (work area $($scr.Width)x$($scr.Height))"
  if ($rc.Left -gt $scr.Left + 20 -or ($rc.Right - $rc.Left) -gt ($scr.Width * 0.7)) { $fails.Add('zone_left did not place notepad on the left') }
  Soft (T 'run','window.zone_right') 0 'zone right'; Start-Sleep 1
  [void][W]::GetWindowRect($h, [ref]$rc)
  "notepad after zone_right: $($rc.Left),$($rc.Top)"
  if ($rc.Left -lt $scr.Left + $scr.Width * 0.2) { $fails.Add('zone_right did not move notepad right') }
  Soft (T 'run','window.toggle_topmost') 0 'topmost on'
  $ex = [W]::GetWindowLong($h, -20); if (($ex -band 8) -eq 0) { $fails.Add('topmost not set') }
  Soft (T 'run','window.toggle_topmost') 0 'topmost off'
  # Ghost: layered (0x80000) + transparent to clicks (0x20) + topmost (8), then back.
  [void][W]::SetForegroundWindow($h); Start-Sleep -Milliseconds 300
  Soft (T 'run','window.ghost') 0 'ghost on'; Start-Sleep 1
  $ex = [W]::GetWindowLong($h, -20)
  if (($ex -band 0x80028) -ne 0x80028) { $fails.Add(("ghost style not set: 0x{0:x}" -f $ex)) }
  Shot '01-notepad-ghost'
  Soft (T 'run','window.unghost_all') 0 'ghost off'; Start-Sleep 1
  $ex = [W]::GetWindowLong($h, -20)
  if (($ex -band 0x28) -ne 0) { $fails.Add(("ghost style left behind: 0x{0:x}" -f $ex)) }
  Shot '01-notepad-zones'
  # Audio actions must not fail or hang with Notepad (silent) in front;
  # the runner may have no audio device at all.
  [void][W]::SetForegroundWindow($h); Start-Sleep -Milliseconds 300
  foreach ($a in 'audio.app_up','audio.app_mute','audio.solo','audio.solo','media.play_pause') {
    Soft (T 'run',$a) 0 $a
  }
  # With fewer than two microphones this is a polite refusal (exit 1).
  $r = T 'run','audio.next_input'; "> audio.next_input -> exit $($r.code)`n$($r.out)"
  if ($r.code -ne 0 -and $r.out -notmatch 'microphone') { $fails.Add("audio.next_input: exit $($r.code) $($r.out)") }
}

# --- saved desk: windows go back, and a closed app opens again ---
if ($h -ne [IntPtr]::Zero) {
  $rc = New-Object W+RECT
  [void][W]::MoveWindow($h, 60, 60, 640, 420, $true); Start-Sleep 1
  Soft (T 'run','desk.save') 0 'save the desk'; Start-Sleep 3
  [void][W]::MoveWindow($h, 260, 200, 500, 300, $true); Start-Sleep 1
  Soft (T 'run','desk.restore') 0 'restore the desk'; Start-Sleep 4
  [void][W]::GetWindowRect($h, [ref]$rc)
  "notepad after desk.restore: $($rc.Left),$($rc.Top) $($rc.Right - $rc.Left)x$($rc.Bottom - $rc.Top)"
  if ([Math]::Abs($rc.Left - 60) -gt 12 -or [Math]::Abs($rc.Top - 60) -gt 12 -or [Math]::Abs($rc.Right - $rc.Left - 640) -gt 12) { $fails.Add('desk.restore did not put notepad back') }
  Stop-Process -Id $n.Id -Force; Start-Sleep 1
  Soft (T 'run','desk.restore') 0 'restore with the app closed'
  $n = $null
  for ($k = 0; $k -lt 40 -and -not $n; $k++) { Start-Sleep -Milliseconds 500; $n = Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero } | Select-Object -First 1 }
  Start-Sleep 3; Shot '01-desk-restored'
  if (-not $n) { $fails.Add('desk.restore did not open notepad again'); $n = Start-Process notepad -PassThru; Start-Sleep 3; $n.Refresh() }
  $h = $n.MainWindowHandle
  [void][W]::GetWindowRect($h, [ref]$rc)
  "notepad opened by desk.restore: $($rc.Left),$($rc.Top) $($rc.Right - $rc.Left)x$($rc.Bottom - $rc.Top)"
  if ([Math]::Abs($rc.Left - 60) -gt 12 -or [Math]::Abs($rc.Right - $rc.Left - 640) -gt 12) { $fails.Add('desk.restore did not place the reopened notepad') }
  Get-Content (Join-Path $env:LOCALAPPDATA 'Keywright\keywright.log') -Tail 12 | Where-Object { $_ -match 'desk' }
  # Only what was saved may be opened.
  $edge = Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object CommandLine -notmatch '--type=' | Select-Object -First 1
  if ($edge) { "msedge is running: $($edge.CommandLine) | started by: $((Get-Process -Id $edge.ParentProcessId -ErrorAction SilentlyContinue).ProcessName) at $($edge.CreationDate)" }
  Get-Process | Where-Object MainWindowTitle | ForEach-Object { "  window: $($_.ProcessName) '$($_.MainWindowTitle)'" }
  $dv = Join-Path $env:LOCALAPPDATA 'Keywright\desks.vault'
  if (-not (Test-Path $dv)) { $fails.Add('desks.vault not written') }

  # --- paste in sequence: two copies, pasted in order into Notepad ---
  Soft (T 'run','queue.toggle') 0 'start a sequence'
  Set-Clipboard 'Alpha 111'; Start-Sleep 1; Set-Clipboard 'Bravo 222'; Start-Sleep 1
  [void][W]::SetForegroundWindow($h); Start-Sleep 1; Shot '01-sequence-pill'
  Soft (T 'run','queue.paste_next') 0 'paste first'; Start-Sleep 1
  [System.Windows.Forms.SendKeys]::SendWait('{ENTER}'); Start-Sleep -Milliseconds 300
  Soft (T 'run','queue.paste_next') 0 'paste second'; Start-Sleep 1
  Shot '01-sequence-pasted'
  Set-Clipboard 'nothing copied'; Start-Sleep 1
  foreach ($c in '^(a)','^(c)') { [System.Windows.Forms.SendKeys]::SendWait($c); Start-Sleep -Milliseconds 400 }
  $got = (Get-Clipboard -Raw); "sequence pasted: $($got -replace '\r?\n', ' | ')"
  if ($got -notmatch '(?s)^Alpha 111\s+Bravo 222') { $fails.Add("sequence pasted '$got'") }
  [System.Windows.Forms.SendKeys]::SendWait('{END}'); Start-Sleep -Milliseconds 300

  # --- text from the screen (the runner may lack an OCR language: report only) ---
  [void][W]::GetWindowRect($h, [ref]$rc)
  Set-Clipboard 'nothing read'; Start-Sleep 1
  Soft (T 'run',"screen.copy_text:$($rc.Left + 10),$($rc.Top + 40),500,200") 0 'text from the screen'; Start-Sleep 5
  Shot '01-screen-text'
  "text read from the screen: $((Get-Clipboard -Raw) -replace '\r?\n', ' | ')"
  if ($p.HasExited) { throw 'app crashed reading text from the screen' }
  # The selection screen: opens, and Esc closes it.
  Soft (T 'run','screen.copy_text') 0 'select an area'; Start-Sleep 2; Shot '01-screen-select'
  [System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 1
}

# The on-screen notices from the zone/topmost actions must be gone by now.
Start-Sleep 5
$left = [W]::Visible([uint32]$p.Id)
"visible windows after notices: $left (before: $winsBefore)"
if ($left -gt $winsBefore) { Shot '01-leftover-window'; $fails.Add("$($left - $winsBefore) window(s) stayed on screen after the notices") }

# --- UI: open each window, screenshot, close ---
foreach ($a in @('palette.open','clipboard.open','audio.mixer','everything.search','ring.open','network.open','shelf.toggle','settings.open')) {
  Soft (T 'run',$a) 0 "open $a"; Start-Sleep 2
  Shot ("02-" + $a)
  if ($p.HasExited) { throw "app crashed opening $a" }
}
# The connection check runs in the network window; at most 10 s.
Soft (T 'run','network.check') 0 'check the connection'; Start-Sleep 11; Shot '02-network-check'
$withUi = Mem $p
$line = "### Private memory with all windows open: {0:N1} MB" -f $withUi; Write-Host $line; $line >> $env:GITHUB_STEP_SUMMARY
[void](T 'run','popup.close'); [void](T 'run','shelf.toggle')
Start-Sleep 3
$closed = Mem $p
$line = "### Private memory after closing them: {0:N1} MB" -f $closed; Write-Host $line; $line >> $env:GITHUB_STEP_SUMMARY

# --- popup latency: command sent -> popup window visible (upper bound: includes starting the CLI process) ---
foreach ($a in @('palette.open','clipboard.open')) {
  $times = @()
  for ($k = 0; $k -lt 5; $k++) {
    [void](T 'run','popup.close'); Start-Sleep 1
    $base = [W]::Visible([uint32]$p.Id)
    $sw = [Diagnostics.Stopwatch]::StartNew()
    [void](T 'run',$a)
    while ([W]::Visible([uint32]$p.Id) -le $base -and $sw.ElapsedMilliseconds -lt 3000) { Start-Sleep -Milliseconds 2 }
    $times += $sw.ElapsedMilliseconds
    [void](T 'run',$a); Start-Sleep -Milliseconds 500
  }
  $sorted = $times | Sort-Object
  $line = "### $a latency (CLI start + open), 5 runs: median {0} ms, max {1} ms" -f $sorted[2], $sorted[4]
  Write-Host $line; $line >> $env:GITHUB_STEP_SUMMARY
}

# --- palette tools: a subnet is worked out while typing ---
Soft (T 'run','palette.open') 0 'palette for tools'; Start-Sleep 2
[System.Windows.Forms.SendKeys]::SendWait('192.168.1.10/26'); Start-Sleep 1; Shot '02-palette-subnet'
[System.Windows.Forms.SendKeys]::SendWait('^(a)'); [System.Windows.Forms.SendKeys]::SendWait('port 445'); Start-Sleep 1
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}'); Start-Sleep 2; Shot '02-palette-port'
[void](T 'run','popup.close'); Start-Sleep 1

# --- every settings page renders (and a narrow window stacks instead of cutting) ---
foreach ($pg in @('home','shortcuts','keyboard','apps','windows','clipboard','snippets','macros','audio','search','network','system','general','look','about')) {
  Soft (T 'run',"settings.page:$pg") 0 "settings page $pg"; Start-Sleep 1
  Shot ("04-settings-" + $pg)
  # The long pages, further down.
  if ($pg -in 'shortcuts','keyboard','windows','clipboard','system','look') {
    $sr = New-Object W+RECT; [void][W]::GetWindowRect([W]::FindWindow([NullString]::Value, 'Keywright settings'), [ref]$sr)
    [void][W]::SetCursorPos([int](($sr.Left + $sr.Right) / 2) + 60, [int](($sr.Top + $sr.Bottom) / 2))
    foreach ($part in 2..$(if ($pg -eq 'shortcuts') { 2 } else { 5 })) {
      foreach ($k in 1..4) { [W]::Wheel(-120); Start-Sleep -Milliseconds 60 }
      Start-Sleep -Milliseconds 500; Shot ("04-settings-$pg-$part")
    }
  }
  if ($p.HasExited) { throw "app crashed on settings page $pg" }
}
# [NullString]: PowerShell would pass $null as "" (a class name that matches nothing).
$sw = [W]::FindWindow([NullString]::Value, 'Keywright settings')
if ($sw -eq [IntPtr]::Zero) { $fails.Add('settings window not found by title') } else {
  # Screen readers see the UI through UI Automation (GPUI exposes it via AccessKit).
  try {
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    [void](T 'run','settings.page:home'); Start-Sleep 1
    $ae = [System.Windows.Automation.AutomationElement]::FromHandle($sw)
    $all = @(); for ($k = 0; $k -lt 3 -and $all.Count -lt 20; $k++) { Start-Sleep 1; $all = @($ae.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)) }
    $named = @($all | Where-Object { $_.Current.Name })
    $buttons = @($all | Where-Object { $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button })
    $line = "### Accessibility: {0} UI Automation elements, {1} with a name, {2} buttons" -f $all.Count, $named.Count, $buttons.Count
    Write-Host $line; $line >> $env:GITHUB_STEP_SUMMARY
    ($named | Select-Object -First 40 | ForEach-Object { "  {0}: {1}" -f $_.Current.ControlType.ProgrammaticName, $_.Current.Name }) -join "`n"
    if ($named.Count -lt 20) { $fails.Add("settings window exposes only $($named.Count) named elements to screen readers") }
  } catch { "UI Automation check skipped: $_" }
  [void][W]::MoveWindow($sw, 40, 40, 560, 620, $true); Start-Sleep 1
  [void](T 'run','settings.page:windows'); Start-Sleep 1; Shot '05-settings-narrow-windows'
  [void](T 'run','settings.page:shortcuts'); Start-Sleep 1; Shot '05-settings-narrow-shortcuts'
  [void][W]::MoveWindow($sw, 40, 40, 460, 600, $true); Start-Sleep 1; Shot '05-settings-narrowest'
}
if ($p.HasExited) { throw 'app crashed resizing settings' }

# --- Esc closes a popup; a global (non-Hyper) shortcut opens one ---
Start-Sleep 2
$base = [W]::Visible([uint32]$p.Id)
Soft (T 'run','clipboard.open') 0 'open clipboard for Esc'; Start-Sleep 2
$open = [W]::Visible([uint32]$p.Id)
[System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 2
$closed = [W]::Visible([uint32]$p.Id)
"visible windows: base $base, popup $open, after Esc $closed"
if ($open -le $base) { $fails.Add('clipboard popup did not appear') } elseif ($closed -ge $open) { $fails.Add('Esc did not close the clipboard popup'); [void](T 'run','clipboard.open') }
# Clicking an empty part of a popup must not take the keys away from it.
Soft (T 'run','clipboard.open') 0 'open clipboard, click inside, Esc'; Start-Sleep 2
$open = [W]::Visible([uint32]$p.Id)
$cw = [W]::GetForegroundWindow(); $rc = New-Object W+RECT; [void][W]::GetWindowRect($cw, [ref]$rc)
[W]::Click($rc.Right - 12, $rc.Bottom - 8); Start-Sleep 1
[System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 2
$closed = [W]::Visible([uint32]$p.Id)
"click inside then Esc: popup $open, after Esc $closed"
if ($closed -ge $open) { Shot '06-esc-after-click'; $fails.Add('Esc did not close the clipboard popup after a click inside it'); [void](T 'run','popup.close') }
# The same for the shelf (a normal window with a title bar).
Soft (T 'run','shelf.toggle') 0 'open shelf, click inside, Esc'; Start-Sleep 2
$sh = [W]::FindWindow([NullString]::Value, 'Shelf')
if ($sh -eq [IntPtr]::Zero) { $fails.Add('shelf window not found by title') } else {
  [void][W]::GetWindowRect($sh, [ref]$rc)
  [W]::Click([int](($rc.Left + $rc.Right) / 2), $rc.Bottom - 40); Start-Sleep 1
  [System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 2
  if ([W]::IsWindowVisible($sh)) { Shot '06-shelf-esc'; $fails.Add('Esc did not close the shelf after a click inside it'); [void](T 'run','shelf.close') }
  else { 'shelf: Esc closed it after a click inside' }
}
Set-Content (Join-Path $cfgDir 'settings.toml') "[windows]`nzones = 'thirds'`n`n[[shortcuts]]`naction = 'clipboard.open'`nkeys = 'ctrl+alt+shift+f9'`n"; Start-Sleep 2
$base = [W]::Visible([uint32]$p.Id)
[System.Windows.Forms.SendKeys]::SendWait('^%+{F9}'); Start-Sleep 2
$hot = [W]::Visible([uint32]$p.Id)
"global shortcut: visible $base -> $hot"
if ($hot -le $base) { $fails.Add('Ctrl+Alt+Shift+F9 did not open the clipboard popup') } else { [System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 1 }
$r = T 'status'; if ($r.out -match 'config error') { $fails.Add("shortcut settings rejected: $($r.out)") }

# --- mouse ring: number keys pick, Esc closes ---
Set-Content (Join-Path $cfgDir 'settings.toml') "[windows]`nzones = 'thirds'`n`n[ring]`nitems = ['shelf.toggle', 'palette.open']`n"; Start-Sleep 2
Soft (T 'run','ring.open') 0 'open the ring'; Start-Sleep 2
[System.Windows.Forms.SendKeys]::SendWait('1'); Start-Sleep 2
$sh = [W]::FindWindow([NullString]::Value, 'Shelf')
if ($sh -eq [IntPtr]::Zero -or -not [W]::IsWindowVisible($sh)) { Shot '06-ring-pick'; $fails.Add('1 in the ring did not open the shelf') } else { 'ring: 1 opened the shelf' }
[void](T 'run','shelf.close'); Start-Sleep 1
$base = [W]::Visible([uint32]$p.Id)
Soft (T 'run','ring.open') 0 'open the ring for Esc'; Start-Sleep 2
$open = [W]::Visible([uint32]$p.Id)
[System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 2
$closed = [W]::Visible([uint32]$p.Id)
"ring: base $base, open $open, after Esc $closed"
if ($open -le $base) { $fails.Add('ring did not appear') } elseif ($closed -ge $open) { $fails.Add('Esc did not close the ring') }

# --- DNS: this machine is an administrator, so the change is real; put back right after ---
$if = (Get-NetRoute -DestinationPrefix '0.0.0.0/0' | Sort-Object RouteMetric | Select-Object -First 1).ifIndex
$dns0 = (Get-DnsClientServerAddress -InterfaceIndex $if -AddressFamily IPv4).ServerAddresses -join ','
Soft (T 'run','dns.set:cloudflare') 0 'change the DNS'; Start-Sleep 6
$dns1 = (Get-DnsClientServerAddress -InterfaceIndex $if -AddressFamily IPv4).ServerAddresses -join ','
Shot '06-dns-set'
Soft (T 'run','dns.set:auto') 0 'DNS back to automatic'; Start-Sleep 6
$dns2 = (Get-DnsClientServerAddress -InterfaceIndex $if -AddressFamily IPv4).ServerAddresses -join ','
"DNS: '$dns0' -> '$dns1' -> '$dns2'"
if ($dns1 -notmatch '1\.1\.1\.1') { $fails.Add("DNS not changed: '$dns1'") }
if ($dns2 -match '1\.1\.1\.1') { $fails.Add("DNS not back to automatic: '$dns2'"); Set-DnsClientServerAddress -InterfaceIndex $if -ResetServerAddresses }

# --- profiles: switch to a saved one, refuse a missing one ---
New-Item -ItemType Directory -Force (Join-Path $cfgDir 'profiles') | Out-Null
Set-Content (Join-Path $cfgDir 'profiles\Smoke.toml') "[windows]`nzones = 'quarters'`n"
Soft (T 'run','profile.load:Smoke') 0 'switch profile'
Start-Sleep 1
$set = Get-Content (Join-Path $cfgDir 'settings.toml') -Raw
if ($set -notmatch "profile = `"Smoke`"" -or $set -notmatch 'quarters') { $fails.Add('profile switch did not apply') }
Soft (T 'run','profile.load:Nope') 1 'missing profile'

# --- macros: recording indicator on and off (no physical input on CI) ---
Soft (T 'run','macro.record_toggle') 0 'record start'; Start-Sleep 2; Shot '03-recording-pill'
Soft (T 'run','macro.record_toggle') 0 'record stop'; Start-Sleep 1
Soft (T 'run','macro.play_last') 1 'play with no macro'

# --- audio (the CI VM may have no device: report only) ---
$r = T 'run','audio.volume_up'; "> volume up -> $($r.code) $($r.out)"

Start-Sleep 5
$after = Mem $p
$line = "### Private memory after closing popups: {0:N1} MB" -f $after; Write-Host $line; $line >> $env:GITHUB_STEP_SUMMARY
if ($n) { Stop-Process -Id $n.Id -ErrorAction SilentlyContinue }

$crash = Join-Path $env:LOCALAPPDATA 'Keywright\crash-report.txt'
if (Test-Path $crash) { "--- crash report ---"; Get-Content $crash; $fails.Add('a crash report was written') }
Expect (T 'quit') 0 'quit'
if (-not $p.WaitForExit(8000)) { throw 'did not quit' }
if (Test-Path (Join-Path $env:LOCALAPPDATA 'Keywright\running.marker')) { $fails.Add('clean exit did not remove the running marker') }
Expect (T 'status') 3 'status after quit'

# --- sign-out / shutdown: must count as a clean exit ---
$logFile = Join-Path $env:LOCALAPPDATA 'Keywright\keywright.log'
$marker = Join-Path $env:LOCALAPPDATA 'Keywright\running.marker'
$p = Start-Process $exe '--background' -PassThru; Start-Sleep 5
if (-not (Test-Path $marker)) { $fails.Add('no running marker after start') }
[W]::EndSession([uint32]$p.Id)
if (-not $p.WaitForExit(8000)) { $fails.Add('did not exit at end of session'); Stop-Process -Id $p.Id -Force }
if (Test-Path $marker) { $fails.Add('end of session left the running marker') }
$last = Get-Content $logFile -Tail 1
"end of session: last log line '$last'"
if ($last -notmatch ' stop$') { $fails.Add("end of session skipped the clean-up: '$last'") }
# Killed from outside: noted in the log, but not called a crash.
$p = Start-Process $exe '--background' -PassThru; Start-Sleep 5
Stop-Process -Id $p.Id -Force; Start-Sleep 1
$p = Start-Process $exe '--background' -PassThru; Start-Sleep 5
$tail = (Get-Content $logFile -Tail 6) -join "`n"
if ($tail -notmatch 'cut short') { $fails.Add("a killed run was not noted: $tail") }
Expect (T 'quit') 0 'quit after kill test'; [void]$p.WaitForExit(8000)
$line = "### Exe size: {0:N1} MB" -f ((Get-Item $exe).Length / 1MB); Write-Host $line; $line >> $env:GITHUB_STEP_SUMMARY
Done
