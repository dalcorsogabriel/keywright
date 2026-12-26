# The settings window: its search, styles of one's own, the drawing beside the
# rows, windows that come back where they were, and measurements that stop
# while nobody looks. The network data is made up (see network.ps1).
. (Join-Path $PSScriptRoot 'common.ps1')

Laptop
New-Item -ItemType Directory -Force $cfgDir | Out-Null
$settings = Join-Path $cfgDir 'settings.toml'
Set-Content $settings "[general]`nwelcome_done = true`noffer_install = false`nlanguage = `"en`"`n[network]`nrest_minutes = 1`n"
$env:KEYWRIGHT_TEST_NET = '1'
$p = Start-Process $exe '--background' -PassThru
if (-not (Up)) { throw 'the app did not start' }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$setTitle = 'Keywright settings'; $netTitle = 'Keywright: network'
function Win($title) { [W]::FindWindow([NullString]::Value, $title) }
# Elements by name: gone from the tree when they are not drawn.
function Named($title, $name) {
  $h = Win $title; if ($h -eq [IntPtr]::Zero) { return $null }
  $is = New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::NameProperty), $name
  try { [System.Windows.Automation.AutomationElement]::FromHandle($h).FindAll([System.Windows.Automation.TreeScope]::Descendants, $is) | Where-Object { -not $_.Current.BoundingRectangle.IsEmpty } | Select-Object -Last 1 } catch { $null }
}
function Press($title, $name) {
  [void][W]::SetForegroundWindow((Win $title))
  for ($k = 0; $k -lt 10; $k++) { $e = Named $title $name; if ($e) { break }; Start-Sleep -Milliseconds 300 }
  if (-not $e) { $fails.Add("nothing is called '$name'"); return }
  $r = $e.Current.BoundingRectangle
  "click '$name' at $([int]$r.X),$([int]$r.Y) $([int]$r.Width)x$([int]$r.Height)"
  [W]::Click([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2)); Start-Sleep 1
}
function Kept($pattern, $what) {
  for ($k = 0; $k -lt 12; $k++) { if ((Get-Content $settings -Raw) -match $pattern) { "ok: $what"; return }; Start-Sleep -Milliseconds 250 }
  $fails.Add($what + ': not in settings.toml')
}
function Keys($t) { [System.Windows.Forms.SendKeys]::SendWait($t); Start-Sleep -Milliseconds 700 }

# --- an open window that nobody touches costs nothing ---
[void][W]::SetCursorPos(1360, 400)
function Idle($what, $most) {
  $p.Refresh(); $c0 = $p.TotalProcessorTime; $w0 = Get-Date; Start-Sleep 3; $p.Refresh()
  $cpu = ($p.TotalProcessorTime - $c0).TotalMilliseconds / ((Get-Date) - $w0).TotalMilliseconds * 100 / [Environment]::ProcessorCount
  "left alone, {0}: {1:N2} % CPU" -f $what, $cpu
  $script:idle.Add($cpu)
  if ($cpu -gt $most) { $fails.Add(("{0} uses {1:N2} % CPU while nobody touches it" -f $what, $cpu)) }
}
$idle = [System.Collections.Generic.List[double]]::new()
foreach ($page in 'about', 'shortcuts', 'keyboard', 'apps', 'clipboard', 'snippets', 'windows', 'macros', 'audio', 'search', 'system', 'general', 'look') {
  [void](T 'run',"settings.page:$page"); Start-Sleep 2; Idle "settings, $page" 0.7
}
Note ("### Settings open and left alone: {0:N2} % CPU, the worst of {1} pages" -f ($idle | Measure-Object -Maximum).Maximum, $idle.Count)
# Home and the network page show what goes on right now.
foreach ($page in 'home', 'network') { [void](T 'run',"settings.page:$page"); Start-Sleep 2; Idle "settings, $page" 4 }
[void](T 'run','settings.page:about')
# The text cursor blinks in their field, drawn here without a graphics card.
foreach ($tab in 'subnet', 'dns', 'ports') { [void](T 'run',"network.$tab"); Start-Sleep 2; Idle "network, $tab" 5 }

# --- a ping that is left alone, minimized ---
Soft (T 'run','network.ping:www.example.com') 0 'ping'; Start-Sleep 5
[void][W]::ShowWindow((Win $netTitle), 6); $away = Get-Date

