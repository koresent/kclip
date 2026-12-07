use app_core::ContentKind;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, DrawingArea, Entry, Fixed, Orientation, Overlay};

use crate::assets::svg_image;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterKind {
    All,
    Text,
    Code,
    Urls,
    Images,
    Audio,
    Video,
    Files,
    Colors,
}

impl FilterKind {
    pub const ALL: [FilterKind; 9] = [
        FilterKind::All,
        FilterKind::Text,
        FilterKind::Code,
        FilterKind::Urls,
        FilterKind::Images,
        FilterKind::Audio,
        FilterKind::Video,
        FilterKind::Files,
        FilterKind::Colors,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            FilterKind::All => "All",
            FilterKind::Text => "Text",
            FilterKind::Code => "Code",
            FilterKind::Urls => "Links",
            FilterKind::Images => "Images",
            FilterKind::Audio => "Audio",
            FilterKind::Video => "Video",
            FilterKind::Files => "Files",
            FilterKind::Colors => "Colors",
        }
    }

    pub fn matches(&self, kind: ContentKind) -> bool {
        match self {
            FilterKind::All => true,
            FilterKind::Text => kind == ContentKind::Text || kind == ContentKind::Html,
            FilterKind::Code => kind == ContentKind::Code,
            FilterKind::Urls => kind == ContentKind::Url,
            FilterKind::Images => kind == ContentKind::Image,
            FilterKind::Audio => kind == ContentKind::Audio,
            FilterKind::Video => kind == ContentKind::Video,
            FilterKind::Files => kind == ContentKind::Files,
            FilterKind::Colors => kind == ContentKind::Color,
        }
    }

    pub fn to_content_kind(&self) -> Option<ContentKind> {
        match self {
            FilterKind::All => None,
            FilterKind::Text => Some(ContentKind::Text),
            FilterKind::Code => Some(ContentKind::Code),
            FilterKind::Urls => Some(ContentKind::Url),
            FilterKind::Images => Some(ContentKind::Image),
            FilterKind::Audio => Some(ContentKind::Audio),
            FilterKind::Video => Some(ContentKind::Video),
            FilterKind::Files => Some(ContentKind::Files),
            FilterKind::Colors => Some(ContentKind::Color),
        }
    }
}

pub struct TopBarWidgets {
    pub root: GtkBox,
    pub search_box: GtkBox,
    pub search_entry: Entry,
    pub caret_area: DrawingArea,
    pub chips_box: GtkBox,
    pub chip_fixed: Fixed,
    pub chip_pill: GtkBox,
    pub chip_buttons: Vec<(FilterKind, Button)>,
}

pub fn build_top_bar() -> TopBarWidgets {
    let root = GtkBox::new(Orientation::Horizontal, 10);
    root.add_css_class("top-bar");
    root.set_valign(Align::Center);

    let search_box = GtkBox::new(Orientation::Horizontal, 6);
    search_box.add_css_class("search-box");
    search_box.set_valign(Align::Center);

    let search_icon = svg_image("search", 14);

    let search_overlay = Overlay::new();
    search_overlay.set_hexpand(true);
    search_overlay.set_valign(Align::Center);

    let search_entry = Entry::new();
    search_entry.add_css_class("search-entry");
    search_entry.set_placeholder_text(Some("Search history..."));
    search_entry.set_hexpand(true);
    search_entry.set_can_focus(false);
    search_entry.set_valign(Align::Center);

    let caret_area = DrawingArea::new();
    caret_area.set_can_target(false);
    caret_area.set_hexpand(true);
    caret_area.set_vexpand(true);

    search_overlay.set_child(Some(&search_entry));
    search_overlay.add_overlay(&caret_area);

    search_box.append(&search_icon);
    search_box.append(&search_overlay);
    root.append(&search_box);

    let chips_overlay = Overlay::new();
    chips_overlay.set_hexpand(true);
    chips_overlay.set_halign(Align::End);
    chips_overlay.set_valign(Align::Center);

    let chip_fixed = Fixed::new();
    chip_fixed.set_can_target(false);
    let chip_pill = GtkBox::new(Orientation::Horizontal, 0);
    chip_pill.add_css_class("chip-slider-pill");
    chip_pill.set_can_target(false);
    chip_fixed.put(&chip_pill, 0.0, 0.0);

    let chips_box = GtkBox::new(Orientation::Horizontal, 4);
    chips_box.set_valign(Align::Center);

    let mut chip_buttons = Vec::with_capacity(FilterKind::ALL.len());
    for filter in FilterKind::ALL {
        let btn = Button::with_label(filter.label());
        btn.add_css_class("filter-chip");
        btn.set_can_focus(false);
        btn.set_valign(Align::Center);
        if filter == FilterKind::All {
            btn.add_css_class("active");
        }
        chips_box.append(&btn);
        chip_buttons.push((filter, btn));
    }

    chips_overlay.set_child(Some(&chips_box));
    chips_overlay.add_overlay(&chip_fixed);

    root.append(&chips_overlay);

    TopBarWidgets {
        root,
        search_box,
        search_entry,
        caret_area,
        chips_box,
        chip_fixed,
        chip_pill,
        chip_buttons,
    }
}
