use chrono::{DateTime, Datelike, Local};
use gtk4 as gtk;
use gtk4::prelude::*;

use super::{Ctx, Size, Widget, card, kv, label};
use crate::config;
use crate::shared::Shared;
use crate::sources::calendar::{self, Agenda};
use crate::sources::weather::{self, Weather};

/// The time, plus what's next in the calendar and when the sun sets, from the sources the
/// calendar and weather cards share.
pub struct Clock {
    agenda: Option<Shared<Agenda>>,
    weather: Shared<Weather>,
}

pub fn new(ctx: &Ctx) -> Option<Box<dyn Widget>> {
    let agenda = (!ctx.cfg.calendar.sources.is_empty()).then(|| calendar::shared(&ctx.cfg.calendar));
    Some(Box::new(Clock { agenda, weather: weather::shared(&ctx.cfg.weather) }))
}

impl Widget for Clock {
    fn title(&self) -> &'static str {
        "Clock"
    }
    fn icon(&self) -> &'static str {
        "preferences-system-time-symbolic"
    }
    fn sizes(&self) -> &'static [Size] {
        &[Size::Small, Size::Mini, Size::Medium]
    }
    fn build(&self, ctx: &Ctx, size: Size) -> gtk::Widget {
        build(ctx, self, size)
    }
    fn summary(&self, ctx: &Ctx, l: &gtk::Label) {
        let twelve = ctx.cfg.clock.twelve_hour;
        ctx.now.bind(l, move |l, now| l.set_text(&super::time(now, twelve)));
    }
}

fn big(class: &str) -> gtk::Label {
    let l = label("", class);
    l.set_ellipsize(gtk4::pango::EllipsizeMode::None);
    l.set_max_width_chars(-1);
    l.set_halign(gtk::Align::Start);
    l
}

fn clock_text(cfg: &config::Clock, now: &DateTime<Local>) -> String {
    match (cfg.twelve_hour, cfg.seconds) {
        (true, true) => now.format("%-I:%M:%S").to_string(),
        (true, false) => now.format("%-I:%M").to_string(),
        (false, true) => now.format("%H:%M:%S").to_string(),
        (false, false) => now.format("%H:%M").to_string(),
    }
}

fn week(now: &DateTime<Local>) -> String {
    now.format("%V").to_string().trim_start_matches('0').to_string()
}

/// "16:00 Ship v0.3", "now: Standup", "Tue Dentist"; None when nothing is coming.
fn next_event(a: &Agenda, twelve: bool, now: &DateTime<Local>) -> Option<String> {
    let e = a.events.iter().find(|e| e.upcoming(now) && !e.all_day)?;
    let when = if e.start <= *now {
        "now".to_string()
    } else if e.start.date_naive() == now.date_naive() {
        super::time(&e.start, twelve)
    } else {
        e.start.format("%a").to_string()
    };
    Some(format!("{when} {}", e.title))
}

/// "Sunset 16:38" before sunset, "Sunrise 07:58" after it.
fn sun(w: &Weather, now: &DateTime<Local>) -> Option<(&'static str, String)> {
    if w.sunset.is_empty() {
        return None;
    }
    let hm = now.format("%H:%M").to_string();
    Some(if hm < w.sunset { ("Sunset", w.sunset.clone()) } else { ("Sunrise", w.sunrise.clone()) })
}

/// Fills the "Next" and sun rows on every tick and whenever the sources change.
fn bind_rows(ctx: &Ctx, clock: &Clock, c: &gtk::Box, next: (gtk::Box, gtk::Label), sunrow: (gtk::Box, gtk::Label, gtk::Label)) {
    let twelve = ctx.cfg.clock.twelve_hour;
    let update = {
        let (agenda, weather) = (clock.agenda.clone(), clock.weather.clone());
        move || {
            let now = Local::now();
            let ev = agenda.as_ref().and_then(|a| a.get()).and_then(|a| next_event(&a, twelve, &now));
            next.0.set_visible(ev.is_some());
            next.1.set_text(&ev.unwrap_or_default());
            let s = weather.get().and_then(|w| sun(&w, &now));
            sunrow.0.set_visible(s.is_some());
            if let Some((k, v)) = s {
                sunrow.1.set_text(k);
                sunrow.2.set_text(&v);
            }
        }
    };
    let last = std::cell::Cell::new(String::new());
    let tick = update.clone();
    ctx.now.bind(c, move |_, now| {
        // once a minute is enough
        let m = now.format("%H%M").to_string();
        if last.replace(m.clone()) != m {
            tick();
        }
    });
    if let Some(a) = &clock.agenda {
        let u = update.clone();
        a.bind(c, move |_, _| u());
    }
    clock.weather.bind(c, move |_, _| update());
}

