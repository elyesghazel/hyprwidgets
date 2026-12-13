//! Find My: battery and last seen of your Apple devices. Click the heading to refresh, the rest
//! to open Find My.

use std::cell::Cell;
use std::f64::consts::PI;
use std::rc::Rc;

use chrono::Local;
use gtk4 as gtk;
use gtk4::prelude::*;

use super::{Ctx, Size, Widget, card, clear, label, on_click, open_url};
use crate::shared::Shared;
use crate::sources::findmy::{self, Device, State};

pub struct FindMy {
    data: Shared<State>,
    refresh: async_channel::Sender<()>,
}

pub fn new(ctx: &Ctx) -> Option<Box<dyn Widget>> {
    let data = Shared::new();
    let (tx, rx) = async_channel::unbounded();
    let refresh = findmy::watch(ctx.cfg.findmy.clone(), tx);
    data.feed(rx);
    Some(Box::new(FindMy { data, refresh }))
}

impl Widget for FindMy {
    fn title(&self) -> &'static str {
        "Find My"
    }
    fn icon(&self) -> &'static str {
        "phone-symbolic"
    }
    fn sizes(&self) -> &'static [Size] {
        &[Size::Medium, Size::Mini, Size::Small, Size::Large]
    }
    fn build(&self, ctx: &Ctx, size: Size) -> gtk::Widget {
        build(ctx, &self.data, self.refresh.clone(), size)
    }
    fn summary(&self, _: &Ctx, l: &gtk::Label) {
        self.data.bind(l, |l, s| {
            l.set_text(&match s.devices.iter().find(|d| d.battery.is_some()) {
                Some(d) => format!("{} {}", short(d), pct(d)),
                None if s.error.is_some() => "Can't load".into(),
                None => "No devices".into(),
            })
        });
    }
}

const GREEN: (f64, f64, f64) = (0.65, 0.89, 0.63);
const RED: (f64, f64, f64) = (0.95, 0.55, 0.66);
const ORANGE: (f64, f64, f64) = (0.98, 0.70, 0.53);

fn pct(d: &Device) -> String {
    d.battery.map(|b| format!("{:.0}%", b * 100.0)).unwrap_or_else(|| "–".into())
}

/// "iPhone" from "Elyes's iPhone" or "iPhone von Elyes": the name without the owner.
fn short(d: &Device) -> String {
    let n = d.name.as_str();
    for sep in [" von ", " de ", " di "] {
        if let Some((rest, _)) = n.split_once(sep) {
            return rest.to_string();
        }
    }
    for sep in ["’s ", "'s "] {
        if let Some((_, rest)) = n.split_once(sep) {
            return rest.to_string();
        }
    }
    n.to_string()
}

/// Red when low, orange when getting there, green while charging; None: the text color.
fn level_color(d: &Device) -> Option<(f64, f64, f64)> {
    match d.battery {
        _ if d.charging => Some(GREEN),
        Some(b) if b <= 0.2 => Some(RED),
        Some(b) if b <= 0.35 => Some(ORANGE),
        _ => None,
    }
}

fn level_class(d: &Device) -> &'static str {
    match d.battery {
        _ if d.charging => "good",
        Some(b) if b <= 0.2 => "red",
        Some(b) if b <= 0.35 => "orange",
        _ => "",
    }
}

/// "charging", "now", "4m", "2h", "3d": when it last reported.
fn seen(d: &Device) -> String {
    if d.charging {
        return "charging".into();
    }
    let Some(t) = d.seen() else { return String::new() };
    let m = (Local::now() - t).num_minutes().max(0);
    match m {
        0..=1 => "now".into(),
        2..=59 => format!("{m}m ago"),
        60..=1439 => format!("{}h ago", m / 60),
        _ => format!("{}d ago", m / 1440),
    }
}

fn icon(class: &str) -> &'static str {
    match class {
        "iPhone" => "phone-symbolic",
        "iPad" => "tablet-symbolic",
        "Watch" => "preferences-system-time-symbolic",
        c if c.starts_with("Mac") || c.contains("Book") => "computer-symbolic",
        "Accessory" => "audio-headphones-symbolic",
        _ => "bluetooth-symbolic",
    }
}

