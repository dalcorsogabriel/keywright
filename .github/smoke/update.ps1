# Looking for a new version and updating, for real, against GitHub. The API
# is unreachable all along: it answers only 60 requests an hour for everybody
# behind one address, so an update must not depend on it.
. (Join-Path $PSScriptRoot 'common.ps1')

Laptop
New-Item -ItemType Directory -Force $cfgDir | Out-Null
Set-Content (Join-Path $cfgDir 'settings.toml') "[general]`nwelcome_done = true`noffer_install = false`nlanguage = `"pt`"`n"
$hosts = Join-Path $env:SystemRoot 'System32\drivers\etc\hosts'
function Block([string[]]$names) { foreach ($n in $names) { Add-Content $hosts "`r`n127.0.0.1 $n`r`n::1 $n" }; ipconfig /flushdns | Out-Null }
function Logged($pattern, $seconds) {
  for ($k = 0; $k -lt $seconds * 2; $k++) { if ((Get-Content $logFile -Raw -ErrorAction SilentlyContinue) -match $pattern) { return $true }; Start-Sleep -Milliseconds 500 }
  $false
}
$latest = (Invoke-RestMethod 'https://raw.githubusercontent.com/dalcorsogabriel/keywright/main/bucket/keywright.json').version
$sums = (Invoke-WebRequest "https://github.com/dalcorsogabriel/keywright/releases/download/v$latest/SHA256SUMS.txt").Content
if ($sums -is [byte[]]) { $sums = [Text.Encoding]::UTF8.GetString($sums) }
$want = ($sums -split "`n" | Where-Object { $_ -match "keywright-$([regex]::Escape($latest))-x64\.exe" }) -replace '\s.*', ''
"latest release: $latest $want"
Block 'api.github.com'

# A copy in a folder of its own, as somebody who does not install.
$dir = Join-Path $env:RUNNER_TEMP 'update'; New-Item -ItemType Directory -Force $dir | Out-Null
$copy = Join-Path $dir 'keywright.exe'; Copy-Item $exe $copy

# --- nothing newer ---
$p = Start-Process $copy '--background' -PassThru; if (-not (Up)) { throw 'the app did not start' }
Soft (T 'run','app.check_updates') 0 'check'
if (-not (Logged 'update check: up to date' 40)) { $fails.Add('with the API unreachable the check did not work') }
Soft (T 'run','settings.page:about') 0 'about'; Start-Sleep 2; Shot '01-up-to-date'
Expect (T 'quit') 0 'quit'; [void]$p.WaitForExit(8000)

# --- a newer one: found, downloaded, checked, put in place, started ---
$env:KEYWRIGHT_TEST_VERSION = '0.1.0'
$p = Start-Process $copy '--background' -PassThru; if (-not (Up)) { throw 'the app did not start again' }
Remove-Item Env:KEYWRIGHT_TEST_VERSION
Soft (T 'run','settings.page:about') 0 'about'; Start-Sleep 1
Soft (T 'run','app.check_updates') 0 'check'
if (-not (Logged ('update check: v' + [regex]::Escape($latest) + ' is out') 60)) { $fails.Add('the newer version was not found') }
Start-Sleep 1; Shot '02-available'
Soft (T 'run','app.install_update') 0 'install'
if (-not $p.WaitForExit(120000)) { $fails.Add('the old version kept running') }
if (-not (Up)) { $fails.Add('the new version did not start') }
$got = (Get-FileHash $copy -Algorithm SHA256).Hash.ToLower()
"the exe is now $got"
if ($got -ne $want) { $fails.Add("the exe is $got, the release says $want") }
$run1 = Get-Process keywright -ErrorAction SilentlyContinue | Select-Object -First 1
if ($run1.Path -ne $copy) { $fails.Add("running from '$($run1.Path)'") }
Expect (T 'quit') 0 'quit the updated program'; Start-Sleep 3

# --- no way to GitHub at all: said in the language of the app ---
Block 'raw.githubusercontent.com'
Copy-Item $exe $copy -Force
$p = Start-Process $copy '--background' -PassThru; if (-not (Up)) { throw 'the app did not start at the end' }
Soft (T 'run','settings.page:about') 0 'about'
Soft (T 'run','app.check_updates') 0 'check'
if (-not (Logged 'update check failed: the server could not be reached' 60)) { $fails.Add('the failure was not told') }
Start-Sleep 1; Shot '03-no-way'
if ($p.HasExited) { $fails.Add('the app is gone') } else { Expect (T 'quit') 0 'quit' }
Done
