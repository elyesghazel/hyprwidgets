//! Recovery, sleep and strain with their last seven days as bars, plus the numbers behind them.

use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::prelude::*;

use super::{Ctx, Size, Widget, card, label, on_click, open_url};
use crate::shared::Shared;
use crate::sources::pulse::{self, Scores};

pub struct Pulse {
    data: Shared<Scores>,
}

pub fn new(ctx: &Ctx) -> Option<Box<dyn Widget>> {
    let data = Shared::new();
    let (tx, rx) = async_channel::unbounded();
    pulse::watch(ctx.cfg.pulse.clone(), tx);
    data.feed(rx);
    Some(Box::new(Pulse { data }))
}

impl Widget for Pulse {
    fn title(&self) -> &'static str {
        "Pulse"
    }
    fn icon(&self) -> &'static str {
        "emblem-favorite-symbolic"
    }
    fn sizes(&self) -> &'static [Size] {
        &[Size::Medium, Size::Mini, Size::Small, Size::Large]
    }
    fn build(&self, ctx: &Ctx, size: Size) -> gtk::Widget {
        build(ctx, &self.data, size)
    }
    fn summary(&self, _: &Ctx, l: &gtk::Label) {
        self.data.bind(l, |l, s| {
            l.set_text(&match (s.recovery, s.sleep_min) {
                (Some(r), Some(m)) => format!("Recovery {r:.0}% · {}", hm(m)),
                (Some(r), None) => format!("Recovery {r:.0}%"),
                _ => s.error.clone().unwrap_or_else(|| "No data yet".into()),
            })
        });
    }
}

const GREEN: (f64, f64, f64) = (0.65, 0.89, 0.63);
const YELLOW: (f64, f64, f64) = (0.98, 0.89, 0.69);
const RED: (f64, f64, f64) = (0.95, 0.55, 0.66);
const STRAIN: (f64, f64, f64) = (0.98, 0.70, 0.53);

/// "7h34" from minutes.
fn hm(min: f64) -> String {
    let m = min.round() as i64;
    format!("{}h{:02}", m / 60, m % 60)
}

/// A ring with its value in the middle and a caption below.
struct Ring {
    root: gtk::Box,
    area: gtk::DrawingArea,
    value: gtk::Label,
    caption: gtk::Label,
    fraction: Rc<Cell<f64>>,
    color: Rc<Cell<(f64, f64, f64)>>,
}

fn ring(name: &str, color: (f64, f64, f64), px: i32) -> Ring {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    root.set_hexpand(true);
    let fraction = Rc::new(Cell::new(0.0_f64));
    let color = Rc::new(Cell::new(color));
    let area = gtk::DrawingArea::new();
    area.set_content_width(px);
    area.set_content_height(px);
    area.set_halign(gtk::Align::Center);
    {
        let (fraction, color) = (fraction.clone(), color.clone());
        area.set_draw_func(move |a, cr, w, h| {
            let (w, h) = (w as f64, h as f64);
            let lw = (w.min(h) / 11.0).clamp(5.0, 10.0);
            let r = w.min(h) / 2.0 - lw / 2.0 - 1.0;
            let (cx, cy) = (w / 2.0, h / 2.0);
            let (red, green, blue) = color.get();
            let fg = a.color();
            cr.set_line_width(lw);
            cr.set_line_cap(gtk::cairo::LineCap::Round);
            cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, 0.12);
            cr.arc(cx, cy, r, 0.0, 2.0 * PI);
            let _ = cr.stroke();
            let f = fraction.get().clamp(0.0, 1.0);
            if f > 0.0 {
                cr.set_source_rgb(red, green, blue);
                cr.arc(cx, cy, r, -PI / 2.0, -PI / 2.0 + f.max(0.01) * 2.0 * PI);
                let _ = cr.stroke();
            }
        });
    }
    let value = label("–", "pulse-value");
    value.set_xalign(0.5);
    value.set_max_width_chars(-1);
    value.set_ellipsize(gtk4::pango::EllipsizeMode::None);
    value.set_halign(gtk::Align::Center);
    value.set_valign(gtk::Align::Center);
    let over = gtk::Overlay::new();
    over.set_child(Some(&area));
    over.add_overlay(&value);
    over.set_halign(gtk::Align::Center);
    root.append(&over);
    let title = label(name, "eyebrow dim");
    title.set_xalign(0.5);
    title.set_visible(!name.is_empty());
    root.append(&title);
    let caption = label("", "tiny dim");
    caption.set_xalign(0.5);
    caption.set_visible(!name.is_empty());
    root.append(&caption);
    Ring { root, area, value, caption, fraction, color }
}

