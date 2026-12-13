use chrono::Local;
use gtk4 as gtk;
use gtk4::prelude::*;

use super::{Ctx, Size, Widget, card, clear, label};
use crate::shared::Shared;
use crate::sources::reminders::{self, Cmd, Reminder, State};

pub struct Reminders {
    data: Shared<State>,
    cmd: async_channel::Sender<Cmd>,
}

pub fn new(ctx: &Ctx) -> Option<Box<dyn Widget>> {
    if !ctx.cfg.reminders.enabled {
        return None;
    }
    let data = Shared::new();
    let (tx, rx) = async_channel::unbounded();
    let cmd = reminders::watch(ctx.cfg.reminders.clone(), tx);
    data.feed(rx);
    Some(Box::new(Reminders { data, cmd }))
}

impl Widget for Reminders {
    fn title(&self) -> &'static str {
        "Reminders"
    }
    fn icon(&self) -> &'static str {
        "checkbox-checked-symbolic"
    }
    fn sizes(&self) -> &'static [Size] {
        &[Size::Large, Size::Medium, Size::Small]
    }
    fn build(&self, ctx: &Ctx, size: Size) -> gtk::Widget {
        build(ctx, &self.data, self.cmd.clone(), size)
    }
    fn summary(&self, _: &Ctx, l: &gtk::Label) {
        self.data.bind(l, |l, s| {
            l.set_text(&match (s.items.len(), &s.error) {
                (0, Some(_)) => "Can't load".into(),
                (0, None) => "All done".into(),
                (n, _) => format!("{n} open"),
            })
        });
    }
}

/// Which group a reminder falls in, and the short due text at the end of its row.
fn when(r: &Reminder, now: &chrono::DateTime<Local>) -> (Group, String, &'static str) {
    let Some(due) = r.due else { return (Group::Later, String::new(), "dim") };
    let days = (due.date_naive() - now.date_naive()).num_days();
    match days {
        _ if due < *now => (Group::Overdue, if days == 0 { due.format("%H:%M").to_string() } else { due.format("%a %-d").to_string() }, "red"),
        0 => (Group::Today, due.format("%H:%M").to_string(), "orange"),
        1..=6 => (Group::Week, due.format("%a").to_string(), "dim"),
        _ => (Group::Later, due.format("%-d %b").to_string(), "dim"),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Overdue,
    Today,
    Week,
    Later,
}

impl Group {
    fn name(self) -> &'static str {
        match self {
            Group::Overdue => "Overdue",
            Group::Today => "Today",
            Group::Week => "This week",
            Group::Later => "Later",
        }
    }
}

/// Large: grouped by when they're due (overdue, today, this week, later) with a field to add
/// one. Medium: the first three, due at the end of the row. Small: the count and the first titles.
fn build(hub: &Ctx, data: &Shared<State>, cmd: async_channel::Sender<Cmd>, size: Size) -> gtk::Widget {
    let c = card("reminders", size);

    let title = label("Reminders", "");
    let header = super::head(&title, None);
    let chip = super::chip("");
    header.insert_child_after(&chip, Some(&title));
    let spinner = gtk::Spinner::new();
    let count = label("", "head-right");
    super::fixed(&count);
    header.append(&spinner);
    header.append(&count);
    header.set_tooltip_text(Some("Refresh"));
    c.append(&header);

    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.add_css_class("rem-list");
    list.set_vexpand(true);
    c.append(&list);

    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("New reminder"));
    entry.add_css_class("rem-entry");
    entry.set_primary_icon_name(Some("list-add-symbolic"));
    {
        let cmd = cmd.clone();
        entry.connect_activate(move |e| {
            let text = e.text().trim().to_string();
            if !text.is_empty() {
                let _ = cmd.send_blocking(Cmd::Create(text));
                e.set_text("");
            }
        });
    }
    if size == Size::Large {
        c.append(&entry);
    }

    {
        let cmd = cmd.clone();
        super::on_click(&header, move || {
            let _ = cmd.send_blocking(Cmd::Refresh);
        });
    }

    // lines the list has room for, group headings included
    let room = match size {
        Size::Large => hub.cfg.reminders.max_items.max(1) + 3,
        Size::Medium => 4,
        _ => 3,
    };
    data.bind(&c, move |_, state| {
        if state.loading { spinner.start() } else { spinner.stop() }
        spinner.set_visible(state.loading);
        count.set_text(&state.items.len().to_string());
        let now = Local::now();
        let rows: Vec<_> = state.items.iter().map(|r| (r, when(r, &now))).collect();
        let overdue = rows.iter().filter(|(_, w)| w.0 == Group::Overdue).count();
        let today = rows.iter().filter(|(_, w)| w.0 == Group::Today).count();
        chip.remove_css_class("red");
        if overdue > 0 {
            chip.set_text(&format!("{overdue} overdue"));
            chip.add_css_class("red");
        } else if today > 0 {
            chip.set_text(&format!("{today} due today"));
        }
        chip.set_visible((overdue > 0 || today > 0) && size != Size::Small);

        clear(&list);
        if let Some(e) = &state.error {
            list.append(&label(e, "small red"));
        }
        if state.items.is_empty() && state.error.is_none() {
            let done = label(if state.loading { "Loading…" } else { "All done" }, "dim");
            done.set_xalign(0.5);
            done.set_vexpand(true);
            list.append(&done);
            return;
        }
        let mut left = room as i32;
        let mut group = None;
        let mut shown = 0;
        for (r, (g, due, class)) in &rows {
            let grouped = size == Size::Large;
            let need = if grouped && group != Some(*g) { 2 } else { 1 };
            // keep a line for "n more" unless this is the last one
            let last = shown + 1 == rows.len();
            if left < need + if last { 0 } else { 1 } {
                break;
            }
            if grouped && group != Some(*g) {
                let h = super::group(g.name());
                if group.is_some() {
                    h.add_css_class("gap");
                }
                list.append(&h);
                group = Some(*g);
                left -= 1;
            }
            if size == Size::Small {
                list.append(&label(&r.title, "rem-title small-row"));
            } else {
                list.append(&row(r, due, class, &cmd));
            }
            left -= 1;
            shown += 1;
        }
        if rows.len() > shown {
            list.append(&label(&format!("{} more", rows.len() - shown), "small dim more"));
        }
    });
    c.upcast()
}

fn row(r: &Reminder, due: &str, due_class: &str, cmd: &async_channel::Sender<Cmd>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.add_css_class("rem-row");

    let tick = gtk::Button::new();
    tick.add_css_class("rem-tick");
    if due_class != "dim" {
        tick.add_css_class(due_class);
    }
    tick.set_valign(gtk::Align::Center);
    tick.set_tooltip_text(Some("Mark as done"));
    let id = r.id.clone();
    let cmd = cmd.clone();
    let row_weak = row.downgrade();
    tick.connect_clicked(move |b| {
        b.add_css_class("done");
        b.set_sensitive(false);
        if let Some(row) = row_weak.upgrade() {
            row.add_css_class("leaving");
        }
        // let the fill animation play before the row goes
        let cmd = cmd.clone();
        let id = id.clone();
        gtk4::glib::timeout_add_local_once(std::time::Duration::from_millis(450), move || {
            let _ = cmd.send_blocking(Cmd::Complete(id));
        });
    });
    row.append(&tick);

    let title = label(&r.title, "rem-title");
    title.set_hexpand(true);
    row.append(&title);
    let d = label(due, &format!("rem-due {due_class}"));
    super::fixed(&d);
    row.append(&d);
    row
}
