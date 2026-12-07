use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gtk4::{gdk, gdk_pixbuf, gio, glib, Image};

// Gruvbox Dark SVG icons
const SEARCH_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#d4be98" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
  <circle cx="6.5" cy="6.5" r="4.5"/>
  <path d="M10 10l4.2 4.2"/>
</svg>"##;

const PLAY_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="#ebdbb2">
  <polygon points="5,3 13,8 5,13"/>
</svg>"##;

const PAUSE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="#ebdbb2">
  <rect x="4" y="3" width="3" height="10" rx="1"/>
  <rect x="9" y="3" width="3" height="10" rx="1"/>
</svg>"##;

const GLOBE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#b8bb26" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
  <circle cx="8" cy="8" r="6.5"/>
  <line x1="1.5" y1="8" x2="14.5" y2="8"/>
  <ellipse cx="8" cy="8" rx="3.5" ry="6.5"/>
</svg>"##;

const FOLDER_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#8ec07c" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
  <path d="M2 3.5a1.5 1.5 0 011.5-1.5h3.2a1.5 1.5 0 011.06.44L9.3 4h4.2A1.5 1.5 0 0115 5.5v7a1.5 1.5 0 01-1.5 1.5h-11A1.5 1.5 0 011 12.5v-8A1.5 1.5 0 012 3.5z"/>
</svg>"##;

const IMAGE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#d3869b" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
  <rect x="2" y="2.5" width="12" height="11" rx="2"/>
  <circle cx="5.5" cy="5.5" r="1.2"/>
  <path d="M14 11l-3.5-4-3 3.5L5.5 9 2 12.5"/>
</svg>"##;

const AUDIO_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#fabd2f" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
  <circle cx="4.5" cy="11.5" r="2.5"/>
  <circle cx="11.5" cy="9.5" r="2.5"/>
  <path d="M7 11.5V3.5l7-2V9.5"/>
</svg>"##;

const VIDEO_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#d3869b" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
  <rect x="1.5" y="3" width="10" height="10" rx="2"/>
  <path d="M11.5 6.5l3-2v7l-3-2"/>
</svg>"##;

const CLIPBOARD_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#83a598" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
  <path d="M5.5 2.5h5A1.5 1.5 0 0112 4v9a1.5 1.5 0 01-1.5 1.5h-5A1.5 1.5 0 014 13V4a1.5 1.5 0 011.5-1.5z"/>
  <path d="M6 2a1 1 0 011-1h2a1 1 0 011 1v1H6V2z"/>
</svg>"##;

const STAR_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="#fabd2f">
  <polygon points="8,1.5 10,6 15,6.5 11.2,10 12.3,15 8,12.3 3.7,15 4.8,10 1,6.5 6,6"/>
</svg>"##;

thread_local! {
    static SVG_CACHE: RefCell<HashMap<(&'static str, i32), gdk::Texture>> = RefCell::new(HashMap::new());
    static THUMB_CACHE: RefCell<HashMap<PathBuf, gdk::Texture>> = RefCell::new(HashMap::new());
}

pub fn svg_bytes(name: &str) -> Option<&'static [u8]> {
    match name {
        "search" => Some(SEARCH_SVG.as_bytes()),
        "play" => Some(PLAY_SVG.as_bytes()),
        "pause" => Some(PAUSE_SVG.as_bytes()),
        "globe" => Some(GLOBE_SVG.as_bytes()),
        "folder" => Some(FOLDER_SVG.as_bytes()),
        "image" => Some(IMAGE_SVG.as_bytes()),
        "audio" => Some(AUDIO_SVG.as_bytes()),
        "video" => Some(VIDEO_SVG.as_bytes()),
        "clipboard" => Some(CLIPBOARD_SVG.as_bytes()),
        "star" => Some(STAR_SVG.as_bytes()),
        _ => None,
    }
}

pub fn svg_image(name: &'static str, size_px: i32) -> Image {
    let cached = SVG_CACHE.with(|cache| cache.borrow().get(&(name, size_px)).cloned());
    if let Some(texture) = cached {
        let img = Image::from_paintable(Some(&texture));
        img.set_pixel_size(size_px);
        return img;
    }

    let Some(raw) = svg_bytes(name) else {
        return Image::new();
    };
    let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_static(raw));
    let render_px = size_px * 2;
    match gdk_pixbuf::Pixbuf::from_stream_at_scale(
        &stream,
        render_px,
        render_px,
        true,
        gio::Cancellable::NONE,
    ) {
        Ok(pixbuf) => {
            let texture = gdk::Texture::for_pixbuf(&pixbuf);
            SVG_CACHE.with(|cache| {
                cache.borrow_mut().insert((name, size_px), texture.clone());
            });
            let img = Image::from_paintable(Some(&texture));
            img.set_pixel_size(size_px);
            img
        }
        Err(_) => Image::new(),
    }
}

pub fn cached_thumbnail_texture(path: &Path) -> Option<gdk::Texture> {
    if let Some(tex) = THUMB_CACHE.with(|c| c.borrow().get(path).cloned()) {
        return Some(tex);
    }
    let file = gio::File::for_path(path);
    let tex = gdk::Texture::from_file(&file).ok()?;
    THUMB_CACHE.with(|c| {
        let mut map = c.borrow_mut();
        if map.len() >= 256 {
            map.clear();
        }
        map.insert(path.to_path_buf(), tex.clone());
    });
    Some(tex)
}
