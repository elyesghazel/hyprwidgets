//! The cards. Every widget implements [`Widget`] and is listed once in [`REGISTRY`]; that is all it
//! takes to add one. A widget starts its own data source in `new` and builds one card per monitor
//! and size.

pub mod calendar;
pub mod clock;
pub mod findmy;
pub mod media;
pub mod pulse;
pub mod reminders;
pub mod weather;

use std::rc::Rc;

use chrono::{DateTime, Local};
use gtk4 as gtk;
use gtk4::prelude::*;

use crate::config::Config;
use crate::layout::Layout;
use crate::shared::Shared;

/// What every widget gets: the config, a once-a-second clock tick, and the saved layout.
pub struct Ctx {
    pub cfg: Config,
    pub now: Shared<DateTime<Local>>,
    pub layout: Shared<Layout>,
}

impl Ctx {
    /// Change the layout, save it, and tell every card and the window manager.
    pub fn edit_layout(&self, f: impl FnOnce(&mut Layout)) {
        let mut l = self.layout.get().unwrap_or_default();
        f(&mut l);
        l.save();
        self.layout.set(l);
    }
}

pub use crate::layout::Size;

/// A desktop widget.
pub trait Widget {
    /// Shown on the collapsed card and in its menu.
    fn title(&self) -> &'static str;
    /// A symbolic icon name for the collapsed card.
    fn icon(&self) -> &'static str;
    /// The sizes it has a layout for; the first is where it starts.
    fn sizes(&self) -> &'static [Size];
    /// One card of `size` for one monitor. Built again when it's resized.
    fn build(&self, ctx: &Ctx, size: Size) -> gtk::Widget;
    /// Keeps the one-line text of the collapsed card up to date ("14:05", "4° Rain").
    fn summary(&self, _ctx: &Ctx, _label: &gtk::Label) {}
}

type Constructor = fn(&Ctx) -> Option<Box<dyn Widget>>;

/// Every widget there is, by the name used in `widgets = [...]`.
pub const REGISTRY: &[(&str, Constructor)] = &[
    ("clock", clock::new),
    ("weather", weather::new),
    ("calendar", calendar::new),
    ("agenda", calendar::new_agenda),
    ("reminders", reminders::new),
    ("findmy", findmy::new),
    ("media", media::new),
    ("pulse", pulse::new),
];

/// Starts the named widget (and its data source). None for unknown or disabled widgets.
pub fn start(name: &str, ctx: &Ctx) -> Option<Box<dyn Widget>> {
    let (_, new) = REGISTRY.iter().find(|(n, _)| *n == name)?;
    new(ctx)
}

/// A card in its frame: the card itself, the one-line pill it collapses to, and the controls
/// that show on hover.
pub struct Frame {
    pub root: gtk::Overlay,
    /// Bottom-right corner: drag to resize.
    pub handle: gtk::DrawingArea,
}

