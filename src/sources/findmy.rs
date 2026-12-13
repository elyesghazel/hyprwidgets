//! Find My devices through the pyicloud CLI (see [`icloud`]): battery and when each was last
//! seen. Coordinates are never kept, only the time of the last fix.

use std::time::Duration;

use chrono::{DateTime, Local, TimeZone};
use serde::{Deserialize, Serialize};

use super::icloud::{self, LOCKED};
use super::reminders::recv_timeout;
use crate::config::{self, FindMy as Cfg};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Device {
    pub name: String,
    /// iPhone, iPad, Watch, MacBookPro, Accessory ...
    pub class: String,
    /// 0-1, None when the device doesn't report it.
    pub battery: Option<f64>,
    pub charging: bool,
    /// Last location fix, the closest thing to "last seen".
    pub seen: Option<i64>,
}

impl Device {
    pub fn seen(&self) -> Option<DateTime<Local>> {
        self.seen.and_then(|ms| Local.timestamp_millis_opt(ms).single())
    }
}

#[derive(Clone, Default)]
pub struct State {
    pub devices: Vec<Device>,
    pub error: Option<String>,
    pub loading: bool,
}

#[derive(Deserialize)]
struct Row {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    device_class: Option<String>,
    #[serde(default)]
    battery_level: Option<f64>,
    #[serde(default)]
    battery_status: Option<String>,
    #[serde(default)]
    location: Option<Location>,
}

#[derive(Deserialize)]
struct Location {
    #[serde(default, rename = "timeStamp")]
    time_stamp: Option<i64>,
}

/// Starts the worker. Sending on the returned channel refreshes now.
pub fn watch(cfg: Cfg, tx: async_channel::Sender<State>) -> async_channel::Sender<()> {
    let (cmd_tx, cmd_rx) = async_channel::unbounded::<()>();
    let cache = config::cache_dir().join("findmy.json");
    std::thread::spawn(move || {
        let mut state = State { loading: true, ..Default::default() };
        if let Some(d) = std::fs::read_to_string(&cache).ok().and_then(|t| serde_json::from_str(&t).ok()) {
            state.devices = d;
        }
        let _ = tx.send_blocking(state.clone());
        let mut first = true;
        // right after a sign-in Apple answers before the devices have reported: ask again soon
        let mut empty = false;
        loop {
            if !first {
                let wait = if state.error.as_deref() == Some(LOCKED) || empty { 30 } else { cfg.refresh.max(1) * 60 };
                if recv_timeout(&cmd_rx, Duration::from_secs(wait)).is_err() {
                    return;
                }
            }
            first = false;
            state.loading = true;
            let _ = tx.send_blocking(state.clone());
            match fetch(&cfg) {
                Ok(d) => {
                    empty = !d.is_empty() && d.iter().all(|x| x.battery.is_none() && x.seen.is_none());
                    let _ = std::fs::write(&cache, serde_json::to_string(&d).unwrap_or_default());
                    state.devices = d;
                    state.error = None;
                }
                Err(e) => state.error = Some(e),
            }
            state.loading = false;
            if tx.send_blocking(state.clone()).is_err() {
                return;
            }
        }
    });
    cmd_tx
}

fn fetch(cfg: &Cfg) -> Result<Vec<Device>, String> {
    let mut args = vec!["devices", "list", "--locate"];
    if cfg.family {
        args.push("--with-family");
    }
    let out = icloud::run(&cfg.icloud, &cfg.session_dir, &args, Duration::from_secs(60))?;
    let rows: Vec<Row> = serde_json::from_str(&out).map_err(|e| e.to_string())?;
    Ok(pick(rows.into_iter().map(device).collect(), &cfg.devices))
}

fn device(r: Row) -> Device {
    let status = r.battery_status.unwrap_or_default();
    // offline devices and most accessories report 0 with an Unknown status
    let battery = r.battery_level.filter(|b| *b > 0.0 || status == "NotCharging" || status == "Charging");
    Device {
        name: r.name.or(r.display_name).unwrap_or_else(|| "Device".into()),
        class: r.device_class.unwrap_or_default(),
        battery,
        charging: status == "Charging" || status == "Charged",
        seen: r.location.and_then(|l| l.time_stamp),
    }
}

/// The devices named in the config, in that order, matched loosely ("iPhone" finds
/// "Elyes's iPhone"). Empty config: all of them, phones first, devices without a battery last.
fn pick(all: Vec<Device>, wanted: &[String]) -> Vec<Device> {
    if wanted.is_empty() {
        let mut all = all;
        all.sort_by_key(|d| (d.battery.is_none(), rank(&d.class)));
        return all;
    }
    wanted
        .iter()
        .filter_map(|w| {
            let w = w.to_lowercase();
            all.iter().find(|d| d.name.to_lowercase() == w).or_else(|| all.iter().find(|d| d.name.to_lowercase().contains(&w))).cloned()
        })
        .collect()
}

fn rank(class: &str) -> u8 {
    match class {
        "iPhone" => 0,
        "Watch" => 1,
        "iPad" => 2,
        c if c.starts_with("Mac") => 3,
        _ => 4,
    }
}
