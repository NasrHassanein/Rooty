# Contract: Tag Comment in SSH Config

Implements FR-007, FR-007b, FR-013, FR-013a, FR-013b, FR-013c. Owner: `rooty-sshconfig`.
Entities: [data-model.md](../data-model.md) `Tag`, `ConfigSource`.

## Grammar

```text
tag-line  = [indent] "#rooty:tags" [ws tag-list] line-end
tag-list  = tag *( [ws] "," [ws] tag )
tag       = 1*64( any char except "," CR LF )   ; trimmed
indent    = *( SP / HTAB )
```

- Prefix match is case-sensitive: `#rooty:tags`. No space between `#` and `rooty`.
- Placement: anywhere inside a `Host` block (after the `Host` line, before the next
  `Host`/`Match` line or end of file). Rooty writes it as the **first line after the `Host`
  line**, using the block's existing indentation (or none).
- Multiple tag lines in one block are merged when read; on write Rooty replaces the first
  and removes the others.
- A tag line before the first `Host` line, or inside a `Match` block, is ignored and reported
  as a Warning ParseProblem.
- OpenSSH treats the line as a comment (no effect on `ssh`).
- In a block whose `Host` line mixes concrete names and wildcard/negated patterns, the tags
  apply only to the concrete names (spec FR-013c).

## Normalization (read)

Trim each tag; drop empty; de-duplicate case-insensitively, keeping first-seen casing.

## Write rules

- Output form: `#rooty:tags ` + tags joined by `, ` in user order.
- Removing the last tag removes the line entirely.
- Only the tag line(s) of the target block change; every other byte is preserved.
- Line ending matches the file's (`LF` or `CRLF`).
- Preconditions and atomic write procedure: [research.md R3](../research.md#r3-config-parsing-and-tag-write-back).
- First write to a block whose `Host` line mixes concrete and wildcard/negated patterns:
  Rooty first tells the user which names the tag applies to (FR-013c).

## Multi-file operations (tag rename/delete, FR-013b)

1. Pre-check every affected file: writable and `content_hash` unchanged. Any failure → no
   file is written; the blocking file(s) are named.
2. Write files one by one; after each write record `{ path, backup_path, written_hash }`.
3. If a write fails: for each recorded file, re-hash the current content; equal to
   `written_hash` → restore from `backup_path`; different → do not touch, add to the
   "Files need review" notice with its backup path.
4. Persisted keys `tag:<old key>` (collapsed groups, metrics group overrides) are renamed to
   `tag:<new key>` only after all writes succeed.

## Examples

```sshconfig
Host web1.prod.example.com web1
    #rooty:tags prod, web
    User deploy
```

| Input line | Parsed tags |
|------------|-------------|
| `#rooty:tags prod, web` | `prod`, `web` |
| `  #rooty:tags  Prod,web,, prod ` | `Prod`, `web` |
| `#rooty:tags` | (none) |
| `# rooty:tags prod` | not a tag line (ordinary comment) |