impl Ring {
    fn set(&self, fraction: f64, value: &str, caption: &str) {
        self.fraction.set(fraction);
        self.value.set_text(value);
        self.caption.set_text(caption);
        self.area.queue_draw();
    }
}

/// Pulse's driver names, as people say them.
fn driver(label: &str) -> &str {
    match label {
        "HEART_RATE_VARIABILITY" => "HRV",
        "RESTING_HEART_RATE" => "Resting HR",
        "SLEEP_QUALITY" => "Sleep",
        "RESPIRATORY_RATE" => "Breathing",
        "SKIN_TEMPERATURE" => "Skin temp",
        other => other,
    }
}

/// One score as a column: name, today's value in its color, the last days as bars.
struct Column {
    root: gtk::Box,
    value: gtk::Label,
    bars: gtk::DrawingArea,
    data: Rc<RefCell<Vec<Option<f64>>>>,
}

fn column(name: &str, color: Option<(f64, f64, f64)>, class: &str, bar_px: i32) -> Column {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 2);
    root.set_hexpand(true);
    root.append(&label(name, "pulse-name"));
    let value = label("–", &format!("pulse-value {class}"));
    super::fixed(&value);
    value.set_halign(gtk::Align::Start);
    root.append(&value);
    let data: Rc<RefCell<Vec<Option<f64>>>> = Rc::default();
    let bars = super::bars(data.clone(), color, bar_px);
    bars.set_margin_top(6);
    root.append(&bars);
    Column { root, value, bars, data }
}

impl Column {
    fn set(&self, value: &str, bars: Vec<Option<f64>>) {
        self.value.set_text(value);
        *self.data.borrow_mut() = bars;
        self.bars.queue_draw();
    }
}

