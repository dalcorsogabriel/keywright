# Packaging

Nothing here is published yet. Both stores need a public GitHub release
(public download URL + `SHA256SUMS.txt`), so these steps run after the first
tagged release (`release.yml`).

## Scoop

`scoop/keywright.json` is a template for a Scoop bucket. It installs the
portable zip, so settings and data live in Scoop's `persist` folder and
survive updates.

1. Create a bucket repository (e.g. `keywright-bucket`) and copy the manifest
   into `bucket/keywright.json`.
2. Fill in the real version and hash with Scoop's own tooling, from the bucket
   repository:
   `.\bin\checkver.ps1 keywright -Update`
   (`checkver: github` finds the latest release; `autoupdate` reads the hash
   from `SHA256SUMS.txt`.)
3. Users then run `scoop bucket add keywright <bucket URL>` and
   `scoop install keywright`.

Autostart points at Scoop's `current\keywright.exe`, which stays valid across
updates.

## winget

winget manifests live in `microsoft/winget-pkgs` and are reviewed there.
After a release, generate them from the release URL with Microsoft's
`wingetcreate new <url of keywright-<version>-x64.exe>` and submit the pull
request it prepares. The exe is a single portable binary, so the installer
type is `portable`.

Both stores scan the binary. Unsigned builds can be flagged; code signing
(SignPath Foundation, D-014) should come first.