/// `collapse(name, on)` collapses or opens it.
pub fn frame(name: &str, w: &dyn Widget, ctx: &Rc<Ctx>, size: Size, collapse_fn: Rc<dyn Fn(&str, bool)>) -> Frame {
    let full = w.build(ctx, size);
    let (pw, _) = size.px();

    let pill = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    pill.add_css_class("card");
    pill.add_css_class("pill");
    pill.add_css_class(name);
    pill.set_size_request(pw, crate::layout::CELL);
    pill.set_valign(gtk::Align::Start);
    let icon = gtk::Image::from_icon_name(w.icon());
    icon.add_css_class("pill-icon");
    pill.append(&icon);
    if matches!(size, Size::Medium | Size::Large) {
        let t = label(w.title(), "pill-title");
        t.set_ellipsize(gtk4::pango::EllipsizeMode::None);
        t.set_max_width_chars(-1);
        pill.append(&t);
    }
    let summary = label("", "pill-summary dim");
    summary.set_hexpand(true);
    if matches!(size, Size::Medium | Size::Large) {
        summary.set_xalign(1.0);
    }
    w.summary(ctx, &summary);
    pill.append(&summary);
    {
        let (f, name) = (collapse_fn.clone(), name.to_string());
        on_click(&pill, move || f(&name, false));
    }

    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(160);
    stack.set_vhomogeneous(false);
    stack.set_interpolate_size(true);
    // the card's shadow reaches past it; clipped, it would show as a box around the card
    stack.set_overflow(gtk::Overflow::Visible);
    stack.add_named(&full, Some("full"));
    stack.add_named(&pill, Some("pill"));

    let collapse = gtk::Button::from_icon_name("pan-up-symbolic");
    collapse.add_css_class("chrome");
    collapse.set_tooltip_text(Some("Collapse"));
    collapse.set_halign(gtk::Align::End);
    collapse.set_valign(gtk::Align::Start);
    collapse.set_visible(size != Size::Mini);
    {
        let (f, name) = (collapse_fn.clone(), name.to_string());
        collapse.connect_clicked(move |_| f(&name, true));
    }

    // a rounded corner, like the one on iPad widgets in edit mode
    let handle = gtk::DrawingArea::new();
    handle.set_content_width(26);
    handle.set_content_height(26);
    handle.set_draw_func(|a, cr, w, h| {
        let (w, h) = (w as f64, h as f64);
        let c = a.color();
        cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, 0.85);
        cr.set_line_width(3.5);
        cr.set_line_cap(gtk::cairo::LineCap::Round);
        let r = 11.0;
        cr.arc(w - 5.0 - r, h - 5.0 - r, r, 0.0, std::f64::consts::FRAC_PI_2);
        let _ = cr.stroke();
    });
    handle.add_css_class("resize-handle");
    handle.set_halign(gtk::Align::End);
    handle.set_valign(gtk::Align::End);
    handle.set_tooltip_text(Some("Drag to resize"));
    handle.set_cursor_from_name(Some("se-resize"));
    handle.set_visible(w.sizes().len() > 1);

    let root = gtk::Overlay::new();
    root.add_css_class("hw-frame");
    root.set_child(Some(&stack));
    root.add_overlay(&collapse);
    root.add_overlay(&handle);
    // a card that hides itself (media with nothing playing) takes its frame along
    full.bind_property("visible", &root, "visible").sync_create().build();

    // which page shows: also when the card shows itself again (a hidden page can't be the
    // visible one, so the stack falls back to the pill)
    let show: Rc<dyn Fn(bool)> = {
        let (stack, collapse, handle) = (stack.clone(), collapse.clone(), handle.clone());
        let resizable = w.sizes().len() > 1;
        Rc::new(move |collapsed: bool| {
            stack.set_visible_child_name(if collapsed { "pill" } else { "full" });
            collapse.set_visible(!collapsed && size != Size::Mini);
            handle.set_visible(!collapsed && resizable);
        })
    };
    {
        let (name, show) = (name.to_string(), show.clone());
        ctx.layout.bind(&stack, move |_, l| show(l.items.get(&name).is_some_and(|i| i.collapsed)));
    }
    {
        let (name, ctx) = (name.to_string(), ctx.clone());
        full.connect_visible_notify(move |_| {
            let collapsed = ctx.layout.get().unwrap_or_default().items.get(&name).is_some_and(|i| i.collapsed);
            show(collapsed);
        });
    }
    Frame { root, handle }
}

/// An empty card of the given size with its CSS class.
pub fn card(class: &str, size: Size) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("card");
    b.add_css_class(class);
    b.add_css_class(size.name());
    let (w, h) = size.px();
    b.set_size_request(w, h);
    b.set_overflow(gtk::Overflow::Hidden);
    b
}

/// An empty box that takes the free room in a row, pushing what follows to the end.
pub fn spacer() -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.set_hexpand(true);
    b
}

/// A heading row: the title in the accent color, then `right` in a faint color at the end.
pub fn head(title: &gtk::Label, right: Option<&gtk::Label>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    b.add_css_class("head");
    title.add_css_class("head-title");
    title.set_hexpand(false);
    title.set_max_width_chars(-1);
    b.append(title);
    b.append(&spacer());
    if let Some(r) = right {
        r.add_css_class("head-right");
        fixed(r);
        b.append(r);
    }
    b
}

/// A label that always shows its whole text.
pub fn fixed(l: &gtk::Label) {
    l.set_hexpand(false);
    l.set_max_width_chars(-1);
    l.set_ellipsize(gtk4::pango::EllipsizeMode::None);
}

