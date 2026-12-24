# Packaging

## Setup file

`Keywright-Setup-<version>.exe` is the normal exe; the name makes it install
itself (D-044). Silent use: `keywright-<version>-x64.exe install --quiet` and
`keywright uninstall --quiet` (keeps the user's data).

## Scoop

The bucket lives in this repository: [`bucket/keywright.json`](../bucket/keywright.json).
It installs the portable zip, so settings and data live in Scoop's `persist`
folder and survive updates.

```powershell
scoop bucket add keywright https://github.com/dalcorsogabriel/keywright
scoop install keywright
```

Each automatic release rewrites the manifest's version, URL and hash
(`release.yml`, step "Update Scoop manifest"), so `scoop update keywright`
picks up new versions. `checkver`/`autoupdate` are kept for Scoop's own tooling.

Autostart points at Scoop's `current\keywright.exe`, which stays valid across
updates.

## winget

winget manifests live in `microsoft/winget-pkgs` and are reviewed there.
`winget/<version>/` holds a ready set for the single exe (installer type
`portable`, per-user scope).

Submit from a Windows PC signed in to GitHub:

```powershell
winget install wingetcreate
wingetcreate submit packaging\winget\0.3.0
```

For later versions, `wingetcreate update dalcorsogabriel.Keywright -v <version>
-u <exe URL> --submit` builds the new manifests from the previous ones.

## Code signing

Both stores scan the binary and unsigned builds can be flagged. SignPath
Foundation signs open-source projects for free (D-014); see DECISIONS.md.

## Automation (`promote.yml`)

With the repository secret `PROMO_TOKEN` (a classic personal access token
with the `public_repo` scope), the Promote workflow sets the repository topics
and, after every release, submits the new version to winget: the first time
from `winget/<version>/`, later with `wingetcreate update`. It skips versions
already in winget or with an open pull request. Without the secret it does
nothing.
