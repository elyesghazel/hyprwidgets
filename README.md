<p align="center">
  <img src="assets/logo-256.png" width="128" alt="hyprwidgets logo">
</p>

<h1 align="center">hyprwidgets</h1>

<p align="center">Desktop widgets for Hyprland: your week, the weather, reminders, device batteries and more, right on the wallpaper. They show up on empty workspaces and fade out when a window opens.</p>

<p align="center"><code>curl -fsSL https://raw.githubusercontent.com/elyesghazel/hyprwidgets/main/get.sh | sh</code></p>

<p align="center">
  <img src="assets/screenshot.png" width="720" alt="Clock, weather, Find My, calendar, reminders and Pulse widgets in the ember theme">
</p>

## Widgets

| | What it shows | Needs |
|---|---|---|
| **Clock** | Time, date, week number, your next event and the sunrise or sunset | |
| **Weather** | Now, high and low, the next twelve hours as a curve with when the rain starts, five days at Large | nothing, [Open-Meteo](https://open-meteo.com) has no API key |
| **Calendar** | This week as a strip and the day you pick as a timeline ("free until 16:00", "in 1h 6m"), or a month you can page through. `agenda` is the same widget as a list | any iCal link: Google, iCloud, Outlook, Proton, Fastmail |
| **Reminders** | Apple Reminders grouped into overdue, today, this week and later. Tick them off or add new ones | [pyicloud](#apple-reminders-and-find-my) |
| **Find My** | Battery and last seen of your iPhone, Watch, Mac and AirPods. Low ones in red, charging in green | [pyicloud](#apple-reminders-and-find-my) |
| **Now playing** | Any MPRIS player (Spotify, browsers, mpv) with art, progress and controls. Hides when nothing plays | `playerctl` |
| **Pulse** | Recovery, sleep and strain with the last seven days as bars | a command that prints [some JSON](#pulse) |

Every monitor gets its own set. The widgets only show on workspaces without windows (or always, if you want), so they never cover your work.

## Sizes and layout

<p align="center">
  <img src="assets/sizes.png" width="720" alt="The weather widget at Mini, Small, Medium and Large">
</p>

The desktop is a grid, like widgets on an iPad. Every widget comes in up to four sizes, Mini (1×1), Small (2×2), Medium (4×2) and Large (4×4), and each size has its own layout: the weather above goes from just the temperature to a curve to a five-day forecast.

- **Move** a card by dragging it. A dashed outline shows the free cells it lands on.
- **Resize** it by dragging its bottom-right corner, or right-click and pick a size.
- **Collapse** it with the arrow in its corner. It shrinks to one line ("17:40", "3 open", "iPhone 64%"); click it to open it again.

Where everything sits is saved in `~/.local/state/hyprwidgets/layout.json`.

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/elyesghazel/hyprwidgets/main/get.sh | sh
```

This builds hyprwidgets into `~/.local/bin` and runs `hyprwidgets setup`, which starts it with Hyprland, turns on blur behind the cards, adds **Hyprwidgets** and **Hyprwidgets Settings** to your app launcher and writes a starter config. Your own Hyprland config is left alone; the lines go into `~/.config/hypr/hyprwidgets-setup.lua` (or `.conf`).

On Arch it installs GTK 4, `gtk4-layer-shell` and Rust first; elsewhere it prints the package command for you. Run the same line again to update, or add `-s -- --uninstall` after `sh` to remove it (your config stays).

<details>
<summary>Build it by hand</summary>

```sh
sudo pacman -S --needed gtk4 gtk4-layer-shell playerctl rust   # Arch
git clone https://github.com/elyesghazel/hyprwidgets
cd hyprwidgets
cargo build --release
install -Dm755 target/release/hyprwidgets ~/.local/bin/hyprwidgets
hyprwidgets setup
```
</details>

## Settings

<p align="center"><img src="assets/settings.png" width="680" alt="The settings window, showing the theme previews"></p>

Open **Hyprwidgets Settings** from your launcher, right-click a card and pick **Settings…**, or run `hyprwidgets settings`.

- **Look**: themes previewed on your own wallpaper, card opacity and an accent color. The desktop changes as you click.
- **Widgets**: which cards are on the desktop and when they show.
- **Calendars**: paste your iCal links.
- **Setup**: checks autostart, blur, the launcher entries and Reminders, and fixes what's missing.

Everything lands in `~/.config/hyprwidgets/config.toml`, comments included, and the widgets reload as soon as the file is saved, by the settings or by your editor. Every key is explained in [`config.example.toml`](config.example.toml).

| Command | |
|---|---|
| `hyprwidgets` | start the widgets (if they're already running, open the settings) |
| `hyprwidgets settings [look\|widgets\|calendars\|setup]` | open the settings |
| `hyprwidgets setup` | autostart, blur, launcher entries |
| `hyprwidgets restart` / `quit` | restart or stop the widgets |

## Setting up the widgets

Clock, weather and now playing work right away. Set your place:

```toml
widgets = ["clock", "weather", "calendar", "reminders", "findmy", "media"]

[weather]
location = "Zurich"     # or latitude = 47.37 and longitude = 8.54
```

### Calendars

hyprwidgets reads calendars through their iCal link: no sign-in, no OAuth app. Add one block per calendar, in the settings or the config:

```toml
[[calendar.sources]]
name = "Personal"
url = "https://calendar.google.com/calendar/ical/you%40gmail.com/private-xxxxxxxx/basic.ics"
color = "#0a84ff"
```

<details>
<summary>Where to find the link</summary>

- **Google**: open [Google Calendar](https://calendar.google.com) on a computer, gear → **Settings**, pick the calendar on the left, scroll to **Integrate calendar** and copy **Secret address in iCal format**. Keep it private, anyone with it can read the calendar. Work and school accounts sometimes have it switched off; then export the calendar and point `url` at the `.ics` file (it won't update by itself). Google refreshes these feeds every few hours, so new events can take a while.
- **iCloud**: in the Calendar app on iPhone tap ⓘ next to a calendar and turn on **Public Calendar**; on a Mac right-click it → **Share Calendar** → **Public Calendar**. The `webcal://` link works as is. A public link is readable by anyone who has it.
- **Outlook / Microsoft 365**: Settings → Calendar → Shared calendars → **Publish a calendar**, copy the ICS link.
- **Proton, Fastmail, Nextcloud**: use their "share via link" or "subscribe" URL ending in `.ics`.
- **A file**: `url = "~/calendars/uni.ics"`.

</details>

Double-click a day to open it in Google Calendar. Change `open` under `[calendar]` for another site, or set `open_command` to run a program instead.

### Apple Reminders and Find My

Apple has no public API for these, so hyprwidgets uses [pyicloud](https://github.com/timlaing/pyicloud), which talks to iCloud the way icloud.com does. Set it up once and both widgets work:

1. Install it with [uv](https://docs.astral.sh/uv/):

   ```sh
   uv tool install 'pyicloud[cli]'
   ```

2. Sign in. pyicloud keeps its login under `$TMPDIR`, so point that at a folder that survives a reboot:

   ```sh
   TMPDIR=~/.local/state icloud auth login --username you@icloud.com
   ```

   Enter your Apple ID password and the code from your iPhone. The password goes into your system keyring.

3. Check it:

   ```sh
   TMPDIR=~/.local/state icloud reminders list
   ```

**Reminders**: tick the circle to complete one, type in **New reminder** and press Enter to add one. Click the heading to refresh. To use a single list, take its id from `icloud reminders lists` and set `list_id` under `[reminders]`.

**Find My**: add `"findmy"` to `widgets`. It shows every device, phones first, or just the ones you name:

```toml
[findmy]
devices = ["iPhone", "Watch", "AirPods"]   # part of the name is enough
family = false                             # include Family Sharing devices
```

It only reads battery levels and the time each device last reported. Locations are never read into the widget or saved. Click the heading to refresh, the rest to open icloud.com/find.

If a card says **Keyring locked**, your keyring isn't unlocked yet. hyprwidgets waits for it instead of popping up password dialogs. Keyrings usually unlock with your login password, but not when you log in automatically. If it says **Signed out**, Apple has ended the session (Find My does this more often than Reminders); run the login command again.

### Pulse

The Pulse card runs a command every 15 minutes and reads one line of JSON from it. It's made for [Pulse](https://github.com/adityaongit/pulse), but anything that prints the same JSON works. Every key is optional:

```json
{"recovery": 72, "band": "green", "hrv": 59, "rhr": 54,
 "sleep_min": 454, "sleep_perf": 82, "debt_min": 45,
 "strain": 6.7, "strain_low": 8, "strain_high": 12, "energy": 64,
 "help": {"label": "HEART_RATE_VARIABILITY", "points": 12},
 "drag": {"label": "SLEEP_QUALITY", "points": -3},
 "history": [{"day": "2026-12-07", "recovery": 64, "sleep_min": 410, "strain": 9.1}, ...]}
```

Recovery and sleep performance go from 0 to 100, strain from 0 to 21. `history` lists the last days, oldest first and today last. If Pulse runs on a server, a small script there can read its `daily_scores` table and print this:

```toml
[pulse]
command = "ssh myserver pulse-widget"
open = "https://pulse.example.com"
```

### Hyprland by hand

`hyprwidgets setup` does this for you. If you'd rather write it yourself:

<details>
<summary>Autostart and blur</summary>

**Lua config** (`hyprland.lua`):

```lua
hl.on("hyprland.start", function()
    hl.exec_cmd("hyprwidgets")
end)

hl.layer_rule({
    name         = "hyprwidgets",
    match        = { namespace = "^hyprwidgets$" },
    blur         = true,
    ignore_alpha = 0.2,
    no_anim      = true,
})
```

**Classic config** (`hyprland.conf`):

```ini
exec-once = hyprwidgets

layerrule = blur, hyprwidgets
layerrule = ignorealpha 0.2, hyprwidgets
layerrule = noanim, hyprwidgets
```

`ignore_alpha` keeps the blur to the cards instead of the whole rectangle around them, and `no_anim` is there because the widgets fade themselves.

</details>

## Themes

| | |
|:---:|:---:|
| <img src="assets/theme-ember.png" width="380" alt="ember theme"><br>ember | <img src="assets/theme-graphite.png" width="380" alt="graphite theme"><br>graphite |
| <img src="assets/theme-catppuccin-mocha.png" width="380" alt="catppuccin-mocha theme"><br>catppuccin-mocha | <img src="assets/theme-nord.png" width="380" alt="nord theme"><br>nord |

hyprwidgets shares its look and palettes with [zunder](https://github.com/elyesghazel/zunder): ember, graphite, catppuccin-mocha and -latte, rose-pine and -dawn, gruvbox-dark, tokyo-night, nord, everforest-dark, dracula, kanagawa and one-dark. The default, `theme = "zunder"`, follows whatever zunder is set to, your own zunder themes included, and switches along with it.

For anything else, put CSS in `~/.config/hyprwidgets/style.css`. It loads on top of the [built-in stylesheet](src/style.css) and can use the palette colors `@bg @fg @muted @faint @ghost @accent @green @sel @hover` and `@card` (the background at your opacity):

```css
/* rounder cards, no border */
.card { border-radius: 16px; border: none; }

/* a different color for the clock's heading */
.clock .head-title { color: @green; }
```

Each card has `.card`, its widget's name (`.clock`, `.weather`, `.calendar`, `.agenda`, `.reminders`, `.findmy`, `.media`, `.pulse`) and its size (`.mini`, `.small`, `.medium`, `.large`). A collapsed card is `.card.pill`. Headings are `.head` with `.head-title` and `.head-right`.

## Writing a widget

A widget is one Rust type that implements this trait, plus one line in [`src/widgets/mod.rs`](src/widgets/mod.rs):

```rust
pub trait Widget {
    fn title(&self) -> &'static str;                       // shown when collapsed
    fn icon(&self) -> &'static str;                        // symbolic icon name
    fn sizes(&self) -> &'static [Size];                    // the first is the default
    fn build(&self, ctx: &Ctx, size: Size) -> gtk::Widget; // one card, per monitor and size
    fn summary(&self, ctx: &Ctx, label: &gtk::Label) {}    // the collapsed line
}

pub const REGISTRY: &[(&str, Constructor)] = &[
    ("clock", clock::new),
    // ("yours", yours::new),
];
```

`new` starts the data source, a thread that sends updates into a `Shared<T>`, and returns the widget. `build` lays out one card of the given size (`card(name, size)` gives you an empty one) and binds its labels to the `Shared<T>`. The module also has small helpers for the common pieces: `head`, `kv` rows, `group` labels, `chip`, `bars`. [`clock.rs`](src/widgets/clock.rs) is the smallest example; [`findmy.rs`](src/widgets/findmy.rs) has a background source, a cache and all four sizes.

## Troubleshooting

- **Nothing shows**: the widgets only appear on empty workspaces. Switch to one, or set `show = "always"`. Errors go to `~/.local/state/hyprwidgets/log`, or run `hyprwidgets quit; hyprwidgets` in a terminal to see them.
- **A card won't go where I drag it**: something already sits there. Cards that are hidden (now playing with nothing playing) step aside when you drop another card on their spot.
- **A card is stuck somewhere odd**: Settings → Setup → Card positions → Reset.
- **Hard to read on a bright wallpaper**: raise the opacity in Settings → Look.
- **Wrong monitor**: `monitors = ["DP-1"]` limits them to the outputs you list (`hyprctl monitors` shows the names).
- **The calendar is empty**: open the `.ics` link in a browser. It should download a file that starts with `BEGIN:VCALENDAR`.
- **Weather can't find your place**: use the English name, or set `latitude` and `longitude`.

## License

MIT
