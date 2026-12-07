use std::path::{Path, PathBuf};
use std::rc::Rc;

use app_core::ContentKind;
use content::ClipboardItem;
use gtk4::prelude::*;
use gtk4::{
    pango, Align, Box as GtkBox, Button, ContentFit, CssProvider, GestureClick, Label,
    Orientation, Overflow, Overlay, Picture, ProgressBar,
};

use crate::assets::{cached_thumbnail_texture, svg_image};
use crate::theme::{format_relative_time, Theme};

pub struct CardParams<'a> {
    pub item: &'a ClipboardItem,
    pub is_selected: bool,
    pub quick_paste_num: Option<usize>,
    pub text_scroll_line: usize,
    pub is_playing: bool,
    pub is_paused: bool,
    pub media_pos: f64,
    pub media_dur: f64,
    pub on_select: Rc<dyn Fn()>,
    pub on_toggle_media: Rc<dyn Fn()>,
}

fn kind_css_class(kind: ContentKind) -> &'static str {
    match kind {
        ContentKind::Text | ContentKind::Html => "kind-text",
        ContentKind::Url => "kind-url",
        ContentKind::Code => "kind-code",
        ContentKind::Image => "kind-image",
        ContentKind::Color => "kind-color",
        ContentKind::Files => "kind-files",
        ContentKind::Audio => "kind-audio",
        ContentKind::Video => "kind-video",
        ContentKind::Binary => "kind-files",
    }
}

fn kind_icon_name(kind: ContentKind) -> &'static str {
    match kind {
        ContentKind::Url => "globe",
        ContentKind::Files => "folder",
        ContentKind::Image => "image",
        ContentKind::Audio => "audio",
        ContentKind::Video => "video",
        _ => "clipboard",
    }
}

fn bound_lines(text: &str, skip_lines: usize, max_lines: usize, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, line) in text.lines().skip(skip_lines).take(max_lines).enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let remaining = max_chars.saturating_sub(out.len());
        if remaining == 0 {
            break;
        }
        let truncated: String = line.chars().take(remaining).collect();
        out.push_str(&truncated);
    }
    if out.is_empty() {
        text.chars().take(max_chars).collect()
    } else {
        out
    }
}

fn thumbnails_dir() -> PathBuf {
    directories::ProjectDirs::from("com", "koresent", "kclip")
        .map(|d| d.data_dir().join("thumbnails"))
        .unwrap_or_else(|| PathBuf::from("/home/koresent/.local/share/kclip/thumbnails"))
}

/// Wraps a Picture in an Overlay with a fixed-size placeholder so GTK never
/// expands the card width or height beyond 200x200 for large images.
fn build_bounded_picture(path: &Path, width: i32, height: i32, fit: ContentFit) -> Overlay {
    let frame = Overlay::new();
    frame.set_size_request(width, height);
    frame.set_hexpand(false);
    frame.set_vexpand(false);
    frame.set_halign(Align::Center);
    frame.set_valign(Align::Center);
    frame.set_overflow(Overflow::Hidden);

    let placeholder = GtkBox::new(Orientation::Vertical, 0);
    placeholder.set_size_request(width, height);
    frame.set_child(Some(&placeholder));

    let pic = match cached_thumbnail_texture(path) {
        Some(tex) => Picture::for_paintable(&tex),
        None => Picture::for_filename(path),
    };
    pic.set_content_fit(fit);
    pic.set_can_shrink(true);
    pic.set_halign(Align::Fill);
    pic.set_valign(Align::Fill);
    frame.add_overlay(&pic);

    frame
}

