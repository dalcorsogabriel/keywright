# The network tools and the look. Build machines cannot ping the internet, so
# KEYWRIGHT_TEST_NET gives the app a made-up network (documentation
# addresses); the real calls are tried against this machine at the end.
. (Join-Path $PSScriptRoot 'common.ps1')

New-Item -ItemType Directory -Force $cfgDir | Out-Null
$base = @"
[general]
welcome_done = true
offer_install = false
THEME
[network]
owners = true
[network.watch]
enabled = true
every = 15
[[network.watch.items]]
name = "Web site"
target = "www.example.com:443"
[[network.watch.items]]
name = "NAS"
target = "nas.home.arpa:22"
[[network.watch.items]]
target = "mail.example.com:25"
"@
$settings = Join-Path $cfgDir 'settings.toml'
Set-Content $settings $base.Replace('THEME', 'theme = "light"')
$env:KEYWRIGHT_TEST_NET = '1'
# The Start menu entry of the tools: starts the app and opens them.
$p = Start-Process $exe '--open','network.route:www.example.com' -PassThru
if (-not (Up)) { throw 'the app did not start' }
$title = 'Keywright: network'
function Win { [W]::FindWindow([NullString]::Value, $title) }
Start-Sleep 3
if ((Win) -eq [IntPtr]::Zero) { $fails.Add('--open did not show the network window') }
Start-Sleep 14; Shot '01-route'

# What the window says, through UI Automation.
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
function Names { try { $ae = [System.Windows.Automation.AutomationElement]::FromHandle((Win)); @($ae.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ }) } catch { @() } }
$n = Names; "elements with a name: $($n.Count)"; $n -join ' | '

# CPU and memory while a route is being measured.
$p.Refresh(); $c0 = $p.TotalProcessorTime; $w0 = Get-Date; Start-Sleep 10; $p.Refresh()
$cpu = ($p.TotalProcessorTime - $c0).TotalMilliseconds / ((Get-Date) - $w0).TotalMilliseconds * 100 / [Environment]::ProcessorCount
Note ("### Live route on screen: {0:N2} % CPU, {1:N1} MB" -f $cpu, (Mem $p))

# The watched servers: one refuses, so it is down after the second test.
$log = Get-Content $logFile -Raw
if ($log -notmatch 'watch: 1 down') { $fails.Add('the refused server was not reported as down') }
if ($log -match 'example\.com|nas\.home') { $fails.Add('the log names a server') }

Soft (T 'run','network.ping:www.example.com:443') 0 'ping a port'; Start-Sleep 9; Shot '02-ping'
Soft (T 'run','network.ping:nas.home.arpa') 0 'ping'; Start-Sleep 9; Shot '02-ping-loss'
Soft (T 'run','network.dns:example.com') 0 'dns'; Start-Sleep 3; Shot '03-dns'
Soft (T 'run','network.dns:192.0.2.80') 0 'dns of an address'; Start-Sleep 2; Shot '03-dns-address'
Soft (T 'run','network.watch') 0 'watch'; Start-Sleep 2; Shot '04-watch'
Soft (T 'run','network.ports') 0 'ports'; Start-Sleep 2; Shot '05-ports'
Soft (T 'run','network.subnet') 0 'subnet'; Start-Sleep 2; Shot '06-subnet-empty'
Soft (T 'run','network.check') 0 'check'; Start-Sleep 11; Shot '07-overview'
$h = Win; [void][W]::SetForegroundWindow($h); Start-Sleep 1
# Ctrl+7 goes to the subnet calculator, whose field has the keys.
[System.Windows.Forms.SendKeys]::SendWait('^(7)'); Start-Sleep 1
[System.Windows.Forms.SendKeys]::SendWait('10.1.2.3/22'); Start-Sleep 1; Shot '06-subnet'
# Test the ports of another host: field, Tab, field, Enter.
$rc = New-Object W+RECT; [void][W]::GetWindowRect($h, [ref]$rc)
[System.Windows.Forms.SendKeys]::SendWait('^(5)'); Start-Sleep 1
[W]::Click($rc.Left + 200, $rc.Top + 100); Start-Sleep -Milliseconds 300
[System.Windows.Forms.SendKeys]::SendWait('www.example.com'); [System.Windows.Forms.SendKeys]::SendWait('{TAB}22, 25, 80, 443, 8080{ENTER}')
Start-Sleep 3; Shot '05-ports-tested'
# A window as narrow as it gets.
[System.Windows.Forms.SendKeys]::SendWait('^(2)'); Start-Sleep 1
[void][W]::MoveWindow($h, 60, 40, 560, 620, $true); Start-Sleep 2; Shot '08-narrow-route'
if ($p.HasExited) { throw 'the app is gone' }

