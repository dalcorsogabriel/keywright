# Security

Fixes go into the latest release; Settings → About → Check now gets it.

**Found a weakness?** Please do not describe it in a public issue. Open an
[issue](https://github.com/dalcorsogabriel/keywright/issues/new/choose) that
only says you found a security problem, and the maintainer will arrange a
private way to talk about it.

What Keywright does to stay safe:

- It runs as a normal user. Windows asks for administrator rights only when
  you change the DNS servers.
- The clipboard history, macros, shelf and saved desks are encrypted
  (XChaCha20-Poly1305) with a key that only your Windows account can open.
- The local API is a named pipe that only your account can connect to.
- Updates are downloaded over HTTPS from this repository's releases, checked
  against `SHA256SUMS.txt`, and installed only when you press the button.
- Nothing is sent about you or your PC. See "Security and privacy" in
  [docs/SPEC-AUDIT.md](docs/SPEC-AUDIT.md).

Known limits: releases are not code-signed yet, and an exported backup is a
plain file, so that another PC can read it.
