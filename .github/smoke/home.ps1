# The Home page as the user wants it: which blocks, in which order, how wide.
. (Join-Path $PSScriptRoot 'common.ps1')

Laptop
New-Item -ItemType Directory -Force $cfgDir | Out-Null
Set-Content $settings "[general]`nwelcome_done = true`noffer_install = false`nlanguage = `"en`"`n"
$env:KEYWRIGHT_TEST_NET = '1'
$p = Start-Process $exe '--background' -PassThru
if (-not (Up)) { throw 'the app did not start' }
foreach ($k in 1..4) { Set-Clipboard "copy number $k"; Start-Sleep -Milliseconds 300 }

# --- as it is at first, and the way to change it ---
Soft (T 'run','settings.page:home') 0 'home'; Start-Sleep 3; Shot '01-home'
if (-not (Named $setTitle 'Open the mixer')) { $fails.Add('no sound block at first') }
Press $setTitle 'Customize'; Shot '02-customize'

# --- the light follows the pointer over an empty place: only the background
# is drawn again, and a screen reader must still find everything ---
$d = Named $setTitle 'Done'
if ($d) {
  $r = $d.Current.BoundingRectangle
  foreach ($k in 1..20) { [void][W]::SetCursorPos([int]($r.X - 300 + 6 * $k), [int]($r.Y + $r.Height / 2)); Start-Sleep -Milliseconds 30 }
  Start-Sleep 1
  foreach ($n in 'Done', 'Sound', 'Network') { if (-not (Named $setTitle $n)) { $fails.Add("moving the pointer hid '$n' from screen readers") } }
} else { $fails.Add('no Done button') }

# --- a block off, a new one on, order, size ---
Press $setTitle 'Sound'
Kept '"-sound"' 'a block turned off'
Press $setTitle 'This PC: move up'
$list = [regex]::Match((Get-Content $settings -Raw), '(?s)\[home\].*?blocks = \[(.*?)\]').Groups[1].Value -replace '\s', ''
"blocks: $list"
if ($list.IndexOf('"pc"') -lt 0 -or $list.IndexOf('"pc"') -gt $list.IndexOf('"shelf"')) { $fails.Add("the block did not move up: $list") }
Press $setTitle 'Commands'
Kept '"commands"' 'a block turned on'
Start-Sleep 1; Shot '03-changed'

# --- dragged by hand, from the first place to the third ---
$a = Named $setTitle 'Internet: move down'; $b = Named $setTitle 'Macros: move down'
if ($a -and $b) {
  $ra = $a.Current.BoundingRectangle; $rb = $b.Current.BoundingRectangle
  $x = [int]($ra.X - 260); $y0 = [int]($ra.Y + $ra.Height / 2); $y1 = [int]($rb.Y + $rb.Height / 2)
  [void][W]::SetCursorPos($x, $y0); Start-Sleep -Milliseconds 200; [W]::Button(2); Start-Sleep -Milliseconds 100
  foreach ($k in 1..12) { [void][W]::SetCursorPos($x, $y0 + [int](($y1 - $y0) * $k / 12)); Start-Sleep -Milliseconds 40 }
  Shot '04-dragging'; [W]::Button(4); Start-Sleep 1
  $list = [regex]::Match((Get-Content $settings -Raw), '(?s)\[home\].*?blocks = \[(.*?)\]').Groups[1].Value -replace '\s', ''
  "after dragging: $list"
  if ($list.StartsWith('"internet"')) { $fails.Add("dragging a block did not move it: $list") }
} else { $fails.Add('the arrows of the blocks have no names') }

# --- the page itself, wide and narrow ---
Press $setTitle 'Done'; Start-Sleep 1; Shot '05-home-mine'
if (Named $setTitle 'Open the mixer') { $fails.Add('the hidden block still shows') }
$w = Win $setTitle
[void][W]::MoveWindow($w, 60, 40, 640, 640, $true); Start-Sleep 2; Shot '06-home-narrow'
Press $setTitle 'Choose what this page shows'; Shot '06-customize-narrow'
[void][W]::MoveWindow($w, 60, 20, 1240, 720, $true); Start-Sleep 1

# --- every block at once, by hand in the file ---
$raw = Get-Content $settings -Raw
$raw = [regex]::Replace($raw, '(?s)blocks = \[.*?\]', 'blocks = ["pc:wide", "internet", "copies", "sound", "macros", "windows", "shelf", "servers", "commands", "no-such-block"]')
Set-Content $settings $raw; Start-Sleep 3
$r = T 'status'; if ($r.out -match 'config error') { $fails.Add("a block nobody knows is an error: $($r.out)") }
Press $setTitle 'Done'; Start-Sleep 2; Shot '07-home-all'

# --- nothing at all, then as it was at first ---
Press $setTitle 'Customize'
foreach ($n in 'This PC', 'Internet', 'Latest copies', 'Sound', 'Macros', 'Windows', 'Shelf', 'Servers', 'Commands') { Press $setTitle $n }
Press $setTitle 'Done'; Start-Sleep 1; Shot '08-home-empty'
Press $setTitle 'Customize'; Start-Sleep 1
[void][W]::SetCursorPos(700, 450); foreach ($k in 1..15) { [W]::Wheel(-120); Start-Sleep -Milliseconds 40 }; Start-Sleep 1
Press $setTitle 'Restore defaults'; Start-Sleep 1
if ((Get-Content $settings -Raw) -match '"-sound"') { $fails.Add('the defaults did not come back') }
Press $setTitle 'Done'; Start-Sleep 1; Shot '09-home-again'

if ($p.HasExited) { $fails.Add('the app is gone') } else { Expect (T 'quit') 0 'quit' }
Done