/// Mini: the recovery ring. Small: recovery and its week, sleep and strain under it. Medium:
/// recovery, sleep and strain with their last seven days. Large: plus the numbers behind them and
/// what moved recovery.
fn build(ctx: &Ctx, data: &Shared<Scores>, size: Size) -> gtk::Widget {
    let c = card("pulse", size);
    let title = label("Pulse", "");
    let when = label("", "");
    let header = super::head(&title, Some(&when));

    let bar_px = match size {
        Size::Small => 40,
        Size::Medium => 52,
        _ => 96,
    };
    let recovery = column("Recovery", Some(GREEN), "good", bar_px);
    let sleep = column("Sleep", None, "", bar_px);
    let strain = column("Strain", Some(STRAIN), "orange", bar_px);
    let mini = ring("", GREEN, 54);
    let cols = gtk::Box::new(gtk::Orientation::Horizontal, 18);
    cols.add_css_class("pulse-cols");
    cols.set_homogeneous(true);
    cols.set_vexpand(true);
    cols.set_valign(gtk::Align::Center);

    let why = label("", "small pulse-why");
    let side = label("", "small dim pulse-side");
    // Large: the numbers behind the scores, as rows
    let facts = gtk::Box::new(gtk::Orientation::Vertical, 0);
    facts.add_css_class("pulse-facts");
    let fact = |name: &str| {
        let (row, v) = super::kv(name);
        facts.append(&row);
        v
    };
    let f_rhr = fact("Resting HR");
    let f_hrv = fact("HRV");
    let f_energy = fact("Energy");
    let f_debt = fact("Sleep debt");

    match size {
        Size::Mini => {
            mini.value.add_css_class("tiny-value");
            c.append(&mini.root);
            mini.root.set_vexpand(true);
            mini.root.set_valign(gtk::Align::Center);
        }
        Size::Small => {
            c.append(&header);
            recovery.root.set_vexpand(true);
            recovery.root.set_valign(gtk::Align::Center);
            c.append(&recovery.root);
            c.append(&side);
        }
        Size::Medium => {
            c.append(&header);
            for col in [&recovery, &sleep, &strain] {
                cols.append(&col.root);
            }
            c.append(&cols);
        }
        Size::Large => {
            c.append(&header);
            for col in [&recovery, &sleep, &strain] {
                cols.append(&col.root);
            }
            cols.set_vexpand(false);
            c.append(&cols);
            let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
            spacer.set_vexpand(true);
            c.append(&spacer);
            c.append(&facts);
            c.append(&why);
        }
    }

    let open = ctx.cfg.pulse.open.clone();
    if !open.is_empty() {
        on_click(&c, move || open_url(&open));
    }

    data.bind(&c, move |_, s| {
        if let Some(e) = &s.error
            && s.recovery.is_none()
            && s.history.is_empty()
        {
            when.set_text("");
            side.set_text(e);
            why.set_text(e);
            for col in [&recovery, &sleep, &strain] {
                col.set("–", Vec::new());
            }
            mini.set(0.0, "–", "");
            return;
        }
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        when.set_text(&if !s.history.is_empty() {
            format!("{} days", s.history.len())
        } else if s.day == today || s.day.is_empty() {
            "Today".into()
        } else {
            s.day.clone()
        });

        let color = match s.band.as_deref() {
            Some("red") => RED,
            Some("yellow") => YELLOW,
            _ => GREEN,
        };
        mini.color.set(color);
        mini.set(s.recovery.unwrap_or(0.0) / 100.0, &s.recovery.map_or("–".into(), |r| format!("{r:.0}")), "");
        let max_sleep = s.history.iter().filter_map(|d| d.sleep_min).fold(540.0_f64, f64::max);
        recovery.set(&s.recovery.map_or("–".into(), |r| format!("{r:.0}")), s.history.iter().map(|d| d.recovery.map(|v| v / 100.0)).collect());
        sleep.set(&s.sleep_min.map_or("–".into(), hm), s.history.iter().map(|d| d.sleep_min.map(|v| v / max_sleep)).collect());
        strain.set(&s.strain.map_or("–".into(), |v| format!("{v:.1}")), s.history.iter().map(|d| d.strain.map(|v| v / 21.0)).collect());

        let or_dash = |v: Option<String>| v.unwrap_or_else(|| "–".into());
        f_rhr.set_text(&or_dash(s.rhr.map(|v| format!("{v:.0} bpm"))));
        f_hrv.set_text(&or_dash(s.hrv.map(|v| format!("{v:.0} ms"))));
        f_energy.set_text(&or_dash(s.energy.map(|v| format!("{v:.0}%"))));
        f_debt.set_text(&or_dash(s.debt_min.map(hm)));
        let mut small = Vec::new();
        if let Some(m) = s.sleep_min {
            small.push(format!("Sleep {}", hm(m)));
        }
        if let Some(v) = s.strain {
            small.push(format!("Strain {v:.1}"));
        }
        if small.is_empty() && s.recovery.is_none() {
            small.push("Not scored yet".into());
        }
        side.set_text(&small.join(" · "));

        let mut reasons = Vec::new();
        if let Some(h) = &s.help {
            reasons.push(format!("▲ {} +{:.0}", driver(&h.label), h.points));
        }
        if let Some(d) = &s.drag {
            reasons.push(format!("▼ {} {:.0}", driver(&d.label), d.points));
        }
        why.set_text(&reasons.join("   "));
        why.set_visible(!reasons.is_empty());
    });
    c.upcast()
}
