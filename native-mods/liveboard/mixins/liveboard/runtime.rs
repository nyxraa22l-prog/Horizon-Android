// Live Board: for streaming. A key opens the chat box for a note that shows large at the top of
// the screen for a few seconds; the live chat of TikTok shows as bubbles, in a theme and a place
// the settings panel (F9, or /live) picks, on the screen or floating above the player.
// The note goes through the game's own chat box as `/note text` and is caught before the server
// sees it. The comments come from a small helper that runs in Termux (tools/liveboard) and serves
// them on 127.0.0.1:8765; a thread here asks it once a second. Every comment is queued and shown
// at least a moment, however many arrive at once.
use super::*;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

pub(super) const ID: &str = "liveboard";
pub(super) const DESCRIPTION: &str = "For live streams: a big note at the top of the screen (key N) and the TikTok chat as bubbles with themes, on the screen or floating above you. F9 opens the settings; tap a bubble to pop it (needs the Termux helper for the chat).";
pub(super) const KEY: &str = "note";
pub(super) const DEFAULT_KEY: &str = "key.keyboard.n";
pub(super) const HISTORY_KEY: &str = "history";
pub(super) const DEFAULT_HISTORY_KEY: &str = "key.keyboard.b";
pub(super) const MENU_KEY: &str = "menu";
pub(super) const DEFAULT_MENU_KEY: &str = "key.keyboard.f9";

const ADDR: &str = "127.0.0.1:8765";
const HISTORY: usize = 20;
/// The comments kept for the history panel (key B).
const LOG_MAX: usize = 50;
const PENDING_MAX: usize = 400;
/// A bubble stays at least this long, even when more are waiting.
const MIN_SHOWN: f32 = 1.2;
const NAME_COLORS: [u32; 8] = [0xFF6B6B, 0xFFB36B, 0xFFE36B, 0x8BEA7A, 0x6BE3D6, 0x6BA8FF, 0xB28BFF, 0xFF8BD0];

/// The settings: a row each, its label and the values it cycles through.
const ROWS: [(&str, &[&str]); 18] = [
    ("Note", &["On", "Off"]),
    ("Note time", &["5 s", "9 s", "15 s"]),
    ("Chat", &["On", "Off"]),
    ("Theme", &["Glass", "Dark", "Neon", "TikTok", "Minimal", "Light", "Ocean", "Sunset", "Candy", "Matrix", "Tooltip", "Gold", "TikTok Live"]),
    ("Size", &["Small", "Medium", "Large"]),
    ("Opacity", &["40%", "60%", "80%", "100%"]),
    ("Bubbles", &["4", "6", "8", "10", "12"]),
    ("Shown for", &["8 s", "14 s", "25 s"]),
    ("Place", &["Right", "Left", "Center"]),
    ("Mode", &["Screen", "Floating"]),
    ("Name colours", &["On", "Off"]),
    ("Filter", &["On", "Off"]),
    ("Distance", &["Near", "Normal", "Far"]),
    ("Rise", &["Off", "Slow", "Normal", "Fast"]),
    ("Sound", &["Ting", "Bell", "Pling", "Orb", "Off"]),
    ("Volume", &["Low", "Medium", "High"]),
    ("Floating style", &["View", "Player", "World"]),
    ("Follow speed", &["Slow", "Medium", "Fast"]),
];

/// The settings menu: its groups and which settings each holds, in order.
const MENU: [(&str, &[usize]); 4] = [
    ("DISPLAY", &[3, 4, 5, 10, 6, 7]),
    ("FLOATING", &[9, 16, 17, 12, 13, 8]),
    ("NOTE", &[0, 1]),
    ("CHAT AND SOUND", &[2, 11, 14, 15]),
];

/// Each sound: the game sound and the two pitches it plays (a short rising pair).
const SOUNDS: [(&str, f32, f32); 4] = [
    ("minecraft:block.note_block.chime", 1.2, 1.78),
    ("minecraft:block.note_block.bell", 1.0, 1.5),
    ("minecraft:block.note_block.pling", 1.0, 1.5),
    ("minecraft:entity.experience_orb.pickup", 1.0, 1.4),
];
const VOLUMES: [f32; 3] = [0.8, 1.5, 2.5];
const DEFAULTS: [u8; 18] = [0, 1, 0, 12, 0, 3, 2, 1, 0, 0, 0, 0, 1, 2, 0, 2, 0, 1];
/// A theme: two lines (name over text) or one, round or square corners, the border (0 none, 1 the
/// viewer's colour), the fill (0 none), the name's colour (0 the viewer's colour) and the text's.
struct Theme {
    single: bool,
    round: bool,
    border: u32,
    fill: u32,
    name: u32,
    text: u32,
    /// A TikTok note in front and a soft glow round the border.
    icon: bool,
}

const fn theme(single: bool, round: bool, border: u32, fill: u32, name: u32, text: u32) -> Theme {
    Theme { single, round, border, fill, name, text, icon: false }
}

const THEMES: [Theme; 13] = [
    theme(false, true, 0x38FFFFFF, 0xA0101820, 0, 0xFFFFFF),
    theme(false, false, 0xFF3A3A3A, 0xF0141414, 0, 0xE8E8E8),
    theme(false, true, 1, 0xE0080818, 0, 0xFFFFFF),
    theme(true, true, 0, 0x80000000, 0, 0xFFFFFF),
    theme(true, false, 0, 0, 0, 0xFFFFFF),
    theme(false, true, 0x40000000, 0xF0F4F4F8, 0x3A5FC8, 0x202020),
    theme(false, true, 0xFF2A9DB8, 0xE0083048, 0x7FE8FF, 0xEAFBFF),
    theme(false, true, 0xFFFF8A5B, 0xE03A1030, 0xFFC08A, 0xFFF0E8),
    theme(false, true, 0xFFFF8BD0, 0xE0481838, 0xFFB6E8, 0xFFFFFF),
    theme(false, false, 0xFF1F7A3A, 0xE0020A04, 0x39FF6A, 0x9CFFB4),
    theme(false, false, 0xC05000FF, 0xF0100010, 0xFFFFAA, 0xFFFFFF),
    theme(false, true, 0xFFE8B84A, 0xE0201808, 0xFFD86B, 0xFFF4D6),
    Theme { single: true, round: true, border: 0xFF2FE6D0, fill: 0xE8141418, name: 0xE6F25A, text: 0xFFFFFF, icon: true },
];

const NOTE_SECS: [f32; 3] = [5.0, 9.0, 15.0];
const SIZES: [f32; 3] = [1.0, 1.25, 1.5];
const OPACITY: [f32; 4] = [0.4, 0.6, 0.8, 1.0];
const COUNTS: [usize; 5] = [4, 6, 8, 10, 12];
const SHOWN: [f32; 3] = [8.0, 14.0, 25.0];

/// Comments the reader thread has fetched and the screen has not taken yet.
static INBOX: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static STARTED: AtomicBool = AtomicBool::new(false);
static LINKED: AtomicBool = AtomicBool::new(false);
static WANT_CHAT: AtomicBool = AtomicBool::new(false);
/// A new comment came on the screen: the tick plays its sound. And the settings hint was asked for.
static SOUND: AtomicBool = AtomicBool::new(false);
/// F9 was pressed: the tick opens the settings menu (or closes it). And the ticks left before the
/// second note of the sound.
static MENU_KEY_HIT: AtomicBool = AtomicBool::new(false);
/// B was pressed: the tick opens or closes the history panel.
static HIST_KEY_HIT: AtomicBool = AtomicBool::new(false);
static SECOND_NOTE: AtomicU8 = AtomicU8::new(0);
const DISTANCE: [f64; 3] = [0.7, 1.0, 1.4];
const RISE: [f64; 4] = [0.0, 0.06, 0.12, 0.2];
/// How long the floating bubbles take to catch up with the player or the view (slow, medium, fast).
const FOLLOW_TAU: [f64; 3] = [0.6, 0.35, 0.2];
/// A bubble that follows the player stays put while they are less than this far from where it was.
const LEASH: f64 = 3.0;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

