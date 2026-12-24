# Installing as a program, updating a running copy, uninstalling.
. (Join-Path $PSScriptRoot 'common.ps1')

New-Item -ItemType Directory -Force $cfgDir | Out-Null
Set-Content (Join-Path $cfgDir 'settings.toml') "[general]`nwelcome_done = true`n"
# --- installing as a program: setup file, Start menu, Installed apps, update of a running copy, uninstall ---
$setup = Join-Path $env:RUNNER_TEMP 'Keywright-Setup-test.exe'; Copy-Item $exe $setup
$home1 = Join-Path $env:LOCALAPPDATA 'Programs\Keywright\keywright.exe'
$lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'Keywright.lnk'
$unKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Keywright'
$i = Start-Process $setup -PassThru; $null = $i.Handle  # as a double click: no arguments
if (-not $i.WaitForExit(30000)) { Shot '07-install-stuck'; $i.Kill(); $fails.Add('the setup file did not finish') }
elseif ($i.ExitCode -ne 0) { $fails.Add("the setup file exited with $($i.ExitCode)") }
if (-not (Up)) { $fails.Add('the installed program did not start') }
Start-Sleep 2; Shot '07-installed'
$run1 = Get-Process keywright -ErrorAction SilentlyContinue | Select-Object -First 1
"installed copy running from: $($run1.Path)"
if ($run1.Path -ne $home1) { $fails.Add("running from '$($run1.Path)', expected '$home1'") }
if (-not (Test-Path $lnk)) { $fails.Add('no Start menu shortcut') }
else { $to = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk).TargetPath; "shortcut -> $to"; if ($to -ne $home1) { $fails.Add("shortcut points to '$to'") } }
$app = Get-ItemProperty $unKey -ErrorAction SilentlyContinue
"installed apps: $($app.DisplayName) $($app.DisplayVersion) | $($app.UninstallString)"
$want = (T 'version').out -replace '^keywright ', ''
if ($app.DisplayName -ne 'Keywright' -or $app.DisplayVersion -ne $want) { $fails.Add('wrong or missing entry in Installed apps') }
try { "start menu lists: $((Get-StartApps | Where-Object Name -eq 'Keywright' | ForEach-Object AppID) -join ', ')" } catch { "Get-StartApps skipped: $_" }
$vi = (Get-Item $home1).VersionInfo; "version info: $($vi.FileDescription) $($vi.ProductVersion) by $($vi.CompanyName)"
if ($vi.FileDescription -ne 'Keywright' -or $vi.ProductVersion -ne $want) { $fails.Add('version info missing from the exe') }
# Again over the running program, quietly: it is replaced and comes back.
Expect (T 'quit') 0 'quit installed'; Start-Sleep 3
$i = Start-Process $home1 '--background' -PassThru; if (-not (Up)) { $fails.Add('installed copy did not start by hand') }
Finish 'quiet install over a running copy' $setup 'install --quiet'
if (-not $i.HasExited) { $fails.Add('quiet install left the old copy running') }
if (-not (Up)) { $fails.Add('quiet install did not start the program again') }
# The network tools have an entry of their own.
$net = Join-Path ([Environment]::GetFolderPath('Programs')) 'Keywright Network.lnk'
if (-not (Test-Path $net)) { $fails.Add('no Start menu entry for the network tools') }
else { $s = (New-Object -ComObject WScript.Shell).CreateShortcut($net); "network entry -> $($s.TargetPath) $($s.Arguments)"; if ($s.Arguments -ne '--open network.open') { $fails.Add("network entry has arguments '$($s.Arguments)'") } }

# Uninstall as Windows does it: program, shortcut and entry go; user data stays.
Soft (T 'run','autostart.toggle') 0 'autostart for the installed copy'
Finish 'uninstall' $home1 'uninstall --quiet'
Start-Sleep 7
foreach ($gone in $home1, (Split-Path $home1), $lnk, $net, $unKey) { if (Test-Path $gone) { $fails.Add("uninstall left $gone") } }
if ((Get-ItemProperty $run -ErrorAction SilentlyContinue).Keywright) { $fails.Add('uninstall left the autostart entry') }
if (Get-Process keywright -ErrorAction SilentlyContinue) { $fails.Add('uninstall left the program running') }
if (Get-ChildItem $env:TEMP -Filter 'keywright-*.old.exe') { $fails.Add('uninstall left its exe in the temp folder') }
if (-not (Test-Path (Join-Path $cfgDir 'settings.toml'))) { $fails.Add('quiet uninstall removed the settings') }
# The button inside the app: a loose exe installs itself and comes back installed.
$p = Start-Process $exe '--background' -PassThru; [void](Up); Start-Sleep 2
Soft (T 'run','app.install') 0 'install from the app'
if (-not $p.WaitForExit(20000)) { $fails.Add('the loose exe kept running after installing') }
if (-not (Up)) { $fails.Add('the installed copy did not take over') }
Start-Sleep 2
$run2 = Get-Process keywright -ErrorAction SilentlyContinue | Select-Object -First 1
if ($run2.Path -ne $home1) { $fails.Add("after the install button it runs from '$($run2.Path)'") }
Soft (T 'run','settings.page:general') 0 'general page, installed'; Start-Sleep 2; Shot '07-general-installed'
Finish 'second uninstall' $home1 'uninstall --quiet'; Start-Sleep 1
if (Test-Path $home1) { $fails.Add('second uninstall left the program') }
Done
