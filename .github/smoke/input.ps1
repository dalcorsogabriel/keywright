# Keyboard and mouse as a person uses them: keys and buttons held down, taps,
# drags. KEYWRIGHT_TEST_INPUT makes the app take synthetic input for real.
. (Join-Path $PSScriptRoot 'common.ps1')
Laptop

New-Item -ItemType Directory -Force $cfgDir | Out-Null
Set-Content (Join-Path $cfgDir 'settings.toml') @"
[general]
welcome_done = true
[ring]
button = "middle"
items = ["shelf.toggle", "clipboard.open", "palette.open", "audio.mixer"]
[macros]
max_seconds = 5
"@
$env:KEYWRIGHT_TEST_INPUT = '1'
$p = Start-Process $exe '--background' -PassThru
if (-not (Up)) { throw 'the app did not start' }
$n = Start-Process notepad -PassThru; Start-Sleep 3; $n.Refresh(); $h = $n.MainWindowHandle
[void][W]::MoveWindow($h, 120, 90, 700, 460, $true); [void][W]::SetForegroundWindow($h); Start-Sleep 1
function Vis { [W]::Visible([uint32]$p.Id) }
function Hyper([bool]$down) { [W]::Key(0x14, 0x3A, $down) }
function Text { Set-Clipboard 'nothing copied'; foreach ($c in '^(a)','^(c)') { [System.Windows.Forms.SendKeys]::SendWait($c); Start-Sleep -Milliseconds 400 }; (Get-Clipboard -Raw) }
function Clear-Text { [System.Windows.Forms.SendKeys]::SendWait('^(a)'); [System.Windows.Forms.SendKeys]::SendWait('{DEL}'); Start-Sleep -Milliseconds 300 }
$base = Vis; "base windows: $base"

# --- holding Hyper alone shows the shortcut sheet; letting go hides it ---
Hyper $true; Start-Sleep -Milliseconds 700; $lit = [W]::Glow([uint32]$p.Id); Shot '01-hyper-light'
Start-Sleep -Milliseconds 900; $held = Vis; Shot '01-hyper-held'; Hyper $false; Start-Sleep 1; $after = Vis; $dark = [W]::Glow([uint32]$p.Id)
"light at the edges: $lit pieces while held, $dark after"
if ($lit -ne 4 -or $dark -ne 0) { $fails.Add("the light at the edges: $lit pieces while Hyper was held, $dark after") }
"hold Hyper: $base -> $held -> $after"
if ($held -le $base) { $fails.Add('holding Hyper did not show the shortcut sheet') }
if ($after -ne $base) { $fails.Add('the shortcut sheet stayed after Hyper was released') }
# Used with another key it stays away.
Hyper $true; Start-Sleep -Milliseconds 60; [W]::Tap(0x56, 0x2F); Start-Sleep -Milliseconds 1200; $v = Vis; Hyper $false; Start-Sleep 1
"Hyper + V: $base -> $v"
if ($v -ne $base + 1) { $fails.Add("Hyper + V: expected only the clipboard, got $($v - $base) window(s)") }
[W]::Tap(0x1B, 0x01); Start-Sleep 1
if ((Vis) -ne $base) { $fails.Add('Esc did not close the clipboard'); [void](T 'run','popup.close') }

# --- clipboard: a part of the text selected with the mouse, then Ctrl+C ---
$whole = 'Alpha bravo charlie delta echo foxtrot golf hotel india juliett'
foreach ($k in 1..40) { Set-Clipboard "filler number $k"; Start-Sleep -Milliseconds 120 }
Set-Clipboard $whole; Start-Sleep 2
[void](T 'run','clipboard.open'); Start-Sleep 2
$ch = [W]::First([uint32]$p.Id); $cr = New-Object W+RECT; [void][W]::GetWindowRect($ch, [ref]$cr)
"clipboard window: $($cr.Left),$($cr.Top) $($cr.Right - $cr.Left)x$($cr.Bottom - $cr.Top)"
Shot '06-clipboard'
$px = $cr.Left + [int](($cr.Right - $cr.Left) * 0.46) + 24; $selected = $null
foreach ($dy in 120, 132, 145, 160) {
  [void][W]::SetCursorPos($px, $cr.Top + $dy); Start-Sleep -Milliseconds 150
  [W]::Button(2); Start-Sleep -Milliseconds 60; [W]::Move(8, 0, 14); Start-Sleep -Milliseconds 60; [W]::Button(4); Start-Sleep -Milliseconds 300
  Shot '06-clipboard-selected'
  [W]::Key(0xA2, 0x1D, $true); [W]::Tap(0x43, 0x2E); [W]::Key(0xA2, 0x1D, $false); Start-Sleep 1
  $selected = Get-Clipboard -Raw
  if ($selected -and $selected -ne $whole) { break }
}
Shot '06-clipboard-copied'
"part of the text copied: '$selected'"
if (-not $selected -or $selected -eq $whole -or -not $whole.Contains($selected.Trim())) { $fails.Add("copying a part of the preview gave '$selected'") }
# The list scrolls with the wheel; its bar shows where it is.
[void][W]::SetCursorPos($cr.Left + 150, $cr.Top + 300); foreach ($k in 1..5) { [W]::Wheel(-120); Start-Sleep -Milliseconds 80 }; Start-Sleep -Milliseconds 400; Shot '06-clipboard-scrolled'
[W]::Tap(0x1B, 0x01); Start-Sleep 1
if ((Vis) -ne $base) { $fails.Add('Esc did not close the clipboard after copying a part'); [void](T 'run','popup.close') }

