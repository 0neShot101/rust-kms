# Web interface design

**Primary user decision:** Did this machine activate, and if not, has it reached the server at all?

**Density:** Cockpit Dense. The page is an operations table, not a landing page.

## Tokens

| Token | Light | Dark | Use |
|---|---|---|---|
| `--page` | `#ffffff` | `#12161c` | Page background |
| `--raised` | `#f5f6f8` | `#1b2129` | Table header, hovered row, keys |
| `--line` | `#d9dde3` | `#323b47` | Hairline borders |
| `--field` | `#868e9c` | `#6b7787` | Input borders |
| `--text` | `#1b2431` | `#e6edf3` | Primary text |
| `--muted` | `#566173` | `#9aa7b8` | Secondary text |
| `--accent` | `#b03a0e` | `#ff8a5c` | Links, focus and the selected filter |
| `--good` | `#1a6b3c` | `#6fd39a` | Activated clients |
| `--warning` | `#8a5300` | `#e3b341` | License states that mean trouble |

## Typography

System sans-serif for text and system monospace for IDs, addresses and keys. Sizes are 20px for the page title, 14px for body text and 12px for secondary text. Numbers are tabular.

## Rules that matter most here

1. Never truncate an ID, a key or a machine name.
2. Counts double as filters, so no number is decoration.
3. Hairlines and whitespace separate groups. There are no cards.
4. Color is reserved for links, focus and license status.
5. Right-align numeric columns.
6. "Grace Period" is normal for a machine that is asking to be activated, so it is never shown as a warning.
