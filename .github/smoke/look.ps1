# The look: light and dark, accents, Portuguese (longer words) and the search
# for text inside images. The network data is made up (see network.ps1).
. (Join-Path $PSScriptRoot 'common.ps1')

Laptop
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
target = "mail.example.com:25"
"@
$settings = Join-Path $cfgDir 'settings.toml'
Set-Content $settings $base.Replace('THEME', 'theme = "dark"')
$env:KEYWRIGHT_TEST_NET = '1'
$p = Start-Process $exe '--background' -PassThru
if (-not (Up)) { throw 'the app did not start' }

# Each look is applied without a restart.
Set-Clipboard 'The quick brown fox jumps over the lazy dog'; Start-Sleep 1
foreach ($look in @(@{n='dark-blue'; t="theme = `"dark`"`nlanguage = `"pt`""}, @{n='dark-teal'; t="theme = `"dark`"`naccent = `"teal`""}, @{n='light-copper'; t="theme = `"light`"`naccent = `"copper`"`nexplain = true"})) {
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
# Portuguese has longer words.
Set-Content $settings $base.Replace('THEME', "theme = `"light`"`nlanguage = `"pt`""); Start-Sleep 3
foreach ($a in 'palette.open', 'clipboard.open', 'audio.mixer', 'help.cheatsheet') {
  Soft (T 'run',$a) 0 $a; Start-Sleep 1; Shot "12-pt-$($a -replace '\..*')"
  # A frame would show as a black line around a light popup.
  $h = [W]::First([uint32]$p.Id); $f = [W]::Frame($h)
  $rc = New-Object W+RECT; [void][W]::GetWindowRect($h, [ref]$rc)
  $x = [int](($rc.Left + $rc.Right) / 2); $y = [int](($rc.Top + $rc.Bottom) / 2)
  $shot = New-Object System.Drawing.Bitmap ([IO.Path]::Combine((Resolve-Path shots).Path, "12-pt-$($a -replace '\..*').png"))
  $edges = foreach ($at in @($rc.Left, $y), @(($rc.Right - 1), $y), @(($rc.Right - 6), $y), @($x, $rc.Top), @($x, ($rc.Bottom - 1)), @($x, ($rc.Bottom - 5))) { [int](255 * $shot.GetPixel($at[0], $at[1]).GetBrightness()) }
  $shot.Dispose()
  "frame of ${a}: $f px, brightness of its edges: $edges"
  # The mixer is narrow: the window found is another one.
  if ($a -ne 'audio.mixer' -and ($f -ne 0 -or ($edges | Where-Object { $_ -lt 150 }))) { $fails.Add("$a has a dark frame: $f px, $edges") }
}
[void](T 'run','popup.close')
foreach ($tab in 'route:www.example.com', 'ping:www.example.com', 'dns:example.com', 'ports', 'watch', 'subnet') { Soft (T 'run',"network.$tab") 0 "pt $tab"; Start-Sleep 3; Shot "12-pt-$($tab -replace ':.*')" }
foreach ($page in 'home', 'shortcuts', 'keyboard', 'apps', 'clipboard', 'snippets', 'windows', 'macros', 'audio', 'search', 'network', 'system', 'general', 'about') { Soft (T 'run',"settings.page:$page") 0 "pt $page"; Start-Sleep 1; Shot "13-pt-$page" }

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
Note ("### Memory after reading an image's text, settings and network open: {0:N1} MB" -f (Mem $p))
# What stays after the windows close (WM_CLOSE).
for ($k = 0; $k -lt 5 -and ($h = [W]::First([uint32]$p.Id)) -ne [IntPtr]::Zero; $k++) { $r = [IntPtr]::Zero; [void][W]::SendMessageTimeout($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero, 2, 5000, [ref]$r); Start-Sleep 1 }
Start-Sleep 5
$kept = Mem $p
Note ("### Memory after closing them: {0:N1} MB" -f $kept)
if ($kept -gt 60) { $fails.Add("$kept MB stay in use with every window closed") }
if ($p.HasExited) { $fails.Add('the app is gone') } else { Expect (T 'quit') 0 'quit' }
Done