struct Bubble {
    id: u64,
    name: String,
    text: String,
    at: Instant,
    /// Set when it was tapped: it shrinks and fades for a moment, then is gone.
    pop: Option<Instant>,
    /// Floating mode: where it hangs in the world (its centre when it appeared) and the way it
    /// faces (toward the player at that moment). It stays there, only drifting upward.
    spot: Option<(glam::DVec3, glam::DVec3)>,
    /// The camera position when the spot was taken: with Follow on, the spot moves with the player.
    anchor: glam::DVec3,
    /// How far the bubble has moved along with the player (Player mode).
    off: glam::DVec3,
    /// Where it hangs in the view: right, up and forward of the camera when it appeared (View mode).
    local: glam::DVec3,
}

impl Bubble {
    fn new(name: String, text: String) -> Self {
        Bubble { id: NEXT_ID.fetch_add(1, Ordering::Relaxed), name, text, at: Instant::now(), pop: None, spot: None, anchor: glam::DVec3::ZERO, off: glam::DVec3::ZERO, local: glam::DVec3::ZERO }
    }
}

struct State {
    note: String,
    note_at: Option<Instant>,
    history: Vec<String>,
    loaded: bool,
    settings: [u8; 18],
    /// The view the floating bubbles hang in, turning after the camera with a delay (yaw, pitch).
    view: Option<(f64, f64)>,
    last_frame: Option<Instant>,
    last_eye: glam::DVec3,
    still_since: Option<Instant>,
    blocked: Vec<String>,
    pending: VecDeque<Bubble>,
    shown: Vec<Bubble>,
    /// The history panel is open; `scroll` comments from the newest are skipped.
    panel: bool,
    scroll: usize,
    /// The last comments shown, newest first.
    log: VecDeque<(String, String)>,
    /// Where each bubble was drawn last frame (GUI units), for taps.
    hits: Vec<(u64, [f32; 4])>,
    /// Touches that began on a bubble, so their moves and ends are taken too.
    owned: Vec<u64>,
    /// The left button went down on a bubble, so its release is taken too.
    swallow: bool,
    /// The bubble the crosshair was on last frame; it grows a little.
    aim: u64,
}

impl Default for State {
    fn default() -> Self {
        State {
            note: String::new(),
            note_at: None,
            history: Vec::new(),
            loaded: false,
            settings: DEFAULTS,
            view: None,
            last_frame: None,
            last_eye: glam::DVec3::ZERO,
            still_since: None,
            blocked: Vec::new(),
            pending: VecDeque::new(),
            shown: Vec::new(),
            panel: false,
            scroll: 0,
            log: VecDeque::new(),
            hits: Vec::new(),
            owned: Vec::new(),
            swallow: false,
            aim: 0,
        }
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// The world camera and field of view of the last frame, from the FOV hook.
    static CAMERA: Cell<Option<([f64; 3], f32, f32)>> = Cell::new(None);
    /// The field of view just before a zoom began (see `camera_pos`).
    static FOV_BASE: Cell<f32> = Cell::new(0.0);
    /// When the game last asked for the bubbles drawn in the world (if never, the screen draws them).
    static WORLD_SEEN: Cell<Option<Instant>> = Cell::new(None);
}

fn data_file(game: &Game<'_>, name: &str) -> PathBuf {
    game.native_data_dir(ID).join(name)
}

fn write_file(path: PathBuf, text: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, text);
}

fn load(game: &Game<'_>) {
    STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        if s.loaded {
            return;
        }
        s.loaded = true;
        if let Ok(text) = std::fs::read_to_string(data_file(game, "notes.txt")) {
            s.history = text.lines().filter(|l| !l.trim().is_empty()).take(HISTORY).map(str::to_owned).collect();
        }
        if let Ok(text) = std::fs::read_to_string(data_file(game, "blocked.txt")) {
            s.blocked = text.lines().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty()).collect();
        }
        if let Ok(text) = std::fs::read_to_string(data_file(game, "settings.txt")) {
            for (i, part) in text.trim().split(',').enumerate().take(ROWS.len()) {
                if let Ok(n) = part.trim().parse::<u8>() {
                    if usize::from(n) < ROWS[i].1.len() {
                        s.settings[i] = n;
                    }
                }
            }
        }
    });
}

fn save_settings(game: &Game<'_>, settings: &[u8; 18]) {
    let text: Vec<String> = settings.iter().map(|n| n.to_string()).collect();
    write_file(data_file(game, "settings.txt"), &text.join(","));
}

pub(super) fn key(game: &Game<'_>, key: &str, pressed: bool) {
    if !pressed || !game.native_on(ID) || !game.native_window() {
        return;
    }
    // F9 opens the settings menu, and closes it again from inside it.
    if key == game.native_mod_key(ID, MENU_KEY, DEFAULT_MENU_KEY) {
        MENU_KEY_HIT.store(true, Ordering::Relaxed);
        return;
    }
    if game.native_playing() && key == game.native_mod_key(ID, HISTORY_KEY, DEFAULT_HISTORY_KEY) {
        HIST_KEY_HIT.store(true, Ordering::Relaxed);
        return;
    }
    if game.native_playing() && key == game.native_mod_key(ID, KEY, DEFAULT_KEY) {
        WANT_CHAT.store(true, Ordering::Relaxed);
    }
}

/// Each tick: the chat box opens when the key asked for it, the comment reader starts once, and the
/// pointer is let go while the panel is open under the mouse.
pub(super) fn tick(game: &mut Game<'_>) {
    if !game.native_on(ID) {
        return;
    }
    ensure_reader();
    let stale = STATE.with(|cell| cell.borrow().panel) && (!game.native_playing() || game.player.is_none());
    if stale {
        STATE.with(|cell| cell.borrow_mut().panel = false);
    }
    if HIST_KEY_HIT.swap(false, Ordering::Relaxed) && game.native_playing() {
        STATE.with(|cell| {
            let mut s = cell.borrow_mut();
            s.panel = !s.panel;
            s.scroll = 0;
        });
    }
    pointer_sync(game);
    let (kind, volume) = STATE.with(|cell| {
        let s = cell.borrow();
        (usize::from(s.settings[14]), VOLUMES[usize::from(s.settings[15])])
    });
    if kind < SOUNDS.len() && game.native_playing() {
        if SOUND.swap(false, Ordering::Relaxed) {
            game.audio.play(SOUNDS[kind].0, None, volume, SOUNDS[kind].1);
            SECOND_NOTE.store(4, Ordering::Relaxed);
        } else {
            let left = SECOND_NOTE.load(Ordering::Relaxed);
            if left > 0 {
                SECOND_NOTE.store(left - 1, Ordering::Relaxed);
                if left == 1 {
                    game.audio.play(SOUNDS[kind].0, None, volume, SOUNDS[kind].2);
                }
            }
        }
    } else {
        SOUND.store(false, Ordering::Relaxed);
    }
    if WANT_CHAT.swap(false, Ordering::Relaxed) && game.native_playing() {
        load(game);
        game.open_chat("/note ");
    }
}

/// The attack button went down (a click, or the touch Break button): when the crosshair is on a
/// bubble, the bubble pops and the press is taken, so it does not hit the block behind.
pub(super) fn attack(game: &mut Game<'_>) -> bool {
    if !game.native_on(ID) || !game.native_playing() || STATE.with(|cell| cell.borrow().panel) {
        return false;
    }
    let (floating, aim) = STATE.with(|cell| {
        let s = cell.borrow();
        (s.settings[9] == 1 && s.settings[2] == 0, s.aim)
    });
    // Floating bubbles break only under the crosshair; the screen ones also by centre of the screen.
    let aimed = if floating { (aim != 0).then_some(aim) } else { game.gui_scale().and_then(|b| bubble_at([b.width / 2.0, b.height / 2.0])) };
    match aimed {
        Some(id) => {
            pop(id);
            true
        }
        None => false,
    }
}

/// Each frame, paused or not: the menu answers a tap at once (F9 opens it, its buttons apply).
pub(super) fn frame(game: &mut Game<'_>) {
    if !game.native_on(ID) {
        return;
    }
    menu_tick(game);
}

/// The buttons of the settings page (Options > Mods > Live Board): each setting with its value,
/// then Test chat. A click cycles the value.
pub(super) fn settings(game: &Game<'_>, buttons: &mut Vec<String>) {
    load(game);
    STATE.with(|cell| {
        let s = cell.borrow();
        for (i, (label, values)) in ROWS.iter().enumerate() {
            buttons.push(format!("{label}: {}", values[usize::from(s.settings[i])]));
        }
    });
    buttons.push("Test chat".into());
}

