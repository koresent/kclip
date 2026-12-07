use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app_core::ContentKind;
use content::ClipboardItem;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, CssProvider, DrawingArea,
    EventControllerKey, EventControllerScroll, EventControllerScrollFlags, Fixed, GestureClick,
    Label, Orientation, Overlay, PolicyType, PropagationPhase, ScrolledWindow,
};
use gtk4_layer_shell::{KeyboardMode, Layer, LayerShell};
use kclip_config::AppConfig;
use storage::Database;
use tracing::{error, info};

use crate::card::{build_card, CardParams};
use crate::launcher::{self, AppChoice};
use crate::player::MediaPlayer;
use crate::theme::{Theme, STYLE_CSS};
use crate::top_bar::{build_top_bar, FilterKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiEvent {
    Toggle,
    Show,
    Hide,
    HistoryUpdated,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    Normal,
    Search,
    Help,
    OpenWith,
}

struct UiState {
    db: Arc<Mutex<Database>>,
    on_paste: Arc<dyn Fn(i64) + Send + Sync>,
    search_query: String,
    active_filter: FilterKind,
    selected_index: usize,
    text_scroll_lines: HashMap<String, usize>,
    items: Vec<ClipboardItem>,
    mode: AppMode,
    media_player: MediaPlayer,
    open_with_apps: Vec<AppChoice>,
    open_with_selected: usize,
    dirty: bool,
    suppress_search_signal: bool,
}

impl UiState {
    fn refresh_items(&mut self) {
        let loaded = {
            let db_lock = match self.db.lock() {
                Ok(db) => db,
                Err(e) => {
                    error!("Failed to lock database: {}", e);
                    return;
                }
            };

            let raw = if self.search_query.trim().is_empty() {
                db_lock.list_items(20, 0).unwrap_or_default()
            } else {
                db_lock.search_items(&self.search_query, 20).unwrap_or_default()
            };

            if self.active_filter == FilterKind::All {
                raw
            } else {
                raw.into_iter()
                    .filter(|item| self.active_filter.matches(item.kind))
                    .collect()
            }
        };

        self.items = loaded;
        if self.selected_index >= self.items.len() {
            self.selected_index = self.items.len().saturating_sub(1);
        }
        self.dirty = false;
    }
}

#[derive(Clone, Copy)]
struct CaretGlide {
    prev_x: f64,
    cur_x: f64,
    start_us: i64,
}

#[derive(Clone, Copy)]
struct ChipPillAnim {
    cur_x: f64,
    cur_w: f64,
    target_x: f64,
    target_w: f64,
    height: f64,
    initialized: bool,
}

struct UiRefs {
    window: ApplicationWindow,
    root_box: GtkBox,
    search_box: GtkBox,
    search_entry: gtk4::Entry,
    caret_area: DrawingArea,
    caret_glide: Cell<CaretGlide>,
    chips_box: GtkBox,
    chip_fixed: Fixed,
    chip_pill: GtkBox,
    chip_pill_anim: Cell<ChipPillAnim>,
    chip_buttons: Vec<(FilterKind, gtk4::Button)>,
    scroll: ScrolledWindow,
    cards_box: GtkBox,
    card_widgets: RefCell<Vec<GtkBox>>,
    target_scroll_x: Cell<f64>,
    rendered_selected: Cell<usize>,
    help_overlay: GtkBox,
    open_with_overlay: GtkBox,
    open_with_list: GtkBox,
}

fn measure_caret_x(entry: &gtk4::Entry) -> f64 {
    let text = entry.text();
    let pos = entry.position().max(0) as usize;
    let prefix: String = text.chars().take(pos).collect();
    let layout = entry.create_pango_layout(Some(&prefix));
    let (w, _) = layout.pixel_size();
    (w as f64) + 4.0
}

fn trigger_caret_glide(refs: &UiRefs) {
    let next_x = measure_caret_x(&refs.search_entry);
    let mut glide = refs.caret_glide.get();
    if (next_x - glide.cur_x).abs() > 0.5 {
        glide.prev_x = glide.cur_x;
        glide.cur_x = next_x;
        glide.start_us = glib::monotonic_time();
        refs.caret_glide.set(glide);
    }
    refs.caret_area.queue_draw();
}

fn update_chip_pill_target(refs: &UiRefs, active_filter: FilterKind) {
    for (kind, btn) in &refs.chip_buttons {
        if *kind == active_filter {
            if let Some(bounds) = btn.compute_bounds(&refs.chips_box) {
                let mut anim = refs.chip_pill_anim.get();
                let x = bounds.x() as f64;
                let w = bounds.width() as f64;
                let h = bounds.height() as f64;
                if w > 1.0 {
                    if !anim.initialized {
                        anim.cur_x = x;
                        anim.cur_w = w;
                        anim.initialized = true;
                    }
                    anim.target_x = x;
                    anim.target_w = w;
                    anim.height = h;
                    refs.chip_pill_anim.set(anim);
                }
            }
            break;
        }
    }
}

fn fade_in_widget(widget: &impl IsA<gtk4::Widget>, from_opacity: f64, duration_us: f64) {
    widget.set_opacity(from_opacity);
    let start_us = Cell::new(None::<i64>);
    widget.add_tick_callback(move |w, clock| {
        let now = clock.frame_time();
        let t0 = match start_us.get() {
            Some(t) => t,
            None => {
                start_us.set(Some(now));
                now
            }
        };
        let elapsed = (now - t0).max(0) as f64 / duration_us;
        if elapsed >= 1.0 {
            w.set_opacity(1.0);
            glib::ControlFlow::Break
        } else {
            let ease = 1.0 - (1.0 - elapsed).powi(3);
            w.set_opacity(from_opacity + (1.0 - from_opacity) * ease);
            glib::ControlFlow::Continue
        }
    });
}

fn scroll_target_for_index(refs: &UiRefs, selected_idx: usize, total_items: usize) {
    if total_items == 0 {
        refs.target_scroll_x.set(0.0);
        return;
    }
    let adj = refs.scroll.hadjustment();
    let card_pitch = (Theme::CARD_WIDTH + Theme::CARD_GAP) as f64;
    let card_x = 16.0 + (selected_idx as f64) * card_pitch;
    let card_right = card_x + Theme::CARD_WIDTH as f64 + 16.0;
    let page_w = adj.page_size().max(Theme::WINDOW_WIDTH as f64);
    let current = refs.target_scroll_x.get();
    let max_scroll = (adj.upper() - page_w).max(0.0);

    if card_x < current + 16.0 {
        refs.target_scroll_x.set((card_x - 16.0).clamp(0.0, max_scroll));
    } else if card_right > current + page_w {
        refs.target_scroll_x.set((card_right - page_w).clamp(0.0, max_scroll));
    }
}

fn update_selection_only(state: &Rc<RefCell<UiState>>, refs: &Rc<UiRefs>) {
    let (mode, selected_idx, total_items) = {
        let st = state.borrow();
        (st.mode, st.selected_index, st.items.len())
    };

    if mode == AppMode::Search {
        refs.search_box.add_css_class("focused");
        refs.search_entry.set_can_focus(true);
    } else {
        refs.search_box.remove_css_class("focused");
        refs.search_entry.set_can_focus(false);
    }
    refs.caret_area.queue_draw();

    let prev_idx = refs.rendered_selected.get();
    if prev_idx != selected_idx {
        let cards = refs.card_widgets.borrow();
        if let Some(old_card) = cards.get(prev_idx) {
            old_card.remove_css_class("selected");
        }
        if let Some(new_card) = cards.get(selected_idx) {
            new_card.add_css_class("selected");
        }
        refs.rendered_selected.set(selected_idx);
    }

    scroll_target_for_index(refs, selected_idx, total_items);
    refs.help_overlay.set_visible(mode == AppMode::Help);
    refs.open_with_overlay.set_visible(mode == AppMode::OpenWith);
}

fn rebuild_ui(state: &Rc<RefCell<UiState>>, refs: &Rc<UiRefs>) {
    let st = state.borrow();

    // Update search focus styling
    if st.mode == AppMode::Search {
        refs.search_box.add_css_class("focused");
        refs.search_entry.set_can_focus(true);
    } else {
        refs.search_box.remove_css_class("focused");
        refs.search_entry.set_can_focus(false);
    }
    refs.caret_area.queue_draw();

    // Update active filter chip
    let active_filter = st.active_filter;
    for (kind, btn) in &refs.chip_buttons {
        if *kind == active_filter {
            btn.add_css_class("active");
        } else {
            btn.remove_css_class("active");
        }
    }
    update_chip_pill_target(refs, active_filter);

    // Clear existing cards
    while let Some(child) = refs.cards_box.first_child() {
        refs.cards_box.remove(&child);
    }
    let mut new_cards = Vec::with_capacity(st.items.len());

    if st.items.is_empty() {
        let empty = Label::new(Some("No matching clipboard items"));
        empty.add_css_class("empty-state");
        empty.set_hexpand(true);
        empty.set_vexpand(true);
        empty.set_halign(Align::Center);
        empty.set_valign(Align::Center);
        refs.cards_box.append(&empty);
    } else {
        for (idx, item) in st.items.iter().enumerate() {
            let is_selected = idx == st.selected_index;
            let quick_paste_num = if idx < 9 { Some(idx + 1) } else { None };
            let scroll_line = st.text_scroll_lines.get(&item.hash).copied().unwrap_or(0);
            let is_this_playing =
                st.media_player.is_playing && st.media_player.current_item_hash.as_deref() == Some(&item.hash);

            let state_paste = state.clone();
            let refs_paste = refs.clone();
            let on_select: Rc<dyn Fn()> = Rc::new(move || {
                select_and_paste(&state_paste, &refs_paste, idx);
            });

            let state_media = state.clone();
            let refs_media = refs.clone();
            let on_toggle_media: Rc<dyn Fn()> = Rc::new(move || {
                toggle_media(&state_media, &refs_media, idx);
            });

            let card = build_card(CardParams {
                item,
                is_selected,
                quick_paste_num,
                text_scroll_line: scroll_line,
                is_playing: is_this_playing,
                is_paused: st.media_player.is_paused,
                media_pos: st.media_player.position,
                media_dur: st.media_player.duration,
                on_select,
                on_toggle_media,
            });
            refs.cards_box.append(&card);
            new_cards.push(card);
        }
    }
    *refs.card_widgets.borrow_mut() = new_cards;
    refs.rendered_selected.set(st.selected_index);

    // Update smooth scroll target to keep selected card in view
    let selected_idx = st.selected_index;
    let total_items = st.items.len();
    drop(st);

    scroll_target_for_index(refs, selected_idx, total_items);

    // Help & OpenWith overlays
    let st = state.borrow();
    refs.help_overlay.set_visible(st.mode == AppMode::Help);
    refs.open_with_overlay.set_visible(st.mode == AppMode::OpenWith);

    if st.mode == AppMode::OpenWith {
        while let Some(child) = refs.open_with_list.first_child() {
            refs.open_with_list.remove(&child);
        }
        for (idx, app) in st.open_with_apps.iter().enumerate() {
            let row = Label::new(Some(&app.display_name));
            row.add_css_class("open-with-item");
            if idx == st.open_with_selected {
                row.add_css_class("selected");
            }
            row.set_xalign(0.0);

            let gesture = gtk4::GestureClick::new();
            let state_click = state.clone();
            let refs_click = refs.clone();
            let desktop_id = app.desktop_id.clone();
            gesture.connect_released(move |_, _, _, _| {
                {
                    let st = state_click.borrow();
                    if let Some(item) = st.items.get(st.selected_index) {
                        let _ = launcher::open_item_with_app(item, &desktop_id);
                    }
                }
                hide_window(&state_click, &refs_click);
            });
            row.add_controller(gesture);
            refs.open_with_list.append(&row);
        }
    }
}

fn show_window(state: &Rc<RefCell<UiState>>, refs: &Rc<UiRefs>) {
    {
        let mut st = state.borrow_mut();
        st.mode = AppMode::Normal;
        st.selected_index = 0;
        st.search_query.clear();
        st.suppress_search_signal = true;
        refs.search_entry.set_text("");
        st.suppress_search_signal = false;
        st.refresh_items();
    }
    rebuild_ui(state, refs);
    refs.target_scroll_x.set(0.0);
    refs.scroll.hadjustment().set_value(0.0);
    refs.window.present();
    if let Some(surface) = refs.window.surface() {
        surface.set_opaque_region(None);
    }
    refs.window.grab_focus();
    fade_in_widget(&refs.root_box, 0.0, 120_000.0);
    let refs_pill = refs.clone();
    glib::idle_add_local_once(move || {
        update_chip_pill_target(&refs_pill, FilterKind::All);
    });
}

fn hide_window(state: &Rc<RefCell<UiState>>, refs: &Rc<UiRefs>) {
    {
        let mut st = state.borrow_mut();
        st.media_player.stop();
        st.mode = AppMode::Normal;
    }
    refs.window.set_visible(false);
}

fn select_and_paste(state: &Rc<RefCell<UiState>>, refs: &Rc<UiRefs>, index: usize) {
    let paste_info = {
        let mut st = state.borrow_mut();
        st.media_player.stop();
        st.items.get(index).and_then(|item| item.id).map(|id| (id, st.on_paste.clone()))
    };
    if let Some((id, on_paste)) = paste_info {
        info!("Selecting and pasting item #{}", id);
        on_paste(id);
    }
    hide_window(state, refs);
}

fn toggle_media(state: &Rc<RefCell<UiState>>, refs: &Rc<UiRefs>, index: usize) {
    {
        let mut st = state.borrow_mut();
        if let Some(item) = st.items.get(index).cloned() {
            if item.kind == ContentKind::Audio || item.kind == ContentKind::Video {
                if let Some(path) = launcher::resolve_or_dump_item(&item) {
                    st.media_player.play(&path, item.hash);
                }
            }
        }
    }
    rebuild_ui(state, refs);
}

fn set_filter(state: &Rc<RefCell<UiState>>, refs: &Rc<UiRefs>, filter: FilterKind) {
    let changed = {
        let mut st = state.borrow_mut();
        if st.active_filter != filter {
            st.active_filter = filter;
            st.selected_index = 0;
            st.refresh_items();
            true
        } else {
            false
        }
    };
    if changed {
        rebuild_ui(state, refs);
        refs.target_scroll_x.set(0.0);
        fade_in_widget(&refs.cards_box, 0.25, 110_000.0);
    }
}

fn cycle_filter(state: &Rc<RefCell<UiState>>, refs: &Rc<UiRefs>, delta: isize) {
    let next = {
        let st = state.borrow();
        let cur = FilterKind::ALL
            .iter()
            .position(|f| *f == st.active_filter)
            .unwrap_or(0) as isize;
        let total = FilterKind::ALL.len() as isize;
        FilterKind::ALL[((cur + delta).rem_euclid(total)) as usize]
    };
    set_filter(state, refs, next);
}

fn build_help_overlay() -> GtkBox {
    let backdrop = GtkBox::new(Orientation::Vertical, 0);
    backdrop.add_css_class("overlay-backdrop");
    backdrop.set_hexpand(true);
    backdrop.set_vexpand(true);
    backdrop.set_halign(Align::Fill);
    backdrop.set_valign(Align::Fill);
    backdrop.set_visible(false);

    let panel = GtkBox::new(Orientation::Vertical, 6);
    panel.add_css_class("overlay-panel");
    panel.set_halign(Align::Center);
    panel.set_valign(Align::Center);
    panel.set_vexpand(true);

    let title = Label::new(Some("Keyboard Shortcuts"));
    title.add_css_class("overlay-title");
    title.set_xalign(0.0);
    panel.append(&title);

    let lines = [
        "h / l / Left / Right   Navigate cards   |  1-9  Quick paste",
        "Tab / Shift+Tab / H/L  Cycle filters    |  / i  Search mode",
        "Enter  Paste & hide    |  Space/p Play  |  s    Favorite",
        "o      Open default    |  Shift+O With  |  x/d  Delete",
        "J / K  Scroll text     |  Esc     Hide / Exit mode",
    ];
    for line in lines {
        let lbl = Label::new(Some(line));
        lbl.add_css_class("overlay-row");
        lbl.set_xalign(0.0);
        panel.append(&lbl);
    }

    backdrop.append(&panel);
    backdrop
}

fn build_open_with_overlay() -> (GtkBox, GtkBox) {
    let backdrop = GtkBox::new(Orientation::Vertical, 0);
    backdrop.add_css_class("overlay-backdrop");
    backdrop.set_hexpand(true);
    backdrop.set_vexpand(true);
    backdrop.set_visible(false);

    let panel = GtkBox::new(Orientation::Vertical, 8);
    panel.add_css_class("overlay-panel");
    panel.set_halign(Align::Center);
    panel.set_valign(Align::Center);
    panel.set_vexpand(true);
    panel.set_size_request(300, -1);

    let title = Label::new(Some("Open With..."));
    title.add_css_class("overlay-title");
    title.set_xalign(0.0);
    panel.append(&title);

    let list = GtkBox::new(Orientation::Vertical, 4);
    panel.append(&list);
    backdrop.append(&panel);

    (backdrop, list)
}

pub fn run_resident_ui(
    config: AppConfig,
    db: Arc<Mutex<Database>>,
    event_rx: async_channel::Receiver<UiEvent>,
    on_paste: Arc<dyn Fn(i64) + Send + Sync>,
) -> Result<(), Box<dyn std::error::Error>> {
    let app = Application::builder()
        .application_id("com.koresent.kclip")
        .build();

    let start_hidden = config.app.start_hidden;
    let event_rx_cell = RefCell::new(Some(event_rx));

    app.connect_activate(move |app| {
        if !app.windows().is_empty() {
            return;
        }

        if let Some(display) = gdk::Display::default() {
            let provider = CssProvider::new();
            provider.load_from_string(STYLE_CSS);
            gtk4::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        let window = ApplicationWindow::builder()
            .application(app)
            .title("kclip")
            .default_width(Theme::WINDOW_WIDTH)
            .default_height(Theme::WINDOW_HEIGHT)
            .resizable(false)
            .decorated(false)
            .build();
        window.add_css_class("kclip-window");

        // Configure native Wayland layer-shell top layer (so compositor blur applies)
        window.init_layer_shell();
        window.set_layer(Layer::Top);
        window.set_namespace(Some("kclip"));
        window.set_keyboard_mode(KeyboardMode::Exclusive);
        window.connect_realize(|w| {
            if let Some(surface) = w.surface() {
                surface.set_opaque_region(None);
            }
        });

        let overlay = Overlay::new();
        let root_box = GtkBox::new(Orientation::Vertical, 0);
        root_box.add_css_class("kclip-root");
        root_box.set_size_request(Theme::WINDOW_WIDTH, Theme::WINDOW_HEIGHT);

        let top_bar = build_top_bar();
        root_box.append(&top_bar.root);

        let scroll = ScrolledWindow::builder()
            .hscrollbar_policy(PolicyType::Automatic)
            .vscrollbar_policy(PolicyType::Never)
            .overlay_scrolling(true)
            .vexpand(false)
            .hexpand(true)
            .build();
        scroll.set_size_request(Theme::WINDOW_WIDTH, Theme::WINDOW_HEIGHT - Theme::TOP_BAR_HEIGHT);
        scroll.add_css_class("carousel-scroll");

        let cards_box = GtkBox::new(Orientation::Horizontal, Theme::CARD_GAP);
        cards_box.add_css_class("carousel-box");
        cards_box.set_valign(Align::Center);
        scroll.set_child(Some(&cards_box));
        root_box.append(&scroll);

        let help_overlay = build_help_overlay();
        let (open_with_overlay, open_with_list) = build_open_with_overlay();

        overlay.set_child(Some(&root_box));
        overlay.add_overlay(&help_overlay);
        overlay.add_overlay(&open_with_overlay);
        window.set_child(Some(&overlay));

        let mut initial_state = UiState {
            db: db.clone(),
            on_paste: on_paste.clone(),
            search_query: String::new(),
            active_filter: FilterKind::All,
            selected_index: 0,
            text_scroll_lines: HashMap::new(),
            items: Vec::new(),
            mode: AppMode::Normal,
            media_player: MediaPlayer::new(),
            open_with_apps: Vec::new(),
            open_with_selected: 0,
            dirty: false,
            suppress_search_signal: false,
        };
        initial_state.refresh_items();

        let state = Rc::new(RefCell::new(initial_state));
        let refs = Rc::new(UiRefs {
            window: window.clone(),
            root_box: root_box.clone(),
            search_box: top_bar.search_box,
            search_entry: top_bar.search_entry,
            caret_area: top_bar.caret_area,
            caret_glide: Cell::new(CaretGlide {
                prev_x: 4.0,
                cur_x: 4.0,
                start_us: 0,
            }),
            chips_box: top_bar.chips_box,
            chip_fixed: top_bar.chip_fixed,
            chip_pill: top_bar.chip_pill,
            chip_pill_anim: Cell::new(ChipPillAnim {
                cur_x: 0.0,
                cur_w: 34.0,
                target_x: 0.0,
                target_w: 34.0,
                height: 22.0,
                initialized: false,
            }),
            chip_buttons: top_bar.chip_buttons,
            scroll: scroll.clone(),
            cards_box,
            card_widgets: RefCell::new(Vec::new()),
            target_scroll_x: Cell::new(0.0),
            rendered_selected: Cell::new(0),
            help_overlay,
            open_with_overlay,
            open_with_list,
        });

        // Click search box to enter Search mode
        {
            let click_search = GestureClick::new();
            let state_click = state.clone();
            let refs_click = refs.clone();
            click_search.connect_released(move |_, _, _, _| {
                state_click.borrow_mut().mode = AppMode::Search;
                update_selection_only(&state_click, &refs_click);
                refs_click.search_entry.grab_focus();
                trigger_caret_glide(&refs_click);
            });
            refs.search_box.add_controller(click_search);
        }

        // Cursor-glide smear caret renderer (matches cursor_glide.glsl)
        {
            let state_draw = state.clone();
            let refs_draw = refs.clone();
            refs.caret_area.set_draw_func(move |_, cr, _w, h| {
                if state_draw.borrow().mode != AppMode::Search {
                    return;
                }
                let glide = refs_draw.caret_glide.get();
                let now = glib::monotonic_time();
                let t = ((now - glide.start_us).max(0) as f64 / 150_000.0).clamp(0.0, 1.0);

                let caret_w = 2.5_f64;
                let caret_h = 15.0_f64;
                let top = ((h as f64) - caret_h) * 0.5;
                let r = 1.25_f64;

                let (left, right, alpha) = if t >= 1.0 || (glide.cur_x - glide.prev_x).abs() < 0.5 {
                    (glide.cur_x, glide.cur_x + caret_w, 0.95)
                } else {
                    let t_lead = 1.0 - (1.0 - t).powi(4);
                    let t_trail_raw = t.powf(2.2);
                    let t_trail = t_lead + (t_trail_raw - t_lead) * 0.85;
                    let lead_x = glide.prev_x + (glide.cur_x - glide.prev_x) * t_lead;
                    let trail_x = glide.prev_x + (glide.cur_x - glide.prev_x) * t_trail;
                    let l = lead_x.min(trail_x);
                    let r_edge = lead_x.max(trail_x) + caret_w;
                    (l, r_edge, 0.85)
                };

                let width = (right - left).max(caret_w);
                // Gruvbox cursor color #d4be98
                cr.set_source_rgba(0.831, 0.745, 0.596, alpha);
                let pi = std::f64::consts::PI;
                let rad = r.min(width * 0.5).min(caret_h * 0.5);
                cr.new_sub_path();
                cr.arc(left + width - rad, top + rad, rad, -pi / 2.0, 0.0);
                cr.arc(left + width - rad, top + caret_h - rad, rad, 0.0, pi / 2.0);
                cr.arc(left + rad, top + caret_h - rad, rad, pi / 2.0, pi);
                cr.arc(left + rad, top + rad, rad, pi, 1.5 * pi);
                cr.close_path();
                let _ = cr.fill();
            });
        }

        // Smooth mouse-wheel horizontal scrolling + 120Hz frame-clock interpolation (scroll + chip pill + caret)
        {
            let scroll_ctrl = EventControllerScroll::new(EventControllerScrollFlags::BOTH_AXES);
            let refs_wheel = refs.clone();
            scroll_ctrl.connect_scroll(move |_, dx, dy| {
                let adj = refs_wheel.scroll.hadjustment();
                let max_scroll = (adj.upper() - adj.page_size()).max(0.0);
                let delta = if dx.abs() > dy.abs() { dx } else { dy };
                let next = (refs_wheel.target_scroll_x.get() + delta * 95.0).clamp(0.0, max_scroll);
                refs_wheel.target_scroll_x.set(next);
                glib::Propagation::Stop
            });
            scroll.add_controller(scroll_ctrl);

            let state_tick = state.clone();
            let refs_tick = refs.clone();
            let last_us = Cell::new(None::<i64>);
            scroll.add_tick_callback(move |_, clock| {
                let now = clock.frame_time();
                let dt = match last_us.get() {
                    Some(prev) => ((now - prev).max(1) as f64 / 1_000_000.0).min(0.05),
                    None => 0.016,
                };
                last_us.set(Some(now));

                // 1. Carousel smooth scroll
                let adj = refs_tick.scroll.hadjustment();
                let max_scroll = (adj.upper() - adj.page_size()).max(0.0);
                let target = refs_tick.target_scroll_x.get().clamp(0.0, max_scroll);
                let cur = adj.value();
                let diff = target - cur;
                if diff.abs() > 0.35 {
                    let alpha = 1.0 - (-18.0 * dt).exp();
                    adj.set_value(cur + diff * alpha);
                } else if diff.abs() > 0.0 {
                    adj.set_value(target);
                }

                // 2. Category pill glide
                let mut pill = refs_tick.chip_pill_anim.get();
                if pill.initialized {
                    let dx = pill.target_x - pill.cur_x;
                    let dw = pill.target_w - pill.cur_w;
                    if dx.abs() > 0.2 || dw.abs() > 0.2 {
                        let alpha = 1.0 - (-20.0 * dt).exp();
                        pill.cur_x += dx * alpha;
                        pill.cur_w += dw * alpha;
                        refs_tick.chip_pill_anim.set(pill);
                        refs_tick.chip_fixed.move_(&refs_tick.chip_pill, pill.cur_x, 0.0);
                        refs_tick.chip_pill.set_size_request(
                            pill.cur_w.round() as i32,
                            pill.height.round() as i32,
                        );
                    }
                }

                // 3. Cursor-glide redraw while animating
                if state_tick.borrow().mode == AppMode::Search {
                    let glide = refs_tick.caret_glide.get();
                    if glib::monotonic_time() - glide.start_us <= 180_000 {
                        refs_tick.caret_area.queue_draw();
                    }
                }

                glib::ControlFlow::Continue
            });
        }

        // Search entry change handler (debounced 60ms so typing stays 120Hz smooth)
        {
            let state_search = state.clone();
            let refs_search = refs.clone();
            let debounce_id: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
            refs.search_entry.connect_changed(move |entry| {
                trigger_caret_glide(&refs_search);
                if state_search.borrow().suppress_search_signal {
                    return;
                }
                let query = entry.text().to_string();
                if let Some(id) = debounce_id.borrow_mut().take() {
                    id.remove();
                }
                let state_deb = state_search.clone();
                let refs_deb = refs_search.clone();
                let debounce_ref = debounce_id.clone();
                let delay = if query.is_empty() { 15 } else { 60 };
                let id = glib::timeout_add_local_once(Duration::from_millis(delay), move || {
                    *debounce_ref.borrow_mut() = None;
                    {
                        let mut st = state_deb.borrow_mut();
                        st.search_query = query;
                        st.selected_index = 0;
                        st.refresh_items();
                    }
                    rebuild_ui(&state_deb, &refs_deb);
                });
                *debounce_id.borrow_mut() = Some(id);
            });
            let refs_pos = refs.clone();
            refs.search_entry.connect_notify_local(Some("cursor-position"), move |_, _| {
                trigger_caret_glide(&refs_pos);
            });
        }

        // Filter chip click handlers
        for (kind, btn) in &refs.chip_buttons {
            let state_chip = state.clone();
            let refs_chip = refs.clone();
            let kind = *kind;
            btn.connect_clicked(move |_| {
                set_filter(&state_chip, &refs_chip, kind);
            });
        }

/// Maps physical XKB evdev keycodes (layout-independent) to canonical US-QWERTY
/// keysyms so vim/launcher hotkeys work in Russian or any other active layout.
fn normalize_hotkey(keyval: gdk::Key, keycode: u32, shift: bool) -> gdk::Key {
    match keycode {
        10 => gdk::Key::_1,
        11 => gdk::Key::_2,
        12 => gdk::Key::_3,
        13 => gdk::Key::_4,
        14 => gdk::Key::_5,
        15 => {
            if shift {
                gdk::Key::asciicircum
            } else {
                gdk::Key::_6
            }
        }
        16 => gdk::Key::_7,
        17 => gdk::Key::_8,
        18 => gdk::Key::_9,
        19 => gdk::Key::_0,
        25 => gdk::Key::w,
        31 => gdk::Key::i,
        32 => {
            if shift {
                gdk::Key::O
            } else {
                gdk::Key::o
            }
        }
        33 => gdk::Key::p,
        39 => gdk::Key::s,
        40 => gdk::Key::d,
        43 => {
            if shift {
                gdk::Key::H
            } else {
                gdk::Key::h
            }
        }
        44 => {
            if shift {
                gdk::Key::J
            } else {
                gdk::Key::j
            }
        }
        45 => {
            if shift {
                gdk::Key::K
            } else {
                gdk::Key::k
            }
        }
        46 => {
            if shift {
                gdk::Key::L
            } else {
                gdk::Key::l
            }
        }
        53 => gdk::Key::x,
        56 => gdk::Key::b,
        61 => {
            if shift {
                gdk::Key::question
            } else {
                gdk::Key::slash
            }
        }
        _ => keyval,
    }
}

        // Keyboard controller
        let key_ctrl = EventControllerKey::new();
        key_ctrl.set_propagation_phase(PropagationPhase::Capture);
        {
            let state_key = state.clone();
            let refs_key = refs.clone();
            key_ctrl.connect_key_pressed(move |_, keyval, keycode, modifiers| {
                let mode = state_key.borrow().mode;
                let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
                let alt = modifiers.contains(gdk::ModifierType::ALT_MASK);
                let ctrl = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
                let hotkey = normalize_hotkey(keyval, keycode, shift);

                match mode {
                    AppMode::Help => {
                        state_key.borrow_mut().mode = AppMode::Normal;
                        update_selection_only(&state_key, &refs_key);
                        return glib::Propagation::Stop;
                    }
                    AppMode::OpenWith => match hotkey {
                        gdk::Key::Escape => {
                            state_key.borrow_mut().mode = AppMode::Normal;
                            rebuild_ui(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::j | gdk::Key::Down => {
                            {
                                let mut st = state_key.borrow_mut();
                                if !st.open_with_apps.is_empty() {
                                    st.open_with_selected =
                                        (st.open_with_selected + 1) % st.open_with_apps.len();
                                }
                            }
                            rebuild_ui(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::k | gdk::Key::Up => {
                            {
                                let mut st = state_key.borrow_mut();
                                if !st.open_with_apps.is_empty() {
                                    st.open_with_selected = if st.open_with_selected == 0 {
                                        st.open_with_apps.len() - 1
                                    } else {
                                        st.open_with_selected - 1
                                    };
                                }
                            }
                            rebuild_ui(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::Return | gdk::Key::KP_Enter => {
                            {
                                let st = state_key.borrow();
                                if let Some(app) = st.open_with_apps.get(st.open_with_selected) {
                                    if let Some(item) = st.items.get(st.selected_index) {
                                        let _ = launcher::open_item_with_app(item, &app.desktop_id);
                                    }
                                }
                            }
                            hide_window(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        _ => return glib::Propagation::Stop,
                    },
                    AppMode::Search => match keyval {
                        gdk::Key::Escape => {
                            state_key.borrow_mut().mode = AppMode::Normal;
                            refs_key.window.grab_focus();
                            update_selection_only(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::Return | gdk::Key::KP_Enter => {
                            let idx = state_key.borrow().selected_index;
                            if !state_key.borrow().items.is_empty() {
                                select_and_paste(&state_key, &refs_key, idx);
                            }
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::Tab => {
                            cycle_filter(&state_key, &refs_key, if shift { -1 } else { 1 });
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::ISO_Left_Tab => {
                            cycle_filter(&state_key, &refs_key, -1);
                            return glib::Propagation::Stop;
                        }
                        _ => return glib::Propagation::Proceed,
                    },
                    AppMode::Normal => match hotkey {
                        gdk::Key::Escape => {
                            hide_window(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::Return | gdk::Key::KP_Enter => {
                            let idx = state_key.borrow().selected_index;
                            if !state_key.borrow().items.is_empty() {
                                select_and_paste(&state_key, &refs_key, idx);
                            }
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::h | gdk::Key::Left => {
                            {
                                let mut st = state_key.borrow_mut();
                                if st.selected_index > 0 {
                                    st.selected_index -= 1;
                                }
                            }
                            update_selection_only(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::l | gdk::Key::Right => {
                            {
                                let mut st = state_key.borrow_mut();
                                if st.selected_index + 1 < st.items.len() {
                                    st.selected_index += 1;
                                }
                            }
                            update_selection_only(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::j | gdk::Key::Down => {
                            {
                                let mut st = state_key.borrow_mut();
                                if st.selected_index + 1 < st.items.len() {
                                    st.selected_index += 1;
                                }
                            }
                            update_selection_only(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::k | gdk::Key::Up => {
                            {
                                let mut st = state_key.borrow_mut();
                                if st.selected_index > 0 {
                                    st.selected_index -= 1;
                                }
                            }
                            update_selection_only(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::_0 | gdk::Key::asciicircum => {
                            state_key.borrow_mut().selected_index = 0;
                            update_selection_only(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::w => {
                            {
                                let mut st = state_key.borrow_mut();
                                let max_idx = st.items.len().saturating_sub(1);
                                st.selected_index = (st.selected_index + 4).min(max_idx);
                            }
                            update_selection_only(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::b => {
                            {
                                let mut st = state_key.borrow_mut();
                                st.selected_index = st.selected_index.saturating_sub(4);
                            }
                            update_selection_only(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::slash | gdk::Key::i => {
                            state_key.borrow_mut().mode = AppMode::Search;
                            update_selection_only(&state_key, &refs_key);
                            refs_key.search_entry.grab_focus();
                            trigger_caret_glide(&refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::question => {
                            state_key.borrow_mut().mode = AppMode::Help;
                            update_selection_only(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::space | gdk::Key::p => {
                            let idx = state_key.borrow().selected_index;
                            toggle_media(&state_key, &refs_key, idx);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::s => {
                            {
                                let mut st = state_key.borrow_mut();
                                if let Some(item) = st.items.get(st.selected_index).cloned() {
                                    if let Some(id) = item.id {
                                        if let Ok(db) = st.db.lock() {
                                            let _ = db.toggle_favorite(id);
                                        }
                                        st.refresh_items();
                                    }
                                }
                            }
                            rebuild_ui(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::o if !shift => {
                            {
                                let st = state_key.borrow();
                                if let Some(item) = st.items.get(st.selected_index) {
                                    let _ = launcher::open_item_default(item);
                                }
                            }
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::O if shift => {
                            {
                                let mut st = state_key.borrow_mut();
                                if let Some(item) = st.items.get(st.selected_index).cloned() {
                                    st.open_with_apps = launcher::get_registered_apps(&item);
                                    st.open_with_selected = 0;
                                    st.mode = AppMode::OpenWith;
                                }
                            }
                            rebuild_ui(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::x | gdk::Key::d => {
                            {
                                let mut st = state_key.borrow_mut();
                                if let Some(item) = st.items.get(st.selected_index).cloned() {
                                    if let Some(id) = item.id {
                                        if let Ok(mut db) = st.db.lock() {
                                            let _ = db.delete_item(id);
                                        }
                                        st.refresh_items();
                                    }
                                }
                            }
                            rebuild_ui(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::Tab => {
                            cycle_filter(&state_key, &refs_key, if shift { -1 } else { 1 });
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::ISO_Left_Tab => {
                            cycle_filter(&state_key, &refs_key, -1);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::H => {
                            cycle_filter(&state_key, &refs_key, -1);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::L => {
                            cycle_filter(&state_key, &refs_key, 1);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::J => {
                            {
                                let mut st = state_key.borrow_mut();
                                if let Some(hash) =
                                    st.items.get(st.selected_index).map(|i| i.hash.clone())
                                {
                                    let entry = st.text_scroll_lines.entry(hash).or_insert(0);
                                    *entry = entry.saturating_add(3);
                                }
                            }
                            rebuild_ui(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        gdk::Key::K => {
                            {
                                let mut st = state_key.borrow_mut();
                                if let Some(hash) =
                                    st.items.get(st.selected_index).map(|i| i.hash.clone())
                                {
                                    let entry = st.text_scroll_lines.entry(hash).or_insert(0);
                                    *entry = entry.saturating_sub(3);
                                }
                            }
                            rebuild_ui(&state_key, &refs_key);
                            return glib::Propagation::Stop;
                        }
                        _ if !ctrl => {
                            if let Some(ch) = hotkey.to_unicode() {
                                if ('1'..='9').contains(&ch) {
                                    let digit = (ch as usize) - ('0' as usize);
                                    if alt {
                                        if digit <= FilterKind::ALL.len() {
                                            set_filter(
                                                &state_key,
                                                &refs_key,
                                                FilterKind::ALL[digit - 1],
                                            );
                                        }
                                        return glib::Propagation::Stop;
                                    } else if digit - 1 < state_key.borrow().items.len() {
                                        select_and_paste(&state_key, &refs_key, digit - 1);
                                        return glib::Propagation::Stop;
                                    }
                                }
                            }
                            glib::Propagation::Stop
                        }
                        _ => glib::Propagation::Stop,
                    },
                }
            });
        }
        window.add_controller(key_ctrl);

        // Media progress polling only when playing & visible
        {
            let state_timer = state.clone();
            let refs_timer = refs.clone();
            glib::timeout_add_local(Duration::from_millis(250), move || {
                let updated = {
                    let mut st = state_timer.borrow_mut();
                    if refs_timer.window.is_visible() && st.media_player.is_playing {
                        st.media_player.update_status();
                        true
                    } else {
                        false
                    }
                };
                if updated {
                    rebuild_ui(&state_timer, &refs_timer);
                }
                glib::ControlFlow::Continue
            });
        }

        // Async IPC & capture event listener
        if let Some(rx) = event_rx_cell.borrow_mut().take() {
            let app_clone = app.clone();
            let state_ev = state.clone();
            let refs_ev = refs.clone();
            glib::MainContext::default().spawn_local(async move {
                while let Ok(ev) = rx.recv().await {
                    match ev {
                        UiEvent::Toggle => {
                            if refs_ev.window.is_visible() {
                                hide_window(&state_ev, &refs_ev);
                            } else {
                                show_window(&state_ev, &refs_ev);
                            }
                        }
                        UiEvent::Show => {
                            if !refs_ev.window.is_visible() {
                                show_window(&state_ev, &refs_ev);
                            }
                        }
                        UiEvent::Hide => {
                            if refs_ev.window.is_visible() {
                                hide_window(&state_ev, &refs_ev);
                            }
                        }
                        UiEvent::HistoryUpdated => {
                            if refs_ev.window.is_visible() {
                                state_ev.borrow_mut().refresh_items();
                                rebuild_ui(&state_ev, &refs_ev);
                            } else {
                                state_ev.borrow_mut().dirty = true;
                            }
                        }
                        UiEvent::Quit => {
                            state_ev.borrow_mut().media_player.stop();
                            refs_ev.window.close();
                            app_clone.quit();
                            break;
                        }
                    }
                }
            });
        }

        rebuild_ui(&state, &refs);
        if start_hidden {
            window.set_visible(false);
        } else {
            window.present();
        }
    });

    let _hold = app.hold();
    let empty_args: [&str; 0] = [];
    app.run_with_args(&empty_args);
    Ok(())
}