/// A small battery: outline, nub, and a fill as long as the charge.
fn battery(d: &Device, w: i32, h: i32) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(w);
    area.set_content_height(h);
    area.set_valign(gtk::Align::Center);
    area.add_css_class("fm-battery");
    let (level, color) = (d.battery, level_color(d));
    area.set_draw_func(move |a, cr, w, h| {
        let (w, h) = (w as f64, h as f64);
        let fg = a.color();
        let (fr, fgc, fb) = (fg.red() as f64, fg.green() as f64, fg.blue() as f64);
        let nub = 2.0;
        let bw = w - nub - 1.0;
        cr.set_line_width(1.0);
        cr.set_source_rgba(fr, fgc, fb, 0.35);
        super::rounded(cr, 0.5, 0.5, bw - 1.0, h - 1.0, 3.0);
        let _ = cr.stroke();
        cr.rectangle(bw + 0.5, h * 0.32, nub, h * 0.36);
        let _ = cr.fill();
        if let Some(l) = level {
            let (r, g, b) = color.unwrap_or((fr, fgc, fb));
            cr.set_source_rgb(r, g, b);
            let fill = ((bw - 4.0) * l.clamp(0.0, 1.0)).max(1.5);
            super::rounded(cr, 2.0, 2.0, fill, h - 4.0, 1.5);
            let _ = cr.fill();
        }
    });
    area
}

/// The first device's charge as a ring, the percentage inside.
fn ring(px: i32) -> (gtk::Overlay, gtk::DrawingArea, gtk::Label, Rc<Cell<Option<f64>>>, Rc<Cell<Option<(f64, f64, f64)>>>) {
    let level = Rc::new(Cell::new(None::<f64>));
    let color = Rc::new(Cell::new(None::<(f64, f64, f64)>));
    let area = gtk::DrawingArea::new();
    area.set_content_width(px);
    area.set_content_height(px);
    {
        let (level, color) = (level.clone(), color.clone());
        area.set_draw_func(move |a, cr, w, h| {
            let (w, h) = (w as f64, h as f64);
            let lw = (w.min(h) / 11.0).clamp(4.0, 8.0);
            let r = w.min(h) / 2.0 - lw / 2.0 - 1.0;
            let fg = a.color();
            let (fr, fgc, fb) = (fg.red() as f64, fg.green() as f64, fg.blue() as f64);
            cr.set_line_width(lw);
            cr.set_line_cap(gtk::cairo::LineCap::Round);
            cr.set_source_rgba(fr, fgc, fb, 0.12);
            cr.arc(w / 2.0, h / 2.0, r, 0.0, 2.0 * PI);
            let _ = cr.stroke();
            if let Some(f) = level.get() {
                let (r2, g2, b2) = color.get().unwrap_or((fr, fgc, fb));
                cr.set_source_rgb(r2, g2, b2);
                cr.arc(w / 2.0, h / 2.0, r, -PI / 2.0, -PI / 2.0 + f.clamp(0.01, 1.0) * 2.0 * PI);
                let _ = cr.stroke();
            }
        });
    }
    let value = label("–", "fm-ring-value");
    super::fixed(&value);
    value.set_halign(gtk::Align::Center);
    value.set_valign(gtk::Align::Center);
    let over = gtk::Overlay::new();
    over.set_child(Some(&area));
    over.add_overlay(&value);
    over.set_halign(gtk::Align::Center);
    over.set_valign(gtk::Align::Center);
    (over, area, value, level, color)
}

/// One device: icon, name, percentage, and on the wider sizes when it was last seen and a battery.
fn row(d: &Device, size: Size) -> gtk::Box {
    let roomy = size != Size::Small;
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.add_css_class("fm-row");
    let img = gtk::Image::from_icon_name(icon(&d.class));
    img.add_css_class("fm-icon");
    row.append(&img);
    let name = label(&short(d), "fm-name");
    name.set_hexpand(true);
    row.append(&name);
    if roomy {
        let s = label(&seen(d), &format!("fm-seen {}", if d.charging { "good" } else { "" }));
        super::fixed(&s);
        row.append(&s);
    }
    if roomy {
        row.append(&battery(d, 26, 12));
    }
    let p = label(&pct(d), &format!("fm-pct {}", level_class(d)));
    super::fixed(&p);
    p.set_width_chars(4);
    p.set_xalign(1.0);
    row.append(&p);
    row
}

