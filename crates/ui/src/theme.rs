pub struct Theme;

impl Theme {
    pub const WINDOW_WIDTH: i32 = 840;
    pub const WINDOW_HEIGHT: i32 = 276;
    pub const TOP_BAR_HEIGHT: i32 = 44;
    pub const CARD_WIDTH: i32 = 200;
    pub const CARD_HEIGHT: i32 = 200;
    pub const CARD_GAP: i32 = 14;
}

// Gruvbox Dark palette aligned with multibox theme.yaml
pub const STYLE_CSS: &str = r#"
window.kclip-window {
    background-color: transparent;
}

.kclip-root {
    background-color: #282828;
    border: 1px solid #504945;
    border-radius: 18px;
}

.top-bar {
    min-height: 44px;
    padding: 6px 14px;
    border-bottom: 1px solid #3c3836;
}

.search-box {
    background-color: #1d2021;
    border: 1px solid #504945;
    border-radius: 9999px;
    padding: 0 11px;
    min-height: 28px;
    min-width: 185px;
    transition: border-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
                background-color 150ms cubic-bezier(0.22, 1, 0.36, 1);
}

.search-box.focused {
    border-color: #b8bb26;
    background-color: #1d2021;
}

entry.search-entry {
    all: unset;
    color: #ebdbb2;
    font-size: 12px;
    min-height: 26px;
    padding: 0 4px;
    caret-color: transparent;
}

entry.search-entry placeholder {
    color: #a89984;
}

.chip-slider-pill {
    background-color: rgba(184, 187, 38, 0.20);
    border: 1px solid rgba(184, 187, 38, 0.65);
    border-radius: 9999px;
}

button.filter-chip {
    all: unset;
    background-color: #3c3836;
    border: 1px solid transparent;
    border-radius: 9999px;
    padding: 3px 8px;
    min-height: 0;
    min-width: 0;
    color: #a89984;
    font-size: 11px;
    font-weight: 500;
    transition: background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
                color 150ms cubic-bezier(0.22, 1, 0.36, 1);
}

button.filter-chip:hover {
    background-color: #504945;
    color: #ebdbb2;
}

button.filter-chip.active {
    background-color: transparent;
    border-color: transparent;
    color: #fbf1c7;
    font-weight: 600;
}

.carousel-scroll {
    background: transparent;
    min-height: 232px;
}

.carousel-scroll scrollbar {
    background: transparent;
    border: none;
    margin: 0 14px 4px 14px;
    min-height: 4px;
}

.carousel-scroll scrollbar trough {
    background: transparent;
    border: none;
    min-height: 4px;
}

.carousel-scroll scrollbar slider {
    background-color: rgba(212, 190, 152, 0.25);
    border: none;
    border-radius: 9999px;
    min-height: 3px;
    min-width: 28px;
    margin: 0;
    transition: background-color 150ms ease;
}

.carousel-scroll scrollbar slider:hover {
    background-color: rgba(184, 187, 38, 0.65);
}

.carousel-box {
    padding: 12px 16px;
}

.empty-state {
    color: #a89984;
    font-size: 13px;
}

.card {
    background-color: #32302f;
    border: 1px solid #504945;
    border-radius: 12px;
    min-width: 200px;
    min-height: 200px;
    transition: background-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
                border-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
                box-shadow 150ms cubic-bezier(0.22, 1, 0.36, 1);
}

.card:hover {
    background-color: #3c3836;
    border-color: #7c6f64;
}

.card.selected {
    background-color: #3c3836;
    border-color: #b8bb26;
    box-shadow: inset 0 0 0 1px rgba(184, 187, 38, 0.65),
                0 0 12px rgba(184, 187, 38, 0.16);
}

.card-header {
    background-color: #282828;
    border-top-left-radius: 11px;
    border-top-right-radius: 11px;
    min-height: 34px;
    padding: 0 10px;
}

.card-body {
    padding: 8px 10px;
}

.kind-label {
    font-size: 10px;
    font-weight: 700;
}

.kind-text { color: #83a598; }
.kind-url { color: #b8bb26; }
.kind-code { color: #fe8019; }
.kind-image { color: #d3869b; }
.kind-color { color: #fb4934; }
.kind-files { color: #8ec07c; }
.kind-audio { color: #fabd2f; }
.kind-video { color: #d3869b; }

.time-label {
    color: #928374;
    font-size: 10px;
}

.quick-badge {
    background-color: rgba(60, 56, 54, 0.85);
    border: 1px solid rgba(146, 131, 116, 0.45);
    border-radius: 6px;
    color: #ebdbb2;
    font-size: 10px;
    font-weight: 700;
    padding: 1px 6px;
    min-height: 0;
}

.card-text {
    color: #ebdbb2;
    font-size: 11px;
}

.card-code {
    background-color: #1d2021;
    border-radius: 8px;
    padding: 6px;
    color: #ebdbb2;
    font-family: monospace;
    font-size: 10px;
}

.card-title {
    color: #fbf1c7;
    font-size: 12px;
    font-weight: 600;
}

.card-subtitle {
    color: #a89984;
    font-size: 10px;
}

.color-swatch {
    border-radius: 10px;
    border: 1px solid rgba(146, 131, 116, 0.45);
    min-height: 76px;
}

button.media-btn {
    all: unset;
    background-color: rgba(80, 73, 69, 0.65);
    border-radius: 9999px;
    min-width: 32px;
    min-height: 32px;
    color: #ebdbb2;
    transition: background-color 150ms ease;
}

button.media-btn:hover {
    background-color: rgba(184, 187, 38, 0.35);
}

.media-progress trough {
    background-color: rgba(80, 73, 69, 0.55);
    border-radius: 3px;
    min-height: 4px;
}

.media-progress progress {
    background-color: #b8bb26;
    border-radius: 3px;
    min-height: 4px;
}

.overlay-backdrop {
    background-color: rgba(29, 32, 33, 0.80);
    border-radius: 18px;
}

.overlay-panel {
    background-color: rgba(40, 40, 40, 0.96);
    border: 1px solid #504945;
    border-radius: 14px;
    padding: 16px 20px;
}

.overlay-title {
    color: #fbf1c7;
    font-size: 14px;
    font-weight: 700;
}

.overlay-row {
    color: #d5c4a1;
    font-size: 12px;
}

.open-with-item {
    background-color: rgba(60, 56, 54, 0.65);
    border-radius: 8px;
    padding: 6px 12px;
    color: #ebdbb2;
    font-size: 12px;
    transition: background-color 120ms ease;
}

.open-with-item.selected {
    background-color: #b8bb26;
    color: #1d2021;
    font-weight: 700;
}
"#;

pub fn format_relative_time(epoch_ms: i64) -> String {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(epoch_ms);

    let diff_secs = (now_ms - epoch_ms).max(0) / 1000;

    if diff_secs < 45 {
        "Just now".to_string()
    } else if diff_secs < 3600 {
        let mins = (diff_secs / 60).max(1);
        format!("{}m ago", mins)
    } else if diff_secs < 86400 {
        let hours = diff_secs / 3600;
        format!("{}h ago", hours)
    } else {
        let days = diff_secs / 86400;
        format!("{}d ago", days)
    }
}