pub(super) fn click(game: &Game<'_>, button: usize) {
    if button < ROWS.len() {
        act(game, Act::Cycle(button));
    } else if button == ROWS.len() {
        act(game, Act::Test);
    }
}

/// The settings menu (the Voice Chat menu's look): F9 or `/live` opens it over the world, F9 or
/// Done closes it. Each tick while it is open: what was clicked is applied and the rows are shown.
fn menu_tick(game: &mut Game<'_>) {
    use horizon_client::options_ui::{Page, voicechat_menu as menu};
    if MENU_KEY_HIT.swap(false, Ordering::Relaxed) {
        if menu::is_live() {
            let _ = game.options_key(winit::keyboard::KeyCode::Escape, None);
            return;
        }
        if game.native_playing() && game.screen == Screen::Playing && !menu::is_open() {
            load(game);
            game.capture(false);
            game.open_options_at(true, Page::Credits);
            game.ui.options.in_world = true;
            menu::open_live();
        }
    }
    if !menu::is_live() {
        return;
    }
    if game.screen != Screen::Options || !menu::shows(&game.ui.options) {
        menu::closed();
        if game.screen == Screen::Playing {
            game.capture(true);
        }
        return;
    }
    if menu::take_done() {
        let _ = game.options_key(winit::keyboard::KeyCode::Escape, None);
        return;
    }
    for action in menu::take_actions() {
        match action {
            menu::Action::Live(i) if i < ROWS.len() => act(game, Act::Cycle(i)),
            menu::Action::Live(100) => {
                STATE.with(|cell| {
                    let mut s = cell.borrow_mut();
                    s.panel = true;
                    s.scroll = 0;
                });
                let _ = game.options_key(winit::keyboard::KeyCode::Escape, None);
                return;
            }
            menu::Action::LiveTest => act(game, Act::Test),
            _ => {}
        }
    }
    let settings = STATE.with(|cell| cell.borrow().settings);
    let mut rows = Vec::new();
    for (group, indexes) in MENU {
        for &index in indexes {
            rows.push(menu::LiveRow {
                index,
                label: ROWS[index].0.to_owned(),
                value: ROWS[index].1[usize::from(settings[index])].to_owned(),
                group: group.to_owned(),
            });
        }
    }
    menu::set_view(menu::View { state: "Live Board".into(), state_good: true, live: rows, ..Default::default() });
}

pub(super) fn commands(commands: &mut Vec<&'static str>) {
    commands.push("note");
    commands.push("tiktok");
    commands.push("live");
}

/// `/note text` shows it, `/note` lists the last ones, `/note #2` shows an old one again,
/// `/note off` hides it; `/tiktok` says whether the helper is reachable; `/live` opens the
/// settings, `/live block word`, `/live unblock word` and `/live blocks` keep a list of words
/// whose comments are hidden.
pub(super) fn command(game: &mut Game<'_>, command: &str, ran: &mut bool) {
    if *ran || !game.native_on(ID) {
        return;
    }
    let trimmed = command.trim();
    let (word, rest) = match trimmed.split_once(char::is_whitespace) {
        Some((w, r)) => (w, r.trim()),
        None => (trimmed, ""),
    };
    match word {
        "tiktok" => {
            *ran = true;
            let text = if LINKED.load(Ordering::Relaxed) {
                "[Live Board] TikTok helper: connected"
            } else {
                "[Live Board] TikTok helper: not found. Start it with tt in Termux."
            };
            game.native_chat(text);
        }
        "live" => {
            *ran = true;
            load(game);
            let (sub, arg) = match rest.split_once(char::is_whitespace) {
                Some((a, b)) => (a, b.trim().to_lowercase()),
                None => (rest, String::new()),
            };
            match sub {
                "block" if !arg.is_empty() => {
                    let list = STATE.with(|cell| {
                        let mut s = cell.borrow_mut();
                        if !s.blocked.contains(&arg) {
                            s.blocked.push(arg.clone());
                        }
                        s.blocked.clone()
                    });
                    write_file(data_file(game, "blocked.txt"), &list.join("\n"));
                    game.native_chat(&format!("[Live Board] Hiding comments with: {arg}"));
                }
                "unblock" if !arg.is_empty() => {
                    let list = STATE.with(|cell| {
                        let mut s = cell.borrow_mut();
                        s.blocked.retain(|w| *w != arg);
                        s.blocked.clone()
                    });
                    write_file(data_file(game, "blocked.txt"), &list.join("\n"));
                    game.native_chat(&format!("[Live Board] No longer hiding: {arg}"));
                }
                "blocks" => {
                    let list = STATE.with(|cell| cell.borrow().blocked.join(", "));
                    game.native_chat(&format!("[Live Board] Hidden words: {}", if list.is_empty() { "none" } else { &list }));
                }
                _ => MENU_KEY_HIT.store(true, Ordering::Relaxed),
            }
        }
        "note" => {
            *ran = true;
            load(game);
            note_command(game, rest);
        }
        _ => {}
    }
}

fn note_command(game: &mut Game<'_>, rest: &str) {
    if rest.is_empty() {
        let list: Vec<String> = STATE.with(|cell| cell.borrow().history.iter().take(5).cloned().collect());
        if list.is_empty() {
            game.native_chat("[Live Board] No notes yet. Press the note key and write one.");
        }
        for (n, line) in list.iter().enumerate() {
            game.native_chat(&format!("[Live Board] #{} {}", n + 1, line));
        }
        return;
    }
    if rest == "off" || rest == "clear" {
        STATE.with(|cell| cell.borrow_mut().note_at = None);
        return;
    }
    let text = match rest.strip_prefix('#').and_then(|n| n.trim().parse::<usize>().ok()) {
        Some(n) => match STATE.with(|cell| cell.borrow().history.get(n.wrapping_sub(1)).cloned()) {
            Some(old) => old,
            None => {
                game.native_chat("[Live Board] There is no note with that number.");
                return;
            }
        },
        None => rest.to_owned(),
    };
    let history = STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        s.note = text.clone();
        s.note_at = Some(Instant::now());
        s.history.retain(|old| *old != text);
        s.history.insert(0, text);
        s.history.truncate(HISTORY);
        s.history.clone()
    });
    write_file(data_file(game, "notes.txt"), &history.join("\n"));
}

/// The reader: once a second it asks the Termux helper for the comments after the last one seen.
fn ensure_reader() {
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    let _ = std::thread::Builder::new().name("liveboard-chat".into()).spawn(|| {
        let mut since: Option<u64> = None;
        loop {
            match poll(since) {
                Some((next, items)) => {
                    LINKED.store(true, Ordering::Relaxed);
                    since = Some(next);
                    if let Ok(mut inbox) = INBOX.lock() {
                        inbox.extend(items);
                        let extra = inbox.len().saturating_sub(PENDING_MAX);
                        inbox.drain(..extra);
                    }
                }
                None => LINKED.store(false, Ordering::Relaxed),
            }
            std::thread::sleep(Duration::from_millis(1000));
        }
    });
}

fn poll(since: Option<u64>) -> Option<(u64, Vec<(String, String)>)> {
    let addr: SocketAddr = ADDR.parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(300)).ok()?;
    stream.set_read_timeout(Some(Duration::from_millis(1500))).ok()?;
    stream.set_write_timeout(Some(Duration::from_millis(500))).ok()?;
    let ask = since.map_or("now".to_owned(), |n| n.to_string());
    stream.write_all(format!("GET /c?since={ask} HTTP/1.0\r\nHost: localhost\r\n\r\n").as_bytes()).ok()?;
    let mut body = Vec::new();
    stream.take(262144).read_to_end(&mut body).ok()?;
    let text = String::from_utf8_lossy(&body);
    let text = text.split_once("\r\n\r\n")?.1;
    let mut lines = text.lines();
    let next = lines.next()?.strip_prefix("next=")?.trim().parse::<u64>().ok()?;
    let items = lines
        .filter_map(|line| line.split_once('\t'))
        .map(|(name, said)| (name.to_owned(), said.to_owned()))
        .collect();
    Some((next, items))
}

