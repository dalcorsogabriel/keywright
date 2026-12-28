# What a user goes through with a new release: the one before it, installed
# and in use, updates itself with the button of the app, and everything the
# user had is still there. Both programs are the published files.
$repo = $env:GITHUB_REPOSITORY
$tags = gh api "repos/$repo/releases?per_page=20" --jq '.[] | select(.draft | not) | .tag_name'
$latest = $tags[0].TrimStart('v')
$from = if ($env:FROM) { $env:FROM } else { $tags[1].TrimStart('v') }
gh release download "v$from" --repo $repo --pattern "Keywright-Setup-$from.exe" --output keywright.exe
if ($LASTEXITCODE -ne 0) { throw "could not download $from" }
. (Join-Path $PSScriptRoot 'common.ps1')
Note "### Updating from $from to $latest"
function Say($ok, $what) { if ($ok) { "ok: $what" } else { $fails.Add($what); "FAILED: $what" } }
function Logged($pattern, $seconds) {
  for ($k = 0; $k -lt $seconds * 2; $k++) { if ((Get-Content $logFile -Raw -ErrorAction SilentlyContinue) -match $pattern) { return $true }; Start-Sleep -Milliseconds 500 }
  $false
}
# The first question makes the app build its list for screen readers; the
# answer comes a moment later.
function Seen($name) { for ($k = 0; $k -lt 15; $k++) { if (Named $setTitle $name) { return $true }; Start-Sleep -Milliseconds 300 }; $false }
$home1 = Join-Path $env:LOCALAPPDATA 'Programs\Keywright\keywright.exe'
$unKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Keywright'

# The app reads the latest version from this file; GitHub keeps an old copy
# of it for some minutes after a release.
for ($k = 0; $k -lt 28; $k++) {
  $told = (Invoke-RestMethod "https://raw.githubusercontent.com/$repo/main/bucket/keywright.json").version
  if ($told -eq $latest) { break }; Start-Sleep 15
}
if ($told -ne $latest) { throw "the version file still says $told" }

Laptop
New-Item -ItemType Directory -Force $cfgDir | Out-Null
Set-Content $settings @'
[general]
welcome_done = true
language = "en"
theme = "light"
check_updates = false
update_notice_shown = true
[look]
background = "paper"
[windows]
zones = "thirds"
[clipboard]
max_items = 77
[[keyboard.remaps]]
from = "f9"
to = "f10"
app = "code.exe"
'@
Set-Content (Join-Path $cfgDir 'snippets.toml') "schema_version = 1`n[[snippets]]`ntrigger = `":mine`"`nreplace = `"olá`"`n"

# --- the earlier version, in use ---
Finish "install $from" $exe 'install --quiet'
# A quiet install starts the program only when it was running before.
$null = Start-Process $home1 '--background' -PassThru
if (-not (Up)) { throw "$from did not start" }
$old = Get-Process keywright | Select-Object -First 1
Say ($old.Path -eq $home1 -and (& $home1 version | Out-String) -match [regex]::Escape($from)) "$from is installed"
foreach ($k in 1..3) { Set-Clipboard "kept over the update $k"; Start-Sleep -Milliseconds 600 }
Start-Sleep 2
Soft (T 'run','settings.page:home') 0 'home'; Start-Sleep 3; Shot '01-before'
Say (Seen 'kept over the update 3') 'the copies are on Home'

# --- the button of the app ---
# The app may be answered by another server than the question above, one that
# still has the old copy: ask again until it must be gone.
$found = $false
for ($k = 0; $k -lt 20 -and -not $found; $k++) {
  Soft (T 'run','app.check_updates') 0 'check'
  $found = Logged ('update check: v' + [regex]::Escape($latest) + ' is out') 20
}
Say $found "$latest is found"
Soft (T 'run','settings.page:about') 0 'about'; Start-Sleep 2; Shot '02-found'
Soft (T 'run','app.install_update') 0 'update and restart'
Say ($old.WaitForExit(120000)) "$from ended"
if (-not (Up)) { Shot '03-stuck'; throw "$latest did not start" }
$now = Get-Process keywright | Select-Object -First 1
Say ($now.Path -eq $home1 -and (& $home1 version | Out-String) -match [regex]::Escape($latest)) "$latest runs from the same place"
Say ((Get-ItemProperty $unKey).DisplayVersion -eq $latest) 'Installed apps shows the new version'

# --- what the user had, now and after another start ---
foreach ($when in 'after the update', 'after another start') {
  $s = (T 'status').out; $s
  Say ($s -notmatch 'config error') "no complaint about the files $when"
  Soft (T 'run','settings.page:home') 0 'home'; Start-Sleep 3; Shot "03-$($when -replace ' ', '-')"
  foreach ($k in 1..3) { Say (Seen "kept over the update $k") "copy $k is there $when" }
  $t = Get-Content $settings -Raw
  Say ($t -match 'zones = "thirds"' -and $t -match 'max_items = 77' -and $t -match 'background = "paper"' -and $t -match 'code\.exe' -and $t -match 'theme = "light"') "the settings are the same $when"
  Say ((Get-Content (Join-Path $cfgDir 'snippets.toml') -Raw) -match ':mine') "the snippet is there $when"
  [void](T 'quit'); Start-Sleep 4
  if ($when -eq 'after the update') { $null = Start-Process $home1 '--background' -PassThru; if (-not (Up)) { throw "$latest did not start again" } }
}
Done