# --- straight to one row ---
Soft (T 'run','settings.page:look/Corners') 0 'one row'; Start-Sleep 3; Shot '01-row'
Soft (T 'run','settings.page:windows/Zones') 0 'one row further down'; Start-Sleep 2; Shot '01-row-windows'

# --- the search ---
$w = Win $setTitle; [void][W]::SetForegroundWindow($w); Start-Sleep 1
Keys '^(f)'; Shot '02-find-empty'
Keys 'trasnparencia'; Shot '02-find-slip'
Keys '{ENTER}'; Start-Sleep 2; Shot '03-found'
Soft (T 'run','settings.find:notificacoes') 0 'search from a command'; Start-Sleep 2; Shot '02-find-switch'
Press $setTitle 'On-screen feedback'
Kept 'osd = false' 'a switch turned in the results'
Soft (T 'run','settings.find:mute') 0 'search for commands'; Start-Sleep 2; Shot '02-find-commands'
Keys '{ESC}'; Shot '03-after-esc'

# --- a style of one's own ---
Soft (T 'run','settings.page:look') 0 'appearance'; Start-Sleep 2
Press $setTitle 'Save as my style'; Shot '04-style-name'
Keys 'Smoke test{ENTER}'
Kept 'name = "Smoke test"' 'own style saved'
Soft (T 'run','look.style:paper') 0 'a ready-made style by name'; Start-Sleep 2
Kept 'background = "paper"' 'ready-made style applied'
Press $setTitle 'Smoke test'
Kept 'background = "ocean"' 'own style applied'
Shot '05-own-style'
Press $setTitle 'Undo the change of style'
Kept 'background = "paper"' 'change of style undone'
Soft (T 'run','look.style:smoke TEST') 0 'own style by name'; Start-Sleep 1
Kept 'background = "ocean"' 'own style applied by name'

# --- without the drawing ---
Soft (T 'run','settings.page:keyboard') 0 'keyboard'; Start-Sleep 2; Shot '06-with-drawing'
Press $setTitle 'Hide the drawing'
Kept 'side_panel = false' 'drawing hidden'
Shot '06-without-drawing'

# --- the window comes back where it was ---
$w = Win $setTitle
[void][W]::MoveWindow($w, 90, 70, 860, 560, $true); Start-Sleep 3
$a = New-Object W+RECT; [void][W]::GetWindowRect($w, [ref]$a)
$r = [IntPtr]::Zero; [void][W]::SendMessageTimeout($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero, 2, 5000, [ref]$r); Start-Sleep 2
Soft (T 'run','settings.open') 0 'open again'; Start-Sleep 3
$b = New-Object W+RECT; [void][W]::GetWindowRect((Win $setTitle), [ref]$b)
"was $($a.Left),$($a.Top) $($a.Right - $a.Left)x$($a.Bottom - $a.Top), is $($b.Left),$($b.Top) $($b.Right - $b.Left)x$($b.Bottom - $b.Top)"
foreach ($side in 'Left', 'Top', 'Right', 'Bottom') { if ([Math]::Abs($a.$side - $b.$side) -gt 3) { $fails.Add("the window did not come back: $side was $($a.$side), is $($b.$side)") } }
Shot '07-back'
# A narrow window has the search behind an icon.
[void][W]::MoveWindow((Win $setTitle), 90, 70, 600, 560, $true); Start-Sleep 1
Press $setTitle 'Search (Ctrl+F)'; Keys 'fonte'; Shot '08-narrow-find'

# --- every setting is in the palette too ---
Soft (T 'run','palette.open') 0 'palette'; Start-Sleep 1
Keys 'tema'; Shot '08-palette-setting'; Keys '{ESC}'

# --- the ping stopped by itself ---
$left = 72 - ((Get-Date) - $away).TotalSeconds; if ($left -gt 0) { Start-Sleep ([int]$left + 1) }
if ((Get-Content $logFile -Raw) -notmatch 'network: stopped measuring, 1 min out of sight') { $fails.Add('the minimized ping did not stop') }
[void][W]::ShowWindow((Win $netTitle), 9); Start-Sleep 2; Shot '09-rested'
Press $netTitle 'Start again'; Start-Sleep 3; Shot '09-again'
if (Named $netTitle 'Start again') { $fails.Add('the note stayed after starting again') }

if ($p.HasExited) { $fails.Add('the app is gone') } else { Expect (T 'quit') 0 'quit' }
Done