/// Called from the FOV hook once a frame: where the world camera is, for the floating bubbles.
pub(super) fn camera(partial: f32, camera: [f64; 3], degrees: f32) {
    CAMERA.with(|c| c.set(Some((camera, degrees, partial))));
}

// ---------------------------------------------------------------------------------- drawing

fn pill(game: &Game<'_>, batch: &mut horizon_client::hud::HudBatch, rect: [f32; 4], color: u32) {
    let [x, y, w, h] = rect;
    game.native_fill(batch, [x + 3.0, y, w - 6.0, h], color);
    game.native_fill(batch, [x + 1.0, y + 1.0, w - 2.0, h - 2.0], color);
    game.native_fill(batch, [x, y + 3.0, w, h - 6.0], color);
}

fn soft(game: &Game<'_>, batch: &mut horizon_client::hud::HudBatch, rect: [f32; 4], color: u32) {
    let [x, y, w, h] = rect;
    game.native_fill(batch, [x + 1.0, y, w - 2.0, h], color);
    game.native_fill(batch, [x, y + 1.0, w, h - 2.0], color);
}

/// Every vertex drawn since `start` with its alpha multiplied by `k` (0..1).
fn fade(batch: &mut horizon_client::hud::HudBatch, start: usize, k: f32) {
    if k >= 0.999 {
        return;
    }
    for v in &mut batch.vertices[start..] {
        let a = ((v.color >> 24) as f32 * k.clamp(0.0, 1.0)) as u32;
        v.color = (v.color & 0x00FF_FFFF) | (a << 24);
    }
}

fn clip_w(game: &Game<'_>, text: &str, max: f32) -> String {
    if game.native_text_width(text) <= max {
        return text.to_owned();
    }
    let mut out = text.to_owned();
    while !out.is_empty() && game.native_text_width(&format!("{out}~")) > max {
        out.pop();
    }
    format!("{out}~")
}

/// Breaks a comment into lines that fit: the first line `first` wide, the rest `rest` wide, at
/// most `max_lines`; what does not fit ends the last line with `~`.
fn wrap(game: &Game<'_>, text: &str, first: f32, rest: f32, max_lines: usize) -> Vec<String> {
    let limit = |n: usize| if n == 0 { first } else { rest };
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let mut word = word.to_owned();
        loop {
            let lim = limit(lines.len());
            let trial = if cur.is_empty() { word.clone() } else { format!("{cur} {word}") };
            if game.native_text_width(&trial) <= lim {
                cur = trial;
                break;
            }
            if !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
                continue;
            }
            // One word wider than a line: cut it where it stops fitting.
            let mut cut = String::new();
            let mut used = 0;
            for c in word.chars() {
                let next = format!("{cut}{c}");
                if !cut.is_empty() && game.native_text_width(&next) > lim {
                    break;
                }
                cut = next;
                used += c.len_utf8();
            }
            lines.push(cut);
            word = word[used..].to_owned();
            if word.is_empty() {
                break;
            }
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        let last = lines.len() - 1;
        let tail = format!("{}~", lines[last]);
        lines[last] = clip_w(game, &tail, limit(last));
    }
    lines
}

fn name_color(name: &str) -> u32 {
    let hash = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    NAME_COLORS[(hash % NAME_COLORS.len() as u32) as usize]
}

/// Whether a comment is hidden: it starts with `!`, is a single character, or has a blocked word.
fn hidden(s: &State, name: &str, text: &str) -> bool {
    if s.settings[11] != 0 {
        return false;
    }
    let lower = text.to_lowercase();
    text.trim_start().starts_with('!') || text.trim().chars().count() < 2 || s.blocked.iter().any(|w| lower.contains(w.as_str()) || name.to_lowercase().contains(w.as_str()))
}

/// A world point on the screen, and how far in front of the camera it is; none behind the camera.
fn camera_pos(game: &Game<'_>) -> Option<(glam::DVec3, f32, f32, f64, f64)> {
    let p = game.native_player()?;
    let (cam, fov, partial) = match CAMERA.with(|c| c.get()) {
        Some((cam, fov, partial)) => (glam::DVec3::from_array(cam), fov, partial),
        None => (glam::DVec3::new(p.x, p.y + 1.62, p.z), 70.0, 1.0),
    };
    // A zoom narrows the view and would push a bubble off the screen: while one is on, the bubbles
    // keep the field of view the player had just before it, so they stay where they were.
    // A zoom mod is found by the field of view dropping far below the usual one, whatever the mod.
    let fov = FOV_BASE.with(|base| {
        let usual = base.get();
        if usual >= 1.0 && (game.native_zoom_now().is_some() || fov < usual * 0.75) {
            usual
        } else {
            base.set(fov);
            fov
        }
    });
    // This frame's own camera, set before the HUD is drawn (the FOV hook comes a frame later).
    Some(match game.mods_view {
        Some((c, yaw, pitch, partial)) => (glam::DVec3::from_array(c), fov, partial, f64::from(yaw), f64::from(pitch)),
        None => {
            let (mut yaw, mut pitch) = (f64::from(game.yaw), f64::from(game.pitch));
            if matches!(game.camera_type, crate::game::perspective::CameraType::ThirdPersonFront) {
                yaw += 180.0;
                pitch = -pitch;
            }
            (cam, fov, partial, yaw, pitch)
        }
    })
}

fn project(game: &Game<'_>, point: glam::DVec3, w: f32, h: f32) -> Option<([f32; 2], f32)> {
    let (cam, fov, partial, yaw, pitch) = camera_pos(game)?;
    let (yr, pr) = (yaw.to_radians(), pitch.to_radians());
    let f = glam::DVec3::new(-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos());
    let r = f.cross(glam::DVec3::Y).normalize_or_zero();
    let u = r.cross(f);
    let rel = point - cam;
    // The point in the camera's own space (x right, y up, the view down -z), then through the
    // game's view and hurt bobbing, so a panel in the world does not shake when the player walks.
    let view = glam::Vec3::new(rel.dot(r) as f32, rel.dot(u) as f32, -rel.dot(f) as f32);
    let view = game.bob_matrix(partial).transform_point3(view);
    let z = f64::from(-view.z);
    if z < 0.3 {
        return None;
    }
    let t = (f64::from(fov).to_radians() / 2.0).tan().max(0.05);
    let aspect = f64::from(w / h.max(1.0));
    let nx = f64::from(view.x) / (z * t * aspect);
    let ny = f64::from(view.y) / (z * t);
    Some(([(f64::from(w) * 0.5 * (1.0 + nx)) as f32, (f64::from(h) * 0.5 * (1.0 - ny)) as f32], z as f32))
}