# --- holding the middle button opens the ring; moving picks; letting go runs ---
[void][W]::SetForegroundWindow($h); [void][W]::SetCursorPos(460, 330); Start-Sleep -Milliseconds 400
[W]::Button(0x20); Start-Sleep 1; $ring = Vis; Shot '02-ring-held'
[W]::Move(0, -12, 9); Start-Sleep -Milliseconds 400; Shot '02-ring-hover'
[W]::Button(0x40); Start-Sleep 2; Shot '02-ring-picked'
$sh = [W]::FindWindow([NullString]::Value, 'Shelf')
"hold the middle button: $base -> $ring, shelf open: $(($sh -ne [IntPtr]::Zero) -and [W]::IsWindowVisible($sh))"
if ($ring -le $base) { $fails.Add('holding the middle button did not open the ring') }
if ($sh -eq [IntPtr]::Zero -or -not [W]::IsWindowVisible($sh)) { $fails.Add('the ring did not run the action at the top') }
[void](T 'run','shelf.close'); Start-Sleep 1
# In the middle nothing runs, and a quick click is still a click.
[void][W]::SetForegroundWindow($h); [void][W]::SetCursorPos(460, 330); Start-Sleep -Milliseconds 300
[W]::Button(0x20); Start-Sleep 1; [W]::Button(0x40); Start-Sleep 1; $cancel = Vis
[W]::Button(0x20); Start-Sleep -Milliseconds 40; [W]::Button(0x40); Start-Sleep 1; $quick = Vis
"ring released in the middle: $cancel, quick click: $quick (base $base)"
if ($cancel -ne $base -or $quick -ne $base) { $fails.Add('the ring left a window behind, or a quick click opened it') }

# --- accents: Hyper + Alt + A, again for the next; Shift for capitals ---
[void][W]::SetForegroundWindow($h); Start-Sleep -Milliseconds 500
Hyper $true; Start-Sleep -Milliseconds 60; [W]::Key(0xA4, 0x38, $true); Start-Sleep -Milliseconds 60
[W]::Tap(0x41, 0x1E); Start-Sleep -Milliseconds 200; [W]::Tap(0x41, 0x1E); Start-Sleep -Milliseconds 200
[W]::Tap(0x4E, 0x31); Start-Sleep -Milliseconds 200
[W]::Key(0xA4, 0x38, $false); Hyper $false; Start-Sleep 1; Shot '03-accents'
$t = Text; "accents typed: $t"
$want = -join [char[]](0xE0, 0xF1)  # a grave, n tilde
if ($t.Trim() -ne $want) { $fails.Add("accents: got '$t', expected '$want'") }
Clear-Text

# --- a snippet expands as it is typed ---
[W]::Key(0xA0, 0x2A, $true); [W]::Tap(0xBA, 0x27); [W]::Key(0xA0, 0x2A, $false)
foreach ($k in @(0x44,0x20),@(0x41,0x1E),@(0x54,0x14),@(0x45,0x12)) { [W]::Tap($k[0], $k[1]); Start-Sleep -Milliseconds 40 }
[W]::Tap(0x20, 0x39); Start-Sleep 1; $t = Text; "typed ':date ' became: $t"
if ($t -match ':date' -or $t -notmatch '\d') { $fails.Add("the :date snippet did not expand: '$t'") }
Clear-Text

# --- Alt + drag moves the window, and a shaken one ends where the pointer is ---
$rc = New-Object W+RECT; [void][W]::GetWindowRect($h, [ref]$rc); $x0 = $rc.Left; $y0 = $rc.Top
[void][W]::SetCursorPos(460, 330); Start-Sleep -Milliseconds 200
[W]::Key(0xA4, 0x38, $true); Start-Sleep -Milliseconds 60; [W]::Button(2); Start-Sleep -Milliseconds 60
foreach ($k in 1..6) { [W]::Move(9, 0, 12); [W]::Move(-9, 0, 12) }
[W]::Move(5, 4, 12)
$c0 = [System.Windows.Forms.Cursor]::Position; Start-Sleep -Milliseconds 200
[void][W]::GetWindowRect($h, [ref]$rc); [W]::Button(4); [W]::Key(0xA4, 0x38, $false); Start-Sleep -Milliseconds 500
$dx = $rc.Left - $x0; $dy = $rc.Top - $y0; $mx = $c0.X - 460; $my = $c0.Y - 330
"alt + drag: pointer moved $mx,$my, window moved $dx,$dy"
if ([Math]::Abs($dx - $mx) -gt 20 -or [Math]::Abs($dy - $my) -gt 20 -or $mx -lt 20) { Shot '04-alt-drag'; $fails.Add("alt + drag: window moved $dx,$dy, pointer $mx,$my") }