pub fn build_card(params: CardParams<'_>) -> GtkBox {
    let item = params.item;
    let card = GtkBox::new(Orientation::Vertical, 0);
    card.add_css_class("card");
    if params.is_selected {
        card.add_css_class("selected");
    }
    card.set_size_request(Theme::CARD_WIDTH, Theme::CARD_HEIGHT);
    card.set_hexpand(false);
    card.set_vexpand(false);
    card.set_overflow(Overflow::Hidden);

    // Click to select and paste
    let gesture = GestureClick::new();
    let on_select = params.on_select;
    gesture.connect_released(move |_, _, _, _| {
        on_select();
    });
    card.add_controller(gesture);

    // Header
    let header = GtkBox::new(Orientation::Horizontal, 6);
    header.add_css_class("card-header");
    header.set_size_request(Theme::CARD_WIDTH, 34);
    header.set_valign(Align::Start);

    let icon = svg_image(kind_icon_name(item.kind), 13);
    icon.set_valign(Align::Center);

    let kind_lbl = Label::new(Some(item.kind.label()));
    kind_lbl.add_css_class("kind-label");
    kind_lbl.add_css_class(kind_css_class(item.kind));
    kind_lbl.set_valign(Align::Center);

    let time_str = format_relative_time(item.last_used_at);
    let time_lbl = Label::new(Some(&time_str));
    time_lbl.add_css_class("time-label");
    time_lbl.set_hexpand(true);
    time_lbl.set_halign(Align::Start);
    time_lbl.set_valign(Align::Center);
    time_lbl.set_ellipsize(pango::EllipsizeMode::End);

    header.append(&icon);
    header.append(&kind_lbl);
    header.append(&time_lbl);

    if item.is_favorite {
        let star = svg_image("star", 12);
        star.set_valign(Align::Center);
        header.append(&star);
    }

    if let Some(num) = params.quick_paste_num {
        let badge = Label::new(Some(&num.to_string()));
        badge.add_css_class("quick-badge");
        badge.set_valign(Align::Center);
        badge.set_halign(Align::Center);
        header.append(&badge);
    }

    card.append(&header);

    // Body
    let body = GtkBox::new(Orientation::Vertical, 6);
    body.add_css_class("card-body");
    body.set_vexpand(true);
    body.set_hexpand(false);
    body.set_overflow(Overflow::Hidden);

    match item.kind {
        ContentKind::Image => {
            let thumb_path = item
                .metadata
                .preview_text
                .as_ref()
                .map(PathBuf::from)
                .filter(|p| p.exists())
                .unwrap_or_else(|| thumbnails_dir().join(format!("{}.png", item.hash)));

            if thumb_path.exists() {
                let frame = build_bounded_picture(&thumb_path, 178, 122, ContentFit::Contain);
                body.append(&frame);
            } else {
                let lbl = Label::new(Some("Image"));
                lbl.add_css_class("card-subtitle");
                lbl.set_vexpand(true);
                body.append(&lbl);
            }

            if let (Some(w), Some(h)) = (item.metadata.img_width, item.metadata.img_height) {
                let dims = Label::new(Some(&format!("{}×{}", w, h)));
                dims.add_css_class("card-subtitle");
                dims.set_halign(Align::End);
                dims.set_valign(Align::End);
                body.append(&dims);
            }
        }
        ContentKind::Color => {
            let color_val = item
                .metadata
                .preview_text
                .as_deref()
                .unwrap_or("#000000")
                .trim();

            let swatch = GtkBox::new(Orientation::Vertical, 0);
            swatch.add_css_class("color-swatch");
            swatch.set_vexpand(true);
            let provider = CssProvider::new();
            provider.load_from_string(&format!(
                ".color-swatch {{ background-color: {}; }}",
                color_val
            ));
            #[allow(deprecated)]
            swatch
                .style_context()
                .add_provider(&provider, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);

            let lbl = Label::new(Some(color_val));
            lbl.add_css_class("card-title");
            lbl.set_max_width_chars(20);
            lbl.set_ellipsize(pango::EllipsizeMode::End);
            lbl.set_halign(Align::Start);

            body.append(&swatch);
            body.append(&lbl);
        }
        ContentKind::Url => {
            let url_text = item.metadata.preview_text.as_deref().unwrap_or("");
            let title_str = item
                .metadata
                .title
                .as_deref()
                .filter(|t| !t.is_empty())
                .unwrap_or(url_text);

            let thumb_path = thumbnails_dir().join(format!("{}.png", item.hash));
            if thumb_path.exists() {
                let frame = build_bounded_picture(&thumb_path, 178, 86, ContentFit::Cover);
                body.append(&frame);
            }

            let title = Label::new(Some(title_str));
            title.add_css_class("card-title");
            title.set_xalign(0.0);
            title.set_wrap(true);
            title.set_wrap_mode(pango::WrapMode::WordChar);
            title.set_max_width_chars(22);
            title.set_lines(2);
            title.set_ellipsize(pango::EllipsizeMode::End);
            body.append(&title);

            let sub = Label::new(Some(url_text));
            sub.add_css_class("card-subtitle");
            sub.set_xalign(0.0);
            sub.set_max_width_chars(24);
            sub.set_ellipsize(pango::EllipsizeMode::End);
            body.append(&sub);
        }
        ContentKind::Audio | ContentKind::Video => {
            let title_str = item
                .metadata
                .title
                .as_deref()
                .or(item.metadata.preview_text.as_deref())
                .unwrap_or("Media");

            let thumb_path = thumbnails_dir().join(format!("{}.png", item.hash));
            if item.kind == ContentKind::Video && thumb_path.exists() {
                let frame = build_bounded_picture(&thumb_path, 178, 84, ContentFit::Cover);
                body.append(&frame);
            }

            let controls = GtkBox::new(Orientation::Horizontal, 8);
            controls.set_valign(Align::Center);

            let play_btn = Button::new();
            play_btn.add_css_class("media-btn");
            play_btn.set_can_focus(false);
            let icon_name = if params.is_playing && !params.is_paused {
                "pause"
            } else {
                "play"
            };
            play_btn.set_child(Some(&svg_image(icon_name, 14)));

            let on_toggle_media = params.on_toggle_media;
            play_btn.connect_clicked(move |_| {
                on_toggle_media();
            });

            let title = Label::new(Some(title_str));
            title.add_css_class("card-title");
            title.set_xalign(0.0);
            title.set_hexpand(true);
            title.set_max_width_chars(16);
            title.set_ellipsize(pango::EllipsizeMode::End);

            controls.append(&play_btn);
            controls.append(&title);
            body.append(&controls);

            let progress = ProgressBar::new();
            progress.add_css_class("media-progress");
            let frac = if params.media_dur > 0.0 {
                (params.media_pos / params.media_dur).clamp(0.0, 1.0)
            } else {
                0.0
            };
            progress.set_fraction(frac);
            body.append(&progress);
        }
        ContentKind::Files => {
            let preview = item.metadata.preview_text.as_deref().unwrap_or("");
            let text = bound_lines(preview, params.text_scroll_line, 6, 320);
            let lbl = Label::new(Some(&text));
            lbl.add_css_class("card-text");
            lbl.set_xalign(0.0);
            lbl.set_yalign(0.0);
            lbl.set_wrap(true);
            lbl.set_wrap_mode(pango::WrapMode::WordChar);
            lbl.set_max_width_chars(24);
            lbl.set_ellipsize(pango::EllipsizeMode::End);
            lbl.set_lines(6);
            body.append(&lbl);
        }
        ContentKind::Code => {
            let preview = item.metadata.preview_text.as_deref().unwrap_or("");
            let text = bound_lines(preview, params.text_scroll_line, 8, 420);
            let lbl = Label::new(Some(&text));
            lbl.add_css_class("card-code");
            lbl.set_xalign(0.0);
            lbl.set_yalign(0.0);
            lbl.set_vexpand(true);
            lbl.set_hexpand(true);
            lbl.set_wrap(true);
            lbl.set_wrap_mode(pango::WrapMode::WordChar);
            lbl.set_max_width_chars(26);
            lbl.set_ellipsize(pango::EllipsizeMode::End);
            lbl.set_lines(8);
            body.append(&lbl);
        }
        ContentKind::Text | ContentKind::Html | ContentKind::Binary => {
            let preview = item.metadata.preview_text.as_deref().unwrap_or("");
            let text = bound_lines(preview, params.text_scroll_line, 7, 420);
            let lbl = Label::new(Some(&text));
            lbl.add_css_class("card-text");
            lbl.set_xalign(0.0);
            lbl.set_yalign(0.0);
            lbl.set_vexpand(true);
            lbl.set_wrap(true);
            lbl.set_wrap_mode(pango::WrapMode::WordChar);
            lbl.set_max_width_chars(24);
            lbl.set_ellipsize(pango::EllipsizeMode::End);
            lbl.set_lines(7);
            body.append(&lbl);
        }
    }

    card.append(&body);
    card
}