/// A pseudo-random number in 0..1 from a bubble id and a salt (no random crate needed).
fn rnd(id: u64, salt: u64) -> f64 {
    let mut z = id.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(salt.wrapping_mul(0xBF58_476D_1CE4_E5B9)).wrapping_add(0x94D0_49BB_1331_11EB);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

/// The camera's right, up and forward vectors for a yaw and pitch in degrees.
fn view_basis(yaw: f64, pitch: f64) -> (glam::DVec3, glam::DVec3, glam::DVec3) {
    let (yr, pr) = (yaw.to_radians(), pitch.to_radians());
    let f = glam::DVec3::new(-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos());
    let r = f.cross(glam::DVec3::Y).normalize_or_zero();
    (r, r.cross(f), f)
}

/// Once a frame: the view the floating bubbles hang in turns after the camera with a delay, and a
/// bubble that follows the player stays put while they are near, glides along when they go further
/// and catches up once they have stood still for a moment.
fn update_follow(game: &Game<'_>, s: &mut State) {
    let Some((eye, _, _, yaw, pitch)) = camera_pos(game) else { return };
    let now = Instant::now();
    let dt = s.last_frame.map_or(0.0, |t| now.duration_since(t).as_secs_f64()).min(0.1);
    s.last_frame = Some(now);
    let tau = FOLLOW_TAU[usize::from(s.settings[17])];
    let k = 1.0 - (-dt / tau).exp();
    let (vy, vp) = s.view.unwrap_or((yaw, pitch));
    let mut dy = (yaw - vy) % 360.0;
    if dy > 180.0 {
        dy -= 360.0;
    } else if dy < -180.0 {
        dy += 360.0;
    }
    s.view = Some((vy + dy * k, vp + (pitch - vp) * k));
    if eye.distance(s.last_eye) > 0.02 {
        s.still_since = None;
    } else if s.still_since.is_none() {
        s.still_since = Some(now);
    }
    s.last_eye = eye;
    let settled = s.still_since.is_some_and(|t| now.duration_since(t).as_secs_f64() > 0.6);
    for b in &mut s.shown {
        let target = eye - b.anchor;
        let delta = target - b.off;
        let d = delta.length();
        if settled {
            b.off += delta * k;
        } else if d > LEASH {
            b.off += delta / d * (d - LEASH) * k;
        }
    }
}

/// The bubbles' centres and the way they face, for this frame.
fn spots_now(game: &Game<'_>, s: &mut State) -> Option<Vec<(glam::DVec3, glam::DVec3)>> {
    update_follow(game, s);
    let rise = RISE[usize::from(s.settings[13])];
    let mode = s.settings[16];
    let (cam, _, _, _, _) = camera_pos(game)?;
    Some(
        s.shown
            .iter()
            .filter_map(|b| {
                let (point, toward) = b.spot?;
                let t = f64::from(b.at.elapsed().as_secs_f32());
                let bob = glam::DVec3::Y * (rise * t + 0.05 * (t * 1.4 + (b.id % 13) as f64).sin());
                Some(match (mode, s.view) {
                    (0, Some((yaw, pitch))) => {
                        let (r, u, f) = view_basis(yaw, pitch);
                        let at = cam + r * b.local.x + u * b.local.y + f * b.local.z + bob;
                        let to = glam::DVec3::new(cam.x - at.x, 0.0, cam.z - at.z).normalize_or_zero();
                        (at, to)
                    }
                    (1, _) => (point + b.off + bob, toward),
                    _ => (point + bob, toward),
                })
            })
            .collect(),
    )
}

/// True while the game is asking for world drawing (the bubbles are then drawn there, so they
/// zoom and move like the world does; otherwise the screen draws them).
fn world_active() -> bool {
    WORLD_SEEN.with(|c| c.get()).is_some_and(|t| t.elapsed() < Duration::from_millis(500))
}

/// Called by the game once a frame while the world is drawn: the floating bubbles as camera-facing
/// name-tag text in world coordinates, one line of text each on its own background, and which one
/// the crosshair is on (the only way to break one).
pub(super) fn world(game: &Game<'_>, primitives: &mut horizon_client::world_primitives::WorldPrimitives) {
    WORLD_SEEN.with(|c| c.set(Some(Instant::now())));
    if !game.native_on(ID) || !game.native_playing() {
        return;
    }
    load(game);
    STATE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let s = &mut *guard;
        if s.settings[2] != 0 || s.settings[9] != 1 || s.shown.is_empty() || !matches!(game.screen, Screen::Playing | Screen::Chat) {
            s.aim = 0;
            return;
        }
        assign_spots(game, s);
        let Some(spots) = spots_now(game, s) else { return };
        let Some((cam, _, _, yaw, pitch)) = camera_pos(game) else { return };
        let (right, up, fwd) = view_basis(yaw, pitch);
        let (colors, scale, opacity) = (s.settings[10] == 0, SIZES[usize::from(s.settings[4])], OPACITY[usize::from(s.settings[5])]);
        let shown_for = SHOWN[usize::from(s.settings[7])];
        let life = if s.pending.is_empty() { shown_for } else { shown_for.min(4.0) };
        let mut aimed: Option<(f64, u64)> = None;
        for (b, (point, _)) in s.shown.iter().zip(&spots) {
            let age = b.at.elapsed().as_secs_f32();
            let pop = b.pop.map_or(0.0, |t| (t.elapsed().as_secs_f32() / 0.25).min(1.0));
            let k = (((life - age) / 1.5).min(1.0).min(age / 0.2 + 0.01) * opacity * (1.0 - pop)).clamp(0.0, 1.0);
            let alpha = ((k * 255.0) as u32) << 24;
            let grow = if s.aim == b.id { 1.12 } else { 1.0 };
            let ts = scale * grow * (1.0 - 0.5 * pop);
            let name = clip_w(game, &b.name, 90.0);
            let mut lines: Vec<(String, u32)> = vec![(name.clone(), if colors { name_color(&name) } else { 0x9CC8FF })];
            lines.extend(wrap(game, &b.text, 150.0, 150.0, 6).into_iter().map(|l| (l, 0xFFFFFF)));
            let lh = 0.27 * f64::from(ts);
            let n = lines.len();
            let widest = lines.iter().map(|(l, _)| game.native_text_width(l)).fold(0.0f32, f32::max);
            for (i, (text, rgb)) in lines.into_iter().enumerate() {
                let y = point.y + (n as f64 - 1.0) / 2.0 * lh - i as f64 * lh;
                primitives.text([point.x, y, point.z], text, alpha | rgb, ts).background();
            }
            if pop == 0.0 {
                let rel = *point - cam;
                let depth = rel.dot(fwd);
                let half_w = f64::from(widest) * 0.0125 * f64::from(ts) + 0.05;
                let half_h = n as f64 * lh / 2.0 + 0.05;
                if depth > 0.3 && rel.dot(right).abs() <= half_w && rel.dot(up).abs() <= half_h && aimed.is_none_or(|(d, _)| depth < d) {
                    aimed = Some((depth, b.id));
                }
            }
        }
        s.aim = aimed.map_or(0, |(_, id)| id);
    });
}

/// Gives each floating bubble that has none yet its own spot: on an arc around the player, to the
/// left or right of where they look (the middle is left clear), 2.4 to 5.6 blocks away, at its own
/// height, and not on top of another one. The panel faces the player as it was when it appeared.
fn assign_spots(game: &Game<'_>, s: &mut State) {
    let Some(p) = game.native_player() else { return };
    let eye = glam::DVec3::new(p.x, p.y + 1.62, p.z);
    let yr = f64::from(game.yaw).to_radians();
    let fwd = glam::DVec3::new(-yr.sin(), 0.0, yr.cos());
    let right = glam::DVec3::new(-yr.cos(), 0.0, -yr.sin());
    let distance = DISTANCE[usize::from(s.settings[12])];
    let anchor = camera_pos(game).map_or(eye, |c| c.0);
    let mut taken: Vec<glam::DVec3> = s.shown.iter().filter_map(|b| b.spot.map(|sp| sp.0 + (b.anchor - anchor) * -1.0)).collect();
    for b in &mut s.shown {
        if b.spot.is_some() {
            continue;
        }
        let mut best = eye + fwd * 3.0;
        for salt in 0..8u64 {
            let side = if rnd(b.id, salt * 4 + 3) < 0.5 { -1.0 } else { 1.0 };
            let a = side * (22.0 + rnd(b.id, salt * 4) * 55.0f64).to_radians();
            let r = (2.4 + rnd(b.id, salt * 4 + 1) * 3.2) * distance;
            let up = 0.2 + rnd(b.id, salt * 4 + 2) * 1.3;
            let point = eye + (fwd * a.cos() + right * a.sin()) * r + glam::DVec3::Y * up;
            best = point;
            b.local = glam::DVec3::new(a.sin() * r, up - 0.6, a.cos() * r);
            if taken.iter().all(|o| ((o.x - point.x).powi(2) + (o.z - point.z).powi(2)).sqrt() > 1.5 || (o.y - point.y).abs() > 0.75) {
                break;
            }
        }
        let toward = glam::DVec3::new(eye.x - best.x, 0.0, eye.z - best.z).normalize_or_zero();
        taken.push(best);
        b.spot = Some((best, toward));
        b.anchor = anchor;
    }
}

/// Moves the vertices drawn since `start` (a bubble drawn with its corner at the origin, `size`
/// wide and high) onto a quad on the screen, with the perspective of a flat panel: `corners` are
/// its top-left, top-right, bottom-left and bottom-right on the screen, `depth` how far each is.
fn warp(batch: &mut horizon_client::hud::HudBatch, start: usize, size: [f32; 2], corners: [[f32; 2]; 4], depth: [f32; 4]) {
    let inv = depth.map(|z| 1.0 / z.max(0.01));
    for v in &mut batch.vertices[start..] {
        let (u, t) = (v.pos[0] / size[0], v.pos[1] / size[1]);
        let b = [(1.0 - u) * (1.0 - t), u * (1.0 - t), (1.0 - u) * t, u * t];
        let denom: f32 = (0..4).map(|i| b[i] * inv[i]).sum();
        if denom.abs() < 1e-6 {
            continue;
        }
        for axis in 0..2 {
            v.pos[axis] = (0..4).map(|i| b[i] * inv[i] * corners[i][axis]).sum::<f32>() / denom;
        }
    }
}

