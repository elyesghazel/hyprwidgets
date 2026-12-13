use std::cell::RefCell;
use std::rc::Rc;

use chrono::{Datelike, Local};
use gtk4 as gtk;
use gtk4::prelude::*;

use super::{Ctx, Size, Widget, card, clear, label, open_url};
use crate::shared::Shared;
use crate::sources::weather::{self, describe};

pub struct Weather {
    data: Shared<weather::Weather>,
}

pub fn new(ctx: &Ctx) -> Option<Box<dyn Widget>> {
    Some(Box::new(Weather { data: weather::shared(&ctx.cfg.weather) }))
}

impl Widget for Weather {
    fn title(&self) -> &'static str {
        "Weather"
    }
    fn icon(&self) -> &'static str {
        "weather-few-clouds-symbolic"
    }
    fn sizes(&self) -> &'static [Size] {
        &[Size::Small, Size::Mini, Size::Medium, Size::Large]
    }
    fn build(&self, ctx: &Ctx, size: Size) -> gtk::Widget {
        build(ctx, &self.data, size)
    }
    fn summary(&self, _: &Ctx, l: &gtk::Label) {
        self.data.bind(l, |l, w| {
            l.set_text(&if w.error.is_some() { "—".into() } else { format!("{:.0}° {}", w.temp, describe(w.code, w.is_day).1) })
        });
    }
}

fn big(text: &str, class: &str) -> gtk::Label {
    let l = label(text, class);
    l.set_ellipsize(gtk4::pango::EllipsizeMode::None);
    l.set_max_width_chars(-1);
    l
}

fn icon(px: i32) -> gtk::Image {
    let i = gtk::Image::new();
    i.set_pixel_size(px);
    i
}

/// The temperature over the next hours as a line, with a faint baseline and a tick at "now".
fn curve(temps: Rc<RefCell<Vec<f64>>>, height: i32) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.add_css_class("weather-curve");
    area.set_content_height(height);
    area.set_hexpand(true);
    area.set_draw_func(move |a, cr, w, h| {
        let t = temps.borrow();
        if t.len() < 2 {
            return;
        }
        let (w, h) = (w as f64, h as f64);
        let (lo, hi) = t.iter().fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        let span = (hi - lo).max(3.0);
        let pad = 4.0;
        let y = |v: f64| pad + (1.0 - (v - lo) / span) * (h - 2.0 * pad - 6.0);
        let x = |i: usize| i as f64 / (t.len() - 1) as f64 * (w - 2.0) + 1.0;
        let c = a.color();
        // dashed baseline
        cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, 0.22);
        cr.set_line_width(1.0);
        cr.set_dash(&[2.0, 3.0], 0.0);
        cr.move_to(0.0, h - 1.5);
        cr.line_to(w, h - 1.5);
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);
        // the line, in the accent color the widget carries
        let acc = super::accent_of(a);
        cr.set_source_rgb(acc.0, acc.1, acc.2);
        cr.set_line_width(1.8);
        cr.set_line_join(gtk::cairo::LineJoin::Round);
        cr.move_to(x(0), y(t[0]));
        for (i, v) in t.iter().enumerate().skip(1) {
            cr.line_to(x(i), y(*v));
        }
        let _ = cr.stroke();
        cr.arc(x(0), y(t[0]), 2.6, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();
    });
    area
}

/// "rain 17h", "snow 21h" for the first wet hour ahead, else the hour in the middle.
fn wet_label(hours: &[weather::Hour]) -> String {
    match hours.iter().skip(1).find(|h| weather::wet(h.code)) {
        Some(h) => format!("{} {}h", if (71..=77).contains(&h.code) || matches!(h.code, 85 | 86) { "snow" } else { "rain" }, h.hour),
        None => hours.get(hours.len() / 2).map(|h| format!("{}h", h.hour)).unwrap_or_default(),
    }
}