# Closing the window ends every measurement.
[System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 3
if ((Win) -ne [IntPtr]::Zero) { $fails.Add('Esc did not close the network window') }
Set-Content $settings $base.Replace('THEME', 'theme = "light"').Replace("enabled = true", "enabled = false"); Start-Sleep 3
$p.Refresh(); $c0 = $p.TotalProcessorTime; $w0 = Get-Date; Start-Sleep 12; $p.Refresh()
$cpu = ($p.TotalProcessorTime - $c0).TotalMilliseconds / ((Get-Date) - $w0).TotalMilliseconds * 100 / [Environment]::ProcessorCount
Note ("### CPU after closing the network window: {0:N3} %, threads: {1}" -f $cpu, $p.Threads.Count)
if ($cpu -gt 0.3) { $fails.Add("CPU $cpu % with no network window open") }

# --- the look: dark, and other accents, without a restart ---
Set-Clipboard 'The quick brown fox jumps over the lazy dog'; Start-Sleep 1
foreach ($look in @(@{n='dark-blue'; t="theme = `"dark`""}, @{n='dark-teal'; t="theme = `"dark`"`naccent = `"teal`""}, @{n='light-copper'; t="theme = `"light`"`naccent = `"copper`"`nexplain = true"})) {
  Set-Content $settings $base.Replace('THEME', $look.t); Start-Sleep 3
  Soft (T 'run','settings.page:home') 0 "home, $($look.n)"; Start-Sleep 1; Shot "09-$($look.n)-home"
  Soft (T 'run','settings.page:network') 0 'network page'; Start-Sleep 1; Shot "09-$($look.n)-network"
  Soft (T 'run','settings.page:general') 0 'general page'; Start-Sleep 1; Shot "09-$($look.n)-general"
  Soft (T 'run','clipboard.open') 0 'clipboard'; Start-Sleep 1; Shot "09-$($look.n)-clipboard"
  [void](T 'run','popup.close'); Start-Sleep 1
}
Soft (T 'run','network.route:www.example.com') 0 'route'; Start-Sleep 13; Shot '09-route-light-copper'
Set-Content $settings $base.Replace('THEME', 'theme = "dark"'); Start-Sleep 3; Shot '09-route-dark'
Soft (T 'run','help.cheatsheet') 0 'sheet'; Start-Sleep 1; Shot '09-sheet-dark'
[void](T 'run','popup.close')

# --- the text inside a copied image is found by the search ---
$img = New-Object System.Drawing.Bitmap 640, 220
$g = [System.Drawing.Graphics]::FromImage($img); $g.Clear([System.Drawing.Color]::White); $g.TextRenderingHint = 'AntiAlias'
$g.DrawString("Invoice 4711`nTotal due Friday", (New-Object System.Drawing.Font 'Segoe UI', 34), [System.Drawing.Brushes]::Black, 20, 30); $g.Dispose()
[System.Windows.Forms.Clipboard]::SetImage($img); $img.Dispose(); Start-Sleep 8
Set-Clipboard 'something else'; Start-Sleep 1
Soft (T 'run','clipboard.open') 0 'clipboard for the image search'; Start-Sleep 2
[System.Windows.Forms.SendKeys]::SendWait('invoice'); Start-Sleep 1; Shot '10-image-found'
# Enter picks the only match; with the image on the clipboard the search worked.
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}'); Start-Sleep 2
$found = [System.Windows.Forms.Clipboard]::ContainsImage()
"image found by its text: $found"
if (-not $found) { $fails.Add('the image was not found by the text in it') }
Note ("### Memory after reading an image's text: {0:N1} MB" -f (Mem $p))
Expect (T 'quit') 0 'quit'; [void]$p.WaitForExit(8000)

# --- the real network calls, against this machine ---
Remove-Item Env:KEYWRIGHT_TEST_NET
Set-Content $settings "[general]`nwelcome_done = true`noffer_install = false`n"
$p = Start-Process $exe '--background' -PassThru
if (-not (Up)) { throw 'the app did not start again' }
Soft (T 'run','network.ping:127.0.0.1') 0 'real ping'; Start-Sleep 6; Shot '11-real-ping'
Soft (T 'run','network.ping:[::1]:445') 0 'real connection over IPv6'; Start-Sleep 4; Shot '11-real-port-v6'
Soft (T 'run','network.route:127.0.0.1') 0 'real route'; Start-Sleep 13; Shot '11-real-route'
Soft (T 'run','network.route:::1') 0 'real route over IPv6'; Start-Sleep 6; Shot '11-real-route-v6'
Soft (T 'run','network.dns:example.com') 0 'real DNS question'; Start-Sleep 5; Shot '11-real-dns'
$n = Names; "after the DNS question: $($n -join ' | ')"
Soft (T 'run','network.route:no-such-name.invalid') 0 'a name that does not exist'; Start-Sleep 6; Shot '11-real-no-name'
if ($p.HasExited) { $fails.Add('the app is gone') } else { Expect (T 'quit') 0 'quit' }
Done