/// The floating bubbles: flat panels hanging in the world, each at its own spot, fixed there (they
/// do not turn to the camera), seen with real perspective. `spots` is each bubble's centre and the
/// way it faces. Panels that reach behind the camera are left out. The one under the crosshair
/// gets an outline.
fn draw_floating(
    game: &Game<'_>,
    batch: &mut horizon_client::hud::HudBatch,
    s: &mut State,
    items: &[(f32, [f32; 2], String, String, u64, f32)],
    spots: &[(glam::DVec3, glam::DVec3)],
    look: (u8, bool, f32),
) {
    let (theme, colors, size_scale) = look;
    let (w, h) = (batch.width, batch.height);
    // One GUI pixel is this much of the world: a 150 px bubble is about two blocks wide.
    let k = 0.013 * f64::from(size_scale);
    let mut aimed = 0u64;
    for ((alpha, size, name, text, id, pop), (point, toward)) in items.iter().zip(spots) {
        let [bw, bh] = *size;
        let right = (-*toward).cross(glam::DVec3::Y).normalize_or_zero();
        let grow = if s.aim == *id { 1.12 } else { 1.0 };
        let shrink = (1.0 - 0.5 * *pop) * grow;
        let corner = |dx: f32, dy: f32| {
            let (x, y) = (f64::from(dx * shrink), f64::from(dy * shrink));
            *point + right * (x * k) - glam::DVec3::Y * (y * k)
        };
        let world = [corner(-bw / 2.0, -bh / 2.0), corner(bw / 2.0, -bh / 2.0), corner(-bw / 2.0, bh / 2.0), corner(bw / 2.0, bh / 2.0)];
        let mut screen = [[0.0f32; 2]; 4];
        let mut depth = [0.0f32; 4];
        let mut seen = true;
        for (i, c) in world.iter().enumerate() {
            match project(game, *c, w, h) {
                Some((pt, z)) => {
                    screen[i] = pt;
                    depth[i] = z;
                }
                None => seen = false,
            }
        }
        if !seen {
            continue;
        }
        let start = batch.vertices.len();
        bubble_draw(game, batch, theme, colors, [0.0, 0.0], [bw, bh], name, text);
        warp(batch, start, [bw, bh], screen, depth);
        fade(batch, start, *alpha);
        if *pop == 0.0 {
            let xs = screen.map(|p| p[0]);
            let ys = screen.map(|p| p[1]);
            let (x0, x1) = (xs.iter().copied().fold(f32::MAX, f32::min), xs.iter().copied().fold(f32::MIN, f32::max));
            let (y0, y1) = (ys.iter().copied().fold(f32::MAX, f32::min), ys.iter().copied().fold(f32::MIN, f32::max));
            let rect = [x0, y0, x1 - x0, y1 - y0];
            s.hits.push((*id, rect));
            if hit(rect, [w / 2.0, h / 2.0]) {
                aimed = *id;
                for edge in [[x0 - 2.0, y0 - 2.0, rect[2] + 4.0, 1.5], [x0 - 2.0, y1 + 0.5, rect[2] + 4.0, 1.5], [x0 - 2.0, y0 - 2.0, 1.5, rect[3] + 4.0], [x1 + 0.5, y0 - 2.0, 1.5, rect[3] + 4.0]] {
                    game.native_fill(batch, edge, 0xFFFFFFFF);
                }
            }
        }
    }
    s.aim = aimed;
}

/// A bubble's size in the theme (unscaled); the text may have several lines.
fn bubble_size(game: &Game<'_>, theme: u8, name: &str, text: &str) -> (f32, f32) {
    let lines: Vec<&str> = text.split('\n').collect();
    let extra = 9.0 * (lines.len() - 1) as f32;
    if THEMES[usize::from(theme)].single {
        let icon = if THEMES[usize::from(theme)].icon { 10.0 } else { 0.0 };
        let first = game.native_text_width(&format!("{name}: {}", lines[0]));
        let rest = lines[1..].iter().map(|l| game.native_text_width(l)).fold(0.0f32, f32::max);
        (first.max(rest) + 10.0 + icon, 13.0 + extra)
    } else {
        let widest = lines.iter().map(|l| game.native_text_width(l)).fold(game.native_text_width(name), f32::max);
        (widest + 10.0, 22.0 + extra)
    }
}

fn bubble_draw(game: &Game<'_>, batch: &mut horizon_client::hud::HudBatch, theme: u8, colors: bool, at: [f32; 2], size: [f32; 2], name: &str, text: &str) {
    let [x, y] = at;
    let [bw, bh] = size;
    let t = &THEMES[usize::from(theme)];
    let hue = if colors { name_color(name) } else if theme == 3 { 0xC8C8C8 } else { 0x9CC8FF };
    let name_color = if t.name != 0 { t.name } else { hue };
    let shape = |batch: &mut horizon_client::hud::HudBatch, rect: [f32; 4], color: u32| {
        if t.round {
            pill(game, batch, rect, color);
        } else {
            soft(game, batch, rect, color);
        }
    };
    if t.icon {
        shape(batch, [x - 3.0, y - 3.0, bw + 6.0, bh + 6.0], 0x402FE6D0);
    }
    if t.border != 0 {
        let color = if t.border == 1 { 0xFF00_0000 | hue } else { t.border };
        shape(batch, [x - 1.0, y - 1.0, bw + 2.0, bh + 2.0], color);
    }
    if t.fill != 0 {
        shape(batch, [x, y, bw, bh], t.fill);
    }
    if t.single {
        let label = format!("{name}: ");
        let lw = game.native_text_width(&label);
        let icon = if t.icon { 10.0 } else { 0.0 };
        if t.icon {
            // A small music note, drawn from rectangles (the font may not have one).
            game.native_fill(batch, [x + 5.0, y + 7.0, 4.0, 3.0], 0xFFFFFFFF);
            game.native_fill(batch, [x + 8.0, y + 2.0, 1.0, 6.0], 0xFFFFFFFF);
            game.native_fill(batch, [x + 9.0, y + 2.0, 2.0, 1.0], 0xFFFFFFFF);
            game.native_fill(batch, [x + 5.0, y + 7.0, 1.0, 3.0], 0xFF2FE6D0);
        }
        game.native_text(batch, &label, [x + 5.0 + icon, y + 2.5], name_color, true);
        for (n, line) in text.split('\n').enumerate() {
            let lx = if n == 0 { x + 5.0 + icon + lw } else { x + 5.0 + icon };
            game.native_text(batch, line, [lx, y + 2.5 + 9.0 * n as f32], t.text, true);
        }
    } else {
        game.native_text(batch, name, [x + 5.0, y + 3.0], name_color, true);
        for (n, line) in text.split('\n').enumerate() {
            game.native_text(batch, line, [x + 5.0, y + 12.0 + 9.0 * n as f32], t.text, true);
        }
    }
}

