# Contract: Theme Import & Internal Theme File

Implements FR-017g. Owner: `rooty-settings` (`themes/`). Entity:
[data-model.md](../data-model.md) `Theme`. Parsers: research R20.

## Accepted import formats (exactly these)

| Format | File | Required content |
|--------|------|------------------|
| iTerm2 | `.itermcolors` (XML plist) | `Ansi 0 Color`…`Ansi 15 Color`, `Foreground Color`, `Background Color` (`Red/Green/Blue Component` 0–1) |
| Windows Terminal | `.json` (one scheme object, or `{ "schemes": [...] }` → one theme per scheme) | `name`, `foreground`, `background`, `black`…`brightWhite` |
| Base16 | `.yaml` / `.yml` | `scheme`, `base00`…`base0F` (hex, with or without `#`) |
| Alacritty | `.toml` | `[colors.primary]` foreground/background, `[colors.normal]`, `[colors.bright]`; other sections ignored |

Optional cursor and selection colors are used when present, else derived (cursor =
foreground, selection = foreground at 30% over background).

Rejected (with a reason shown to the user): unknown extension; parse error; a required color
missing or not a valid color; file > 1 MiB. Base16 mapping follows the Base16 shell
convention (base00 background, base05 foreground, base08–base0E ANSI colors).

## Internal file: `<config dir>/themes/<slug>.toml`

```toml
schema_version = 1
name = "Red Alert"
source = "iterm2"                 # iterm2 | windows-terminal | base16 | alacritty

[colors]
foreground = "#e0e0e0"
background = "#200000"
cursor = "#ffffff"
selection = "#5a3a3a"
ansi = ["#000000", "#cc0000", "#4e9a06", "#c4a000", "#3465a4", "#75507b", "#06989a", "#d3d7cf",
        "#555753", "#ef2929", "#8ae234", "#fce94f", "#729fcf", "#ad7fa8", "#34e2e2", "#eeeeec"]
```

Theme ID = `imported:<slug>`; slug from the name (lowercase ASCII, `-`), suffixed `-2`, `-3`…
on collision. Imported themes use the same colors in light and dark mode. Contrast is not
enforced for imported themes; built-in themes meet FR-010b.
