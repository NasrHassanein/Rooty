# Update fixtures

Signed with throw-away keys generated once for these tests; the secret keys were not kept.
`*.pub` hold the base64 public keys (second line of a minisign `.pub` file) and `*.id` their
key ids (the 8 bytes after the 2-byte algorithm, lower-case hex). Each `<name>.json` is signed
byte for byte by `<name>.json.minisig`.

| file | what it is |
|------|------------|
| `ok-1.2.0` | release 1.2.0, signed by `current` |
| `same-by-other` | the same bytes, signed by an unrelated key |
| `old-0.9.0`, `equal-1.0.0` | not newer than a 1.0.0 install |
| `rotation-3-by-backup` | rotation to `newcurrent`, sequence 3, revokes `current`; signed by `backup` |
| `rotation-2-by-backup` | the same with sequence 2 |
| `rotation-3-by-current`, `rotation-3-by-other` | rotation signed by the wrong key |
| `after-rotation-by-newcurrent`, `after-rotation-by-old-current` | release 1.4.0 after a rotation |
| `notice-by-current`, `notice-by-backup` | with a `reinstall_required` notice |
| `artifact-signed-by-other`, `wrong-sha` | releases whose download cannot be trusted |
| `artifact.bin`, `artifact*.minisig` | the downloadable file and its signatures |