fn build(ctx: &Ctx, data: &Shared<weather::Weather>, size: Size) -> gtk::Widget {
    let c = card("weather", size);
    let loc = ctx.cfg.weather.location.clone();
    super::on_click(&c, move || open_url(&format!("https://www.windy.com/?{}", loc.replace(' ', "+"))));

    let place = label("", "");
    let temp = big("", "weather-temp");
    let now_icon = icon(16);
    now_icon.add_css_class("accent");
    let cond = label("", "weather-cond");
    let range = label("", "weather-range dim");
    super::fixed(&range);
    let temps: Rc<RefCell<Vec<f64>>> = Rc::default();
    let line = curve(temps.clone(), if size == Size::Small { 40 } else { 46 });
    line.add_css_class("accent");
    let ticks = gtk::CenterBox::new();
    ticks.add_css_class("weather-ticks");
    let (t0, t1, t2) = (label("now", "tiny dim"), label("", "tiny dim"), label("", "tiny dim"));
    for l in [&t0, &t1, &t2] {
        super::fixed(l);
    }
    ticks.set_start_widget(Some(&t0));
    ticks.set_center_widget(Some(&t1));
    ticks.set_end_widget(Some(&t2));
    let days = gtk::Box::new(gtk::Orientation::Vertical, 2);
    days.add_css_class("weather-days");

    let header = || {
        let h = super::head(&place, None);
        h.append(&now_icon);
        h
    };
    match size {
        Size::Mini => {
            now_icon.set_pixel_size(20);
            now_icon.set_halign(gtk::Align::Center);
            temp.add_css_class("mini");
            temp.set_xalign(0.5);
            temp.set_vexpand(true);
            c.append(&now_icon);
            c.append(&temp);
        }
        // place and icon, now with today's range, the next twelve hours as a curve
        Size::Small => {
            c.append(&header());
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            range.set_valign(gtk::Align::End);
            range.add_css_class("weather-range-inline");
            row.append(&temp);
            row.append(&range);
            c.append(&row);
            let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
            spacer.set_vexpand(true);
            c.append(&spacer);
            c.append(&line);
            c.append(&ticks);
        }
        // Medium: now and the condition, the curve beside it. Large: plus five days.
        Size::Medium | Size::Large => {
            c.append(&header());
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 18);
            let left = gtk::Box::new(gtk::Orientation::Vertical, 2);
            left.set_size_request(120, -1);
            left.append(&temp);
            left.append(&cond);
            left.append(&range);
            let right = gtk::Box::new(gtk::Orientation::Vertical, 4);
            right.set_hexpand(true);
            right.set_valign(gtk::Align::End);
            right.append(&line);
            right.append(&ticks);
            row.append(&left);
            row.append(&right);
            row.set_vexpand(size == Size::Medium);
            row.set_valign(gtk::Align::Center);
            c.append(&row);
            if size == Size::Large {
                let sep = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                sep.add_css_class("weather-sep");
                c.append(&sep);
                days.set_vexpand(true);
                c.append(&days);
            }
        }
    }

    data.bind(&c, move |c, w| {
        if let Some(e) = &w.error {
            place.set_text("Weather");
            temp.set_text("—");
            cond.set_text(e);
            range.set_text("");
            return;
        }
        c.remove_css_class("night");
        if !w.is_day {
            c.add_css_class("night");
        }
        let (name, text) = describe(w.code, w.is_day);
        place.set_text(&w.place);
        temp.set_text(&format!("{:.0}°", w.temp));
        now_icon.set_icon_name(Some(name));
        cond.set_text(text);
        range.set_text(&format!("\u{2191}{:.0} \u{2193}{:.0}", w.high, w.low));
        *temps.borrow_mut() = w.hours.iter().map(|h| h.temp).collect();
        line.queue_draw();
        t1.set_text(&wet_label(&w.hours));
        t2.set_text(&w.hours.last().map(|h| format!("{}h", h.hour)).unwrap_or_default());

        clear(&days);
        let today = Local::now().date_naive();
        let (lo, hi) = w.days.iter().fold((f64::MAX, f64::MIN), |(lo, hi), d| (lo.min(d.low), hi.max(d.high)));
        for d in w.days.iter().take(5) {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            row.add_css_class("weather-day");
            let name = label(&if d.date == today { "Today".into() } else { d.date.weekday().to_string() }, "weather-day-name");
            name.set_size_request(46, -1);
            let ic = icon(16);
            ic.set_icon_name(Some(describe(d.code, true).0));
            let low = big(&format!("{:.0}°", d.low), "small dim");
            low.set_size_request(28, -1);
            low.set_xalign(1.0);
            // a bar for the day's range on the week's scale, like the Weather app
            let track = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            track.add_css_class("weather-track");
            track.set_hexpand(true);
            track.set_valign(gtk::Align::Center);
            let span = (hi - lo).max(1.0);
            let lead = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            let fill = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            fill.add_css_class("weather-fill");
            let width = 110.0;
            lead.set_size_request(((d.low - lo) / span * width) as i32, -1);
            fill.set_size_request((((d.high - d.low) / span) * width).max(6.0) as i32, -1);
            track.append(&lead);
            track.append(&fill);
            let high = big(&format!("{:.0}°", d.high), "small");
            high.set_size_request(28, -1);
            high.set_xalign(1.0);
            row.append(&name);
            row.append(&ic);
            row.append(&low);
            row.append(&track);
            row.append(&high);
            days.append(&row);
        }
    });
    c.upcast()
}