/// Drawn after the whole GUI: the note at the top, the comment bubbles, and the panel when open.
pub(super) fn draw(game: &Game<'_>, batch: &mut horizon_client::hud::HudBatch) {
    if !game.native_on(ID) || !game.native_window() || game.player.is_none() {
        return;
    }
    let (w, h) = (batch.width, batch.height);
    STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        let s = &mut *s;
        // The new comments go to the queue (those the filter hides are dropped).
        if let Ok(mut inbox) = INBOX.lock() {
            for (name, text) in inbox.drain(..) {
                if !hidden(s, &name, &text) {
                    s.log.push_front((name.clone(), text.clone()));
                    s.log.truncate(LOG_MAX);
                    s.pending.push_back(Bubble::new(name, text));
                }
            }
        }
        while s.pending.len() > PENDING_MAX {
            s.pending.pop_front();
        }
        // Time out the shown ones sooner while others wait; every one stays at least a moment.
        let shown_for = SHOWN[usize::from(s.settings[7])];
        let life = if s.pending.is_empty() { shown_for } else { shown_for.min(4.0) };
        s.shown.retain(|b| b.at.elapsed().as_secs_f32() < life && b.pop.is_none_or(|t| t.elapsed().as_secs_f32() < 0.25));
        s.hits.clear();
        let count = COUNTS[usize::from(s.settings[6])];
        if s.shown.len() >= count && !s.pending.is_empty() && s.shown.first().is_some_and(|b| b.at.elapsed().as_secs_f32() > MIN_SHOWN) {
            s.shown.remove(0);
        }
        while s.shown.len() < count {
            match s.pending.pop_front() {
                Some(mut b) => {
                    b.at = Instant::now();
                    s.shown.push(b);
                    if s.settings[14] != 4 {
                        SOUND.store(true, Ordering::Relaxed);
                    }
                }
                None => break,
            }
        }

        // The note: twice the size of normal text, in a soft glass pill at the top centre.
        if s.settings[0] == 0 {
            if let Some(at) = s.note_at {
                let note_secs = NOTE_SECS[usize::from(s.settings[1])];
                let age = at.elapsed().as_secs_f32();
                if age < note_secs {
                    let k = (note_secs - age).min(1.0).min(age / 0.25 + 0.01);
                    let text = clip_w(game, &s.note, (w - 60.0) / 2.0);
                    let tw = game.native_text_width(&text);
                    let (bw, bh) = (tw * 2.0 + 28.0, 28.0);
                    let (x, y) = ((w - bw) / 2.0, 8.0);
                    let start = batch.vertices.len();
                    pill(game, batch, [x - 1.0, y - 1.0, bw + 2.0, bh + 2.0], 0x50FFFFFF);
                    pill(game, batch, [x, y, bw, bh], 0xB0101820);
                    game.native_fill(batch, [x + 6.0, y + 1.0, bw - 12.0, 1.0], 0x30FFFFFF);
                    let text_start = batch.vertices.len();
                    game.native_text(batch, &text, [(w - tw) / 2.0, y + (bh - 8.0) / 2.0], 0xFFFFFF, true);
                    batch.scale_since(text_start, w / 2.0, y + bh / 2.0, 2.0, 2.0);
                    fade(batch, start, k);
                }
            }
        }

        // The comments.
        if s.settings[2] == 0 && !s.shown.is_empty() && matches!(game.screen, Screen::Playing | Screen::Chat) {
            let (theme, scale, opacity) = (s.settings[3], SIZES[usize::from(s.settings[4])], OPACITY[usize::from(s.settings[5])]);
            let (place, floating, colors) = (s.settings[8], s.settings[9] == 1, s.settings[10] == 0);
            let max = 190.0f32.min(w * 0.55 / scale);
            if floating && world_active() {
                return;
            }
            if floating {
                assign_spots(game, s);
            }
            // Sizes first.
            let items: Vec<(f32, [f32; 2], String, String, u64, f32)> = s
                .shown
                .iter()
                .map(|b| {
                    let name = clip_w(game, &b.name, max * 0.6);
                    let t = &THEMES[usize::from(theme)];
                    let icon = if t.icon { 10.0 } else { 0.0 };
                    let label = if t.single { game.native_text_width(&format!("{name}: ")) + icon } else { 0.0 };
                    let rest = if t.single { icon } else { 0.0 };
                    let text = wrap(game, &b.text, (max - 10.0 - label).max(30.0), (max - 10.0 - rest).max(30.0), 6).join("\n");
                    let size = bubble_size(game, theme, &name, &text);
                    let age = b.at.elapsed().as_secs_f32();
                    let life = if s.pending.is_empty() { shown_for } else { shown_for.min(4.0) };
                    let pop = b.pop.map_or(0.0, |t| (t.elapsed().as_secs_f32() / 0.25).min(1.0));
                    let k = ((life - age) / 1.5).min(1.0).min(age / 0.2 + 0.01) * opacity * (1.0 - pop);
                    (k, [size.0, size.1], name, text, b.id, pop)
                })
                .collect();
            if floating {
                let Some(spots) = spots_now(game, s) else { return };
                if spots.len() == items.len() {
                    // Bubbles in the world move with the camera: the HUD is built every frame while they show.
                    if !items.is_empty() {
                        crate::game::HUD_EVERY_FRAME.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    draw_floating(game, batch, s, &items, &spots, (theme, colors, scale));
                }
                return;
            }
            let (facing, cx, mut y, centered) = (1.0f32, w / 2.0, 44.0f32, place == 2);
            for (k, size, name, text, id, pop) in &items {
                let [bw, bh] = *size;
                let (x, anchor) = if centered {
                    (cx - bw / 2.0, cx)
                } else if place == 1 {
                    (6.0, 6.0)
                } else {
                    (w - 6.0 - bw, w - 6.0)
                };
                let (sx, sy) = (scale * facing * (1.0 - 0.5 * pop), scale * (1.0 - 0.5 * pop));
                let start = batch.vertices.len();
                bubble_draw(game, batch, theme, colors, [x, y], [bw, bh], name, text);
                batch.scale_since(start, anchor, y, sx, sy);
                fade(batch, start, *k);
                if *pop == 0.0 {
                    s.hits.push((*id, [anchor + (x - anchor) * sx, y, bw * sx, bh * sy]));
                }
                y += (bh + 3.0) * scale;
                if y > h - 40.0 {
                    break;
                }
            }
        }
    });
    if STATE.with(|cell| cell.borrow().panel) {
        draw_panel(game, batch);
    }
}

// ------------------------------------------------------------------------------------ panel

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Cycle(usize),
    Test,
    Close,
    Older,
    Newer,
}

struct Item {
    rect: [f32; 4],
    act: Act,
    label: String,
}

fn hit(rect: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= rect[0] && p[0] < rect[0] + rect[2] && p[1] >= rect[1] && p[1] < rect[1] + rect[3]
}

/// The history panel: a column on the left, as high as the screen allows.
fn panel_rect(w: f32, h: f32) -> [f32; 4] {
    [6.0, 18.0, (w - 12.0).min(280.0), (h - 36.0).max(120.0)]
}

fn items(panel: [f32; 4]) -> Vec<Item> {
    let [x, y, w, _] = panel;
    vec![
        Item { rect: [x + w - 48.0, y + 2.0, 44.0, 12.0], act: Act::Close, label: "Close".into() },
        Item { rect: [x + w - 96.0, y + 2.0, 44.0, 12.0], act: Act::Older, label: "Older".into() },
        Item { rect: [x + w - 144.0, y + 2.0, 44.0, 12.0], act: Act::Newer, label: "Newer".into() },
    ]
}

fn act(game: &Game<'_>, action: Act) {
    match action {
        Act::Cycle(i) => {
            let settings = STATE.with(|cell| {
                let mut s = cell.borrow_mut();
                s.settings[i] = (s.settings[i] + 1) % ROWS[i].1.len() as u8;
                s.settings
            });
            save_settings(game, &settings);
        }
        Act::Test => STATE.with(|cell| {
            let mut s = cell.borrow_mut();
            for (name, text) in [("Nyx", "Hello from the Live Board!"), ("Viewer42", "nice build 🔥"), ("Steve", "what server is this? I have been watching for a while and the builds look really good, how long did it take you?"), ("Alex", "first!")] {
                s.log.push_front((name.to_owned(), text.to_owned()));
                s.log.truncate(LOG_MAX);
                s.pending.push_back(Bubble::new(name.to_owned(), text.to_owned()));
            }
        }),
        Act::Close => STATE.with(|cell| cell.borrow_mut().panel = false),
        Act::Older => scroll_log(3, true),
        Act::Newer => scroll_log(3, false),
    }
}

/// Moves the history list `by` comments toward the older ones (or back toward the newest).
fn scroll_log(by: usize, older: bool) {
    STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        let last = s.log.len().saturating_sub(1);
        s.scroll = if older { (s.scroll + by).min(last) } else { s.scroll.saturating_sub(by) };
    });
}

