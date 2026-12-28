# A long day in a few minutes: every window opened and closed many times.
# Memory, handles, threads and drawing objects have to come back.
. (Join-Path $PSScriptRoot 'common.ps1')
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class G { [DllImport("user32.dll")] public static extern int GetGuiResources(IntPtr h, int what); }
"@

Laptop
New-Item -ItemType Directory -Force $cfgDir | Out-Null
Set-Content $settings "[general]`nwelcome_done = true`noffer_install = false`nlanguage = `"en`"`ncheck_updates = false`n"
$env:KEYWRIGHT_TEST_NET = '1'
$p = Start-Process $exe '--background' -PassThru; $null = $p.Handle
if (-not (Up)) { throw 'the app did not start' }
$pages = 'home', 'shortcuts', 'keyboard', 'apps', 'windows', 'clipboard', 'snippets', 'macros', 'audio', 'search', 'network', 'system', 'general', 'look', 'about'
function Round($n) {
  foreach ($a in 'clipboard.open', 'palette.open', 'everything.search', 'audio.mixer', 'ring.open') {
    [void](T 'run',$a); Start-Sleep -Milliseconds 250; [void](T 'run','popup.close'); Start-Sleep -Milliseconds 60
  }
  [void](T 'run','shelf.toggle'); Start-Sleep -Milliseconds 200; [void](T 'run','shelf.close')
  [void](T 'run',"settings.page:$($pages[$n % $pages.Count])"); Start-Sleep -Milliseconds 400
  [void](T 'run',"network.$(@('subnet', 'dns', 'ports', 'ping:www.example.com')[$n % 4])"); Start-Sleep -Milliseconds 400
  foreach ($t in $setTitle, $netTitle) { $r = [IntPtr]::Zero; $h = Win $t; if ($h -ne [IntPtr]::Zero) { [void][W]::SendMessageTimeout($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero, 2, 5000, [ref]$r) } }
  Set-Clipboard "round $n $('x' * 2000)"; [void](T 'run','look.toggle_mode')
}
function Measure-App {
  Start-Sleep 4; $p.Refresh()
  [pscustomobject]@{ mb = [Math]::Round($p.PrivateMemorySize64 / 1MB, 1); handles = $p.HandleCount; threads = $p.Threads.Count; user = [G]::GetGuiResources($p.Handle, 1); gdi = [G]::GetGuiResources($p.Handle, 0) }
}
# The first rounds load fonts, icons and the graphics driver, once.
foreach ($n in 0..14) { Round $n; if ($p.HasExited) { break } }
$a = Measure-App
foreach ($n in 15..44) { Round $n; if ($p.HasExited) { break } }
$b = Measure-App
Note "### After 15 rounds of every window: $($a.mb) MB, $($a.handles) handles, $($a.threads) threads, $($a.user) user and $($a.gdi) drawing objects"
Note "### After 45 rounds: $($b.mb) MB, $($b.handles) handles, $($b.threads) threads, $($b.user) user and $($b.gdi) drawing objects"
if ($b.mb - $a.mb -gt 12) { $fails.Add("memory grows: $($a.mb) -> $($b.mb) MB in 30 rounds") }
foreach ($x in @('handles', 60), @('threads', 6), @('user', 15), @('gdi', 15)) {
  if ($b.($x[0]) - $a.($x[0]) -gt $x[1]) { $fails.Add("$($x[0]) grow: $($a.($x[0])) -> $($b.($x[0]))") }
}
if ([W]::Visible([uint32]$p.Id) -ne 0) { Shot '01-left-behind'; $fails.Add("$([W]::Visible([uint32]$p.Id)) window(s) left behind") }

# --- hundreds of copies in a row, then quiet again ---
foreach ($k in 1..300) { Set-Clipboard "quick copy $k" }
Start-Sleep 5; $p.Refresh(); $c = $p.TotalProcessorTime; $w = Get-Date; Start-Sleep 15; $p.Refresh()
$cpu = ($p.TotalProcessorTime - $c).TotalMilliseconds / ((Get-Date) - $w).TotalMilliseconds * 100 / [Environment]::ProcessorCount
Note ("### Idle CPU after all that: {0:N3} % of the machine" -f $cpu)
if ($cpu -gt 0.3) { $fails.Add("idle CPU $cpu % at the end") }
[void](T 'run','clipboard.open'); Start-Sleep 1; Shot '02-clipboard'; [void](T 'run','popup.close')

if ($p.HasExited) { $fails.Add('the app is gone') } else { Expect (T 'quit') 0 'quit' }
Done