/// Mini: the first device's charge as a ring. Small: that ring with two more devices under it.
/// Medium: a row per device with when it was last seen. Large: the ring, then the rows.
fn build(ctx: &Ctx, data: &Shared<State>, refresh: async_channel::Sender<()>, size: Size) -> gtk::Widget {
    let c = card("findmy", size);
    let title = label("Find My", "");
    let right = label("", "");
    let header = super::head(&title, Some(&right));
    let chip = super::chip("");
    header.insert_child_after(&chip, Some(&title));
    let spinner = gtk::Spinner::new();
    header.insert_child_after(&spinner, Some(&chip));
    header.set_tooltip_text(Some("Refresh"));
    on_click(&header, move || {
        let _ = refresh.send_blocking(());
    });

    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.set_vexpand(true);
    let open = ctx.cfg.findmy.open.clone();
    if !open.is_empty() {
        let open2 = open.clone();
        on_click(&body, move || open_url(&open2));
    }

    let (ring_w, ring_area, ring_value, ring_level, ring_color) = ring(match size {
        Size::Mini => 54,
        Size::Large => 84,
        _ => 52,
    });
    if size == Size::Mini {
        ring_value.add_css_class("tiny");
        c.append(&ring_w);
        ring_w.set_vexpand(true);
        if !open.is_empty() {
            on_click(&c, move || open_url(&open));
        }
    } else {
        c.append(&header);
        c.append(&body);
    }

    let room = match size {
        Size::Small => 2,
        Size::Medium => 5,
        _ => 7,
    };

    data.bind(&c, move |c, s| {
        if s.loading { spinner.start() } else { spinner.stop() }
        spinner.set_visible(s.loading);
        let first = s.devices.iter().find(|d| d.battery.is_some()).or(s.devices.first());

        if size == Size::Mini {
            ring_level.set(first.and_then(|d| d.battery));
            ring_color.set(first.and_then(level_color));
            ring_value.set_text(&first.map(pct).unwrap_or_else(|| "–".into()));
            ring_area.queue_draw();
            c.set_tooltip_text(first.map(|d| format!("{} · {}", short(d), seen(d))).as_deref().or(s.error.as_deref()));
            return;
        }

        // an error with devices still shown means the numbers are old
        chip.remove_css_class("red");
        chip.set_visible(s.error.is_some() && !s.devices.is_empty());
        if s.error.is_some() {
            chip.set_text("stale");
            chip.add_css_class("red");
            chip.set_tooltip_text(s.error.as_deref());
        }
        let low = s.devices.iter().filter(|d| !d.charging && d.battery.is_some_and(|b| b <= 0.2)).count();
        right.set_text(&if low > 0 { format!("{low} low") } else { format!("{}", s.devices.len()) });
        right.set_visible(!s.devices.is_empty() && size != Size::Small);

        clear(&body);
        if s.devices.is_empty() {
            let msg = label(s.error.as_deref().unwrap_or(if s.loading { "Loading…" } else { "No devices" }), "small dim");
            msg.set_wrap(true);
            msg.set_max_width_chars(-1);
            msg.set_ellipsize(gtk4::pango::EllipsizeMode::None);
            msg.set_vexpand(true);
            body.append(&msg);
            return;
        }

        let mut rest = s.devices.iter().collect::<Vec<_>>();
        let hero = matches!(size, Size::Small | Size::Large);
        if hero
            && let Some(d) = first
        {
            rest.retain(|x| !std::ptr::eq(*x, d));
            // the main device: ring, name and when it was seen
            let top = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            top.add_css_class("fm-top");
            ring_level.set(d.battery);
            ring_color.set(level_color(d));
            ring_value.set_text(&pct(d));
            ring_area.queue_draw();
            if ring_w.parent().is_some() {
                ring_w.unparent();
            }
            top.append(&ring_w);
            let side = gtk::Box::new(gtk::Orientation::Vertical, 2);
            side.set_valign(gtk::Align::Center);
            side.set_hexpand(true);
            for l in [label(&short(d), "fm-name"), label(&seen(d), &format!("small {}", if d.charging { "good" } else { "dim" }))] {
                l.set_hexpand(true);
                side.append(&l);
            }
            top.append(&side);
            body.append(&top);
            if size == Size::Large {
                ring_value.add_css_class("big");
                let g = super::group("Other devices");
                g.add_css_class("gap");
                body.append(&g);
            } else {
                let gap = gtk::Box::new(gtk::Orientation::Vertical, 0);
                gap.set_vexpand(true);
                body.append(&gap);
            }
        }
        // keep a line for "n more" when they don't all fit
        // Small has no room for that line: it shows the next two
        let fits = if size == Size::Small { rest.len().min(room) } else if rest.len() > room { room - 1 } else { rest.len() };
        for d in rest.iter().take(fits) {
            body.append(&row(d, size));
        }
        if rest.len() > fits && size != Size::Small {
            body.append(&label(&format!("{} more", rest.len() - fits), "small dim more"));
        }
    });
    c.upcast()
}