fn sun_row() -> (gtk::Box, gtk::Label, gtk::Label) {
    let (row, v) = kv("Sunset");
    let k = row.first_child().and_downcast::<gtk::Label>().unwrap();
    (row, k, v)
}

fn build(ctx: &Ctx, clock: &Clock, size: Size) -> gtk::Widget {
    let c = card("clock", size);
    let cfg = ctx.cfg.clock.clone();
    match size {
        // the time and the weekday, nothing else
        Size::Mini => {
            let day = label("", "eyebrow accent");
            day.set_xalign(0.5);
            let time = big("clock-time mini");
            time.set_halign(gtk::Align::Center);
            time.set_vexpand(true);
            c.append(&day);
            c.append(&time);
            ctx.now.bind(&c, move |_, now| {
                day.set_text(&now.format("%a").to_string());
                time.set_text(&super::time(now, cfg.twelve_hour).replace(" AM", "").replace(" PM", ""));
            });
        }
        // left: the time and the date. Right: what's next, the sun, how much of the day is gone.
        Size::Medium | Size::Large => {
            let day = label("", "");
            let wk = label("", "");
            c.append(&super::head(&day, Some(&wk)));
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 20);
            row.set_vexpand(true);
            let left = gtk::Box::new(gtk::Orientation::Vertical, 4);
            left.set_valign(gtk::Align::Center);
            let time = big("clock-time large");
            let date = label("", "clock-date");
            left.append(&time);
            left.append(&date);
            let right = gtk::Box::new(gtk::Orientation::Vertical, 2);
            right.set_hexpand(true);
            right.set_valign(gtk::Align::Center);
            let next = kv("Next");
            let sunrow = sun_row();
            let (dayrow, dayv) = kv("Day");
            right.append(&next.0);
            right.append(&sunrow.0);
            right.append(&dayrow);
            row.append(&left);
            row.append(&right);
            c.append(&row);
            bind_rows(ctx, clock, &c, next, sunrow);
            ctx.now.bind(&c, move |_, now| {
                day.set_text(&now.format("%A").to_string());
                wk.set_text(&format!("w{}", week(now)));
                time.set_text(&clock_text(&cfg, now));
                let ampm = if cfg.twelve_hour { now.format(" · %p").to_string() } else { String::new() };
                date.set_text(&format!("{}{ampm}", now.format("%-d %B")));
                let secs = now.time().signed_duration_since(chrono::NaiveTime::MIN).num_seconds() as f64;
                dayv.set_text(&format!("{:.0}% gone", secs / 864.0));
            });
        }
        // weekday and week, the time, the date, then what's next and the sun
        Size::Small => {
            let day = label("", "");
            let wk = label("", "");
            c.append(&super::head(&day, Some(&wk)));
            let time = big("clock-time");
            if cfg.seconds {
                time.add_css_class("seconds");
            }
            let date = label("", "clock-date");
            let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
            spacer.set_vexpand(true);
            let next = kv("Next");
            let sunrow = sun_row();
            c.append(&time);
            c.append(&date);
            c.append(&spacer);
            c.append(&next.0);
            c.append(&sunrow.0);
            bind_rows(ctx, clock, &c, next, sunrow);
            ctx.now.bind(&c, move |_, now| {
                day.set_text(&now.format("%A").to_string());
                wk.set_text(&format!("w{}", week(now)));
                time.set_text(&clock_text(&cfg, now));
                let suffix = if cfg.twelve_hour { now.format(" · %p").to_string() } else { String::new() };
                date.set_text(&format!("{} · day {}{suffix}", now.format("%-d %b"), now.ordinal()));
            });
        }
    }
    c.upcast()
}