# --- an Alt whose release went unseen (a lock screen, another desktop) does
# not stay held: a plain drag afterwards moves nothing ---
[void][W]::SetForegroundWindow($h); Start-Sleep -Milliseconds 300
[void][W]::GetWindowRect($h, [ref]$rc); $x0 = $rc.Left; $y0 = $rc.Top; $sx = $rc.Left + 300; $sy = $rc.Top + 240
[void][W]::SetCursorPos($sx, $sy); [W]::Key(0xA4, 0x38, $true); Start-Sleep -Milliseconds 60; [W]::Unseen(0xA4, 0x38); Start-Sleep -Milliseconds 400
[W]::Button(2); Start-Sleep -Milliseconds 60; [W]::Move(6, 3, 12); Start-Sleep -Milliseconds 100; [W]::Button(4); Start-Sleep -Milliseconds 300
[void][W]::GetWindowRect($h, [ref]$rc)
"drag after a lost Alt release: window moved $($rc.Left - $x0),$($rc.Top - $y0)"
if ($rc.Left -ne $x0 -or $rc.Top -ne $y0) { Shot '04-lost-alt'; $fails.Add('a lost release of Alt left it held for Keywright') }

# --- Alt let go before the right button: the resize ends, no menu opens ---
[void][W]::SetCursorPos($sx, $sy); Start-Sleep -Milliseconds 200
[W]::Key(0xA4, 0x38, $true); Start-Sleep -Milliseconds 60; [W]::Button(8); Start-Sleep -Milliseconds 60; [W]::Move(3, 3, 8)
[W]::Key(0xA4, 0x38, $false); Start-Sleep -Milliseconds 80; [W]::Button(0x10); Start-Sleep -Milliseconds 700
Shot '04-alt-resize'
if ([W]::FindWindow('#32768', [NullString]::Value) -ne [IntPtr]::Zero) { $fails.Add('a context menu opened after a resize'); [W]::Tap(0x1B, 0x01) }

# --- Esc held to close a window does not reach the app behind it ---
[void][W]::SetForegroundWindow($h); Start-Sleep -Milliseconds 300; Set-Clipboard 'under'; Clear-Text
$b = Vis; [void](T 'run','palette.open'); Start-Sleep 1
foreach ($k in 1..8) { [W]::Key(0x1B, 0x01, $true); Start-Sleep -Milliseconds 40 }; [W]::Key(0x1B, 0x01, $false); Start-Sleep 1
"Esc held: $b -> $(Vis)"
if ((Vis) -ne $b) { $fails.Add('Esc held did not close the palette'); [void](T 'run','popup.close') }
[System.Windows.Forms.SendKeys]::SendWait('abc'); Start-Sleep -Milliseconds 300; $t = Text
if ($t.Trim() -ne 'abc') { $fails.Add("keys after a held Esc: got '$t'") }
Clear-Text

# --- a recording stops by itself at its limit (5 s here) ---
$b = Vis; [void](T 'run','macro.record_toggle'); Start-Sleep 2; $rec = Vis; Shot '05-recording'; Start-Sleep 6; $over = Vis
"recording: $b -> $rec -> $over"
if ($rec -le $b) { $fails.Add('no recording indicator') }
if ($over -ne $b) { $fails.Add('the recording did not stop at its time limit'); [void](T 'run','macro.record_toggle') }

# --- a Hyper pressed hundreds of times leaves nothing running behind ---
foreach ($k in 1..200) { [W]::Key(0x14, 0x3A, $true); [W]::Key(0x14, 0x3A, $false) }
Start-Sleep 2; $p.Refresh(); $c = $p.TotalProcessorTime; $w = Get-Date; Start-Sleep 15; $p.Refresh()
$cpu = ($p.TotalProcessorTime - $c).TotalMilliseconds / ((Get-Date) - $w).TotalMilliseconds * 100 / [Environment]::ProcessorCount
Note ("### Idle CPU after 200 Hyper taps: {0:N3} % of the machine" -f $cpu)
if ($cpu -gt 0.3) { $fails.Add("idle CPU $cpu % after using Hyper") }

if ($p.HasExited) { $fails.Add('the app is gone') } else { Expect (T 'quit') 0 'quit' }
Stop-Process -Id $n.Id -Force -ErrorAction SilentlyContinue
Done