/// The history panel: the last comments in full, newest first, each wrapped to the panel.
fn draw_panel(game: &Game<'_>, batch: &mut horizon_client::hud::HudBatch) {
    let panel = panel_rect(batch.width, batch.height);
    let [x, y, w, h] = panel;
    soft(game, batch, [x - 1.0, y - 1.0, w + 2.0, h + 2.0], 0xB05A90E0);
    soft(game, batch, panel, 0xE00E1218);
    game.native_fill(batch, [x + 1.0, y + 1.0, w - 2.0, 14.0], 0xE01C2838);
    game.native_text(batch, "Chat history", [x + 6.0, y + 4.0], 0x9CC8FF, true);
    for item in items(panel) {
        let [ix, iy, iw, ih] = item.rect;
        let main = item.act == Act::Close;
        soft(game, batch, [ix - 1.0, iy - 1.0, iw + 2.0, ih + 2.0], 0xC0000000);
        soft(game, batch, [ix, iy, iw, ih], if main { 0xE03A78E8 } else { 0xC0222830 });
        let tw = game.native_text_width(&item.label);
        game.native_text(batch, &item.label, [ix + (iw - tw) / 2.0, iy + (ih - 8.0) / 2.0], 0xFFFFFF, true);
    }
    let (scroll, log): (usize, Vec<(String, String)>) = STATE.with(|cell| {
        let s = cell.borrow();
        (s.scroll, s.log.iter().skip(s.scroll).take(30).cloned().collect())
    });
    if log.is_empty() {
        game.native_text(batch, "No comments yet.", [x + 6.0, y + 22.0], 0xB8C0CC, true);
        return;
    }
    let (mut ty, bottom) = (y + 20.0, y + h - 4.0);
    let width = w - 14.0;
    for (name, text) in &log {
        let label = format!("{name}: ");
        let lw = game.native_text_width(&label);
        let lines = wrap(game, text, width - lw, width - 6.0, 6);
        let block = lines.len() as f32 * 10.0 + 3.0;
        if ty + block > bottom {
            break;
        }
        game.native_text(batch, &label, [x + 6.0, ty], name_color(name), true);
        for (n, line) in lines.iter().enumerate() {
            let lx = if n == 0 { x + 6.0 + lw } else { x + 12.0 };
            game.native_text(batch, line, [lx, ty + 10.0 * n as f32], 0xFFFFFF, true);
        }
        ty += block;
    }
    let total = STATE.with(|cell| cell.borrow().log.len());
    let note = format!("{}/{}", scroll + 1, total);
    let nw = game.native_text_width(&note);
    game.native_text(batch, &note, [x + w - nw - 6.0, y + h - 11.0], 0x8090A0, true);
}

// ---------------------------------------------------------------------------- the pointer

pub(super) fn touch(game: &mut Game<'_>, t: &winit::event::Touch) -> u8 {
    touch_at(game, t.id, t.phase, [t.location.x, t.location.y])
}

/// The bubble under a point (GUI units), if any.
fn bubble_at(p: [f32; 2]) -> Option<u64> {
    STATE.with(|cell| cell.borrow().hits.iter().rev().find(|(_, rect)| hit(*rect, p)).map(|(id, _)| *id))
}

/// A tapped bubble pops: it shrinks and fades for a moment, then is gone.
fn pop(id: u64) {
    STATE.with(|cell| {
        if let Some(b) = cell.borrow_mut().shown.iter_mut().find(|b| b.id == id) {
            b.pop.get_or_insert_with(Instant::now);
        }
    });
}

/// A finger or the mouse (`loc` in physical pixels) at one point of the panel, or on a bubble.
fn touch_at(game: &mut Game<'_>, id: u64, phase: winit::event::TouchPhase, loc: [f64; 2]) -> u8 {
    use winit::event::TouchPhase;
    if !game.native_on(ID) || !game.native_window() {
        return 0;
    }
    let Some(b) = game.gui_scale() else { return 0 };
    let p = [loc[0] as f32 / b.scale, loc[1] as f32 / b.scale];
    if STATE.with(|cell| cell.borrow().panel) {
        let panel = panel_rect(b.width, b.height);
        if phase != TouchPhase::Started {
            // The rest of a press that began on the panel is the panel's too.
            return u8::from(hit(panel, p));
        }
        if !hit(panel, p) {
            return 0;
        }
        if let Some(item) = items(panel).iter().find(|item| hit(item.rect, p)) {
            act(game, item.act);
        }
        return 1;
    }
    // No panel: a tap on a bubble pops it; the rest of that touch is taken too.
    if phase != TouchPhase::Started {
        let ours = STATE.with(|cell| cell.borrow().owned.contains(&id));
        if ours && matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            STATE.with(|cell| cell.borrow_mut().owned.retain(|o| *o != id));
        }
        return u8::from(ours);
    }
    // Floating bubbles are not touched: only the crosshair breaks them.
    if STATE.with(|cell| {
        let s = cell.borrow();
        s.settings[9] == 1 && s.settings[2] == 0
    }) {
        return 0;
    }
    match bubble_at(p) {
        Some(bubble) => {
            pop(bubble);
            STATE.with(|cell| cell.borrow_mut().owned.push(id));
            1
        }
        None => 0,
    }
}

/// The physical mouse over the panel: where it is, whether the left button is down, and whether
/// the mouse is what the player is using (then the game lets go of the pointer while the panel is
/// open, so the cursor shows and the view stops turning).
#[derive(Clone, Copy, Default)]
struct Pointer {
    pos: [f64; 2],
    mode: bool,
    was_open: bool,
}

thread_local! {
    static POINTER: Cell<Pointer> = Cell::new(Pointer::default());
}

const MOUSE_ID: u64 = u64::MAX - 9;

pub(super) fn mouse(game: &mut Game<'_>, event: &winit::event::WindowEvent, real: bool) -> bool {
    use winit::event::{ElementState, MouseButton, TouchPhase, WindowEvent};
    if !game.native_on(ID) {
        return false;
    }
    let mut p = POINTER.with(|c| c.get());
    let panel = STATE.with(|cell| cell.borrow().panel);
    // A click that is not from a physical mouse (the on-screen Break button) counts only when the
    // pointer is caught: then the crosshair aims it.
    if !real && (panel || !game.captured || !matches!(event, WindowEvent::MouseInput { .. })) {
        return false;
    }
    if real {
        p.mode = true;
    }
    match event {
        WindowEvent::CursorMoved { position, .. } => {
            p.pos = [position.x, position.y];
            POINTER.with(|c| c.set(p));
            false
        }
        WindowEvent::MouseInput { state, button, .. } => {
            if real {
                POINTER.with(|c| c.set(p));
            }
            let left = *button == MouseButton::Left;
            let pressed = *state == ElementState::Pressed;
            if panel {
                if left && pressed {
                    touch_at(game, MOUSE_ID, TouchPhase::Started, p.pos);
                }
                return true;
            }
            // No panel: a click on a bubble pops it. With the mouse caught there is no cursor, so
            // the crosshair at the middle of the screen is the pointer.
            if left && !pressed {
                return STATE.with(|cell| std::mem::take(&mut cell.borrow_mut().swallow));
            }
            if !left || !pressed {
                return false;
            }
            let Some(b) = game.gui_scale() else { return false };
            let at = if game.captured { [b.width / 2.0, b.height / 2.0] } else { [p.pos[0] as f32 / b.scale, p.pos[1] as f32 / b.scale] };
            match bubble_at(at) {
                Some(bubble) => {
                    pop(bubble);
                    STATE.with(|cell| cell.borrow_mut().swallow = true);
                    true
                }
                None => false,
            }
        }
        WindowEvent::MouseWheel { delta, .. } if panel => {
            let dy = match delta {
                winit::event::MouseScrollDelta::LineDelta(_, y) => *y,
                winit::event::MouseScrollDelta::PixelDelta(p) => p.y as f32 / 30.0,
            };
            if dy != 0.0 {
                scroll_log(1, dy < 0.0);
            }
            true
        }
        _ => false,
    }
}

fn pointer_sync(game: &mut Game<'_>) {
    let open = STATE.with(|cell| cell.borrow().panel);
    let mut p = POINTER.with(|c| c.get());
    if open && p.mode && game.captured && game.screen == Screen::Playing {
        game.capture(false);
    }
    if !open && p.was_open {
        if p.mode && game.screen == Screen::Playing {
            game.capture(true);
        }
        p = Pointer::default();
    }
    p.was_open = open;
    POINTER.with(|c| c.set(p));
}