/// "Next ........ 16:00 Ship v0.3": a faint key and a value at the end. Returns the row and the
/// value label.
pub fn kv(key: &str) -> (gtk::Box, gtk::Label) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.add_css_class("kv");
    let k = label(key, "kv-key");
    fixed(&k);
    let v = label("", "kv-value");
    v.set_hexpand(true);
    v.set_xalign(1.0);
    row.append(&k);
    row.append(&v);
    (row, v)
}

/// A small group heading inside a card: "Today", "This week".
pub fn group(text: &str) -> gtk::Label {
    label(text, "group")
}

/// A small tinted tag next to a heading: "1 due today".
pub fn chip(text: &str) -> gtk::Label {
    let l = label(text, "chip");
    fixed(&l);
    l.set_valign(gtk::Align::Center);
    l
}

/// A row of bars, one per value (None = no data), the last one in `color` (None: the text
/// color, so it suits any theme), the rest muted. Values are fractions of the tallest bar.
pub fn bars(values: Rc<std::cell::RefCell<Vec<Option<f64>>>>, color: Option<(f64, f64, f64)>, height: i32) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_height(height);
    area.set_hexpand(true);
    area.add_css_class("bars");
    area.set_draw_func(move |a, cr, w, h| {
        let v = values.borrow();
        if v.is_empty() {
            return;
        }
        let (w, h) = (w as f64, h as f64);
        let gap = 4.0;
        let n = v.len() as f64;
        let bw = ((w - gap * (n - 1.0)) / n).max(2.0);
        let fg = a.color();
        for (i, val) in v.iter().enumerate() {
            let x = i as f64 * (bw + gap);
            let last = i + 1 == v.len();
            let bh = match val {
                Some(f) => (f.clamp(0.0, 1.0) * h).max(3.0),
                None => 3.0,
            };
            if last && val.is_some() {
                let (r, g, b) = color.unwrap_or((fg.red() as f64, fg.green() as f64, fg.blue() as f64));
                cr.set_source_rgb(r, g, b);
            } else {
                let alpha = if val.is_some() { 0.18 } else { 0.08 };
                cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, alpha);
            }
            rounded(cr, x, h - bh, bw, bh, 2.0_f64.min(bw / 2.0));
            let _ = cr.fill();
        }
    });
    area
}

pub(crate) fn rounded(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    use std::f64::consts::{FRAC_PI_2, PI};
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, FRAC_PI_2, PI);
    cr.arc(x + r, y + r, r, PI, 3.0 * FRAC_PI_2);
    cr.close_path();
}

/// The accent color as cairo wants it, read from a widget that carries the `accent` class.
pub fn accent_of(w: &impl IsA<gtk::Widget>) -> (f64, f64, f64) {
    let c = w.as_ref().color();
    (c.red() as f64, c.green() as f64, c.blue() as f64)
}

pub fn label(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    for c in class.split_whitespace() {
        l.add_css_class(c);
    }
    l.set_xalign(0.0);
    l.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    // ellipsized labels would otherwise ask for their whole text and widen the surface
    l.set_max_width_chars(1);
    l
}

pub fn open_url(url: &str) {
    let _ = std::process::Command::new("xdg-open")
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// Runs a shell command line without waiting for it.
pub fn run(cmd: &str) {
    let _ = std::process::Command::new("sh")
        .args(["-c", cmd])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// Run `f` on a plain click (not a drag), so cards stay clickable without being buttons.
pub fn on_click(w: &impl IsA<gtk::Widget>, f: impl Fn() + 'static) {
    let click = gtk::GestureClick::new();
    click.connect_released(move |g, _, _, _| {
        g.set_state(gtk::EventSequenceState::Claimed);
        f();
    });
    w.as_ref().add_controller(click);
    w.as_ref().set_cursor_from_name(Some("pointer"));
}

pub fn clear(b: &impl IsA<gtk::Widget>) {
    while let Some(c) = b.as_ref().first_child() {
        c.unparent();
    }
}

/// "14:05" or "2:05 PM".
pub fn time(t: &DateTime<Local>, twelve: bool) -> String {
    if twelve { t.format("%-I:%M %p").to_string() } else { t.format("%H:%M").to_string() }
}

/// Gives one widget its own background or text colour.
pub fn tint(w: &impl IsA<gtk::Widget>, css: &str) {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&format!("* {{ {css} }}"));
    #[allow(deprecated)]
    w.as_ref().style_context().add_provider(&provider, gtk::STYLE_PROVIDER_PRIORITY_USER + 4);
}
