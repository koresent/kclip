# UI Design & GTK4 Layer-Shell Specification: kclip

This document outlines the user interface architecture, GTK4 widget hierarchy, typography, Gruvbox Dark colors, layout components, and interaction mechanics designed for **kclip**.

---

## 1. GTK4 Windowing & Layer-Shell Integration

### 1.1 Window Creation
kclip runs inside the resident `kclip daemon` process and pre-warms a single `gtk4::ApplicationWindow` configured via `gtk4-layer-shell`:
```rust
window.init_layer_shell();
window.set_layer(Layer::Top);
window.set_namespace(Some("kclip"));
window.set_keyboard_mode(KeyboardMode::Exclusive);
```
Toggling visibility uses `window.present()` and `window.set_visible(false)` without recreating the Wayland surface or process.

### 1.2 Umbriel Layer Rule Alignment
In `~/.config/umbriel/config.toml`:
```toml
[[layer_rule]]
match.namespace = "^kclip$"
blur = true
blur_optimized = false
blur_ignore_alpha = 0.1
```

---

## 2. Visual System & Gruvbox Dark Palette

kclip uses solid Gruvbox Dark surfaces aligned with the desktop theme:

| Element | Color Value | Description |
|:---|:---|:---|
| **Window Background** | `#282828` | Solid Gruvbox Dark `bg0` surface (`border-radius: 18px`) |
| **Window Border** | `#504945` | 1 px `bg2` outer perimeter |
| **Top Bar Divider** | `#3c3836` | 1 px horizontal rule below search |
| **Search Surface** | `#1d2021` | `bg0_hard` pill input with `#d4be98` cursor-glide caret |
| **Card Header Surface** | `#282828` | Header strip with kind icon, relative time, star, badge |
| **Card Content Surface** | `#32302f` | `bg0_soft` surface for card content preview |
| **Active Card Border** | `#b8bb26` | Gruvbox green focus border with inset glow |
| **Hover Card Surface** | `#3c3836` | Subtle `bg1` highlight on pointer hover |
| **Primary Text** | `#ebdbb2` / `#fbf1c7` | Gruvbox `fg1` / `fg0` |
| **Secondary Text** | `#a89984` / `#928374` | Muted text for timestamps & sizes |
| **Accent / Active Pill** | `#b8bb26` | Sliding capsule pill and focused border |

---

## 3. Component Hierarchy

```text
kclip-main-window (780 x 320 px, rounded 28px)
├── TopBar (height: 44px, padding: 8px 16px)
│   ├── SearchInput (icon, placeholder, text field, clear button)
│   └── FilterChips (All, Text, Links, Images, Files, Code, Colors)
└── HistoryCarousel (horizontal scroll view, height: 260px, padding: 12px 16px)
    ├── LazyHStack (spacing: 16px)
    │   ├── CardSlot (width: 200px, height: 200px)
    │   │   └── ClipCard [Selected: true/false]
    │   │       ├── CardHeader (height: 40px, top rounded 16px)
    │   │       │   ├── Left: SourceAppIcon (20px) + AppName (11pt) + RelativeTime (10pt)
    │   │       │   └── Right: TypeIcon (12pt) + PinnedIcon
    │   │       ├── CardContent (height: 160px, bottom rounded 16px)
    │   │       │   └── [TextCard | CodeCard | ImageCard | UrlCard | ColorCard | FileCard]
    │   │       ├── FocusBorder (2px stroke on active card)
    │   │       └── QuickPasteBadge (bottom-right pill: "#1")
    │   └── ... (additional cards)
    └── EmptyStateView (displayed if history or search result is empty)
```

---

## 4. Content Card Specializations

### 4.1 Plain Text Card
- Typography: 12 pt system font, line height 1.4.
- Max lines: 6 lines, tail truncated.
- Internal padding: 12 px.

### 4.2 Source Code Card
- Typography: 11 pt monospaced font (`JetBrains Mono` or system mono).
- Background: `#1E1E22`.
- Syntax highlighting: Tokenized spans via `syntect` into colored text elements.
- Bottom corner: Small language badge (e.g. `Rust`, `TypeScript`, `Python`, `JSON`).

### 4.3 Image Card
- Thumbnail: Centered, aspect-ratio preserved (`fit: contain`), rounded corners (4 px).
- Overlay badge: Image resolution (`1920 × 1080`) and format (`PNG`, `JPEG`).

### 4.4 URL / Link Card
- Top: Extracted domain name (`github.com`) in bold.
- Middle: Favicon / web icon and page title.
- Bottom: Sanitized URL string in secondary color.

### 4.5 Color Card
- Top 60%: Large solid color block displaying the exact color.
- Bottom 40%: HEX string (`#B8BB26`) in bold, RGB values `rgb(184, 187, 38)` in secondary text.

### 4.6 File List Card
- Top: File icon + primary file name.
- Middle: If multiple files, count pill (e.g. `+ 4 more files`).
- Bottom: Total size (e.g. `14.2 MB`).

---

## 5. Keyboard Navigation & Interaction Details

1. **Auto-focus**: Typing any printable character immediately directs input to the `SearchInput` without requiring explicit mouse clicks.
2. **Arrow Keys & Vim Navigation**:
   - `Left` / `h`: Move selection to the previous card. Automatically scrolls viewport to keep active card visible.
   - `Right` / `l`: Move selection to the next card.
3. **Execution**:
   - `Enter`: Triggers clipboard restoration of selected item, sends `window-focus-warp` or paste key event to target application, and closes kclip.
   - `Shift + Enter`: Restores selected item strictly as plain text (stripping HTML/rich formatting).
   - `Super + 1..9`: Direct quick paste of corresponding card number.
4. **Rich Preview**:
   - `Space`: Toggles attached preview popover showing full content.
5. **Dismissal**:
   - `Esc`: Closes window immediately.
   - Window loses focus (`focus-out`): Closes window.
