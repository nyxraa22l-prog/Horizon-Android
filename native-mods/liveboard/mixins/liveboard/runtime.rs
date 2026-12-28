// Live Board: for streaming. A key opens the chat box for a note that shows large at the top of
// the screen for a few seconds; the live chat of TikTok shows as small bubbles at the side.
// The note goes through the game's own chat box as `/note text` and is caught before the server
// sees it. The comments come from a small helper that runs in Termux (tools/liveboard) and serves
// them on 127.0.0.1:8765; a thread here asks it once a second.
use super::*;
use std::{
    cell::RefCell,
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub(super) const ID: &str = "liveboard";
pub(super) const DESCRIPTION: &str = "For live streams: press the key to write a note that shows big at the top of the screen, and see the TikTok chat as bubbles at the side (needs the Termux helper).";
pub(super) const KEY: &str = "note";
pub(super) const DEFAULT_KEY: &str = "key.keyboard.n";

const ADDR: &str = "127.0.0.1:8765";
const NOTE_SECS: f32 = 9.0;
const BUBBLE_SECS: f32 = 14.0;
const BUBBLES: usize = 6;
const HISTORY: usize = 20;

/// Comments the reader thread has fetched and the screen has not taken yet.
static INBOX: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static STARTED: AtomicBool = AtomicBool::new(false);
static LINKED: AtomicBool = AtomicBool::new(false);
static WANT_CHAT: AtomicBool = AtomicBool::new(false);

struct Bubble {
    name: String,
    text: String,
    at: Instant,
}

#[derive(Default)]
struct State {
    note: String,
    note_at: Option<Instant>,
    history: Vec<String>,
    loaded: bool,
    bubbles: Vec<Bubble>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn notes_file(game: &Game<'_>) -> PathBuf {
    game.native_data_dir(ID).join("notes.txt")
}

fn load(game: &Game<'_>) {
    STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        if s.loaded {
            return;
        }
        s.loaded = true;
        if let Ok(text) = std::fs::read_to_string(notes_file(game)) {
            s.history = text.lines().filter(|l| !l.trim().is_empty()).take(HISTORY).map(str::to_owned).collect();
        }
    });
}

fn save(game: &Game<'_>, history: &[String]) {
    let path = notes_file(game);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, history.join("\n"));
}

pub(super) fn key(game: &Game<'_>, key: &str, pressed: bool) {
    if !pressed || !game.native_on(ID) || !game.native_window() || !game.native_playing() {
        return;
    }
    if key == game.native_mod_key(ID, KEY, DEFAULT_KEY) {
        WANT_CHAT.store(true, Ordering::Relaxed);
    }
}

/// Each tick: the chat box opens when the key asked for it, and the comment reader starts once.
pub(super) fn tick(game: &mut Game<'_>) {
    if !game.native_on(ID) {
        return;
    }
    ensure_reader();
    if WANT_CHAT.swap(false, Ordering::Relaxed) && game.native_playing() {
        load(game);
        game.open_chat("/note ");
    }
}

pub(super) fn commands(commands: &mut Vec<&'static str>) {
    commands.push("note");
    commands.push("tiktok");
}

/// `/note text` shows it, `/note` lists the last ones, `/note #2` shows an old one again,
/// `/note off` hides it; `/tiktok` says whether the helper is reachable.
pub(super) fn command(game: &mut Game<'_>, command: &str, ran: &mut bool) {
    if *ran || !game.native_on(ID) {
        return;
    }
    let trimmed = command.trim();
    let (word, rest) = match trimmed.split_once(char::is_whitespace) {
        Some((w, r)) => (w, r.trim()),
        None => (trimmed, ""),
    };
    if word == "tiktok" {
        *ran = true;
        let text = if LINKED.load(Ordering::Relaxed) {
            "[Live Board] TikTok helper: connected"
        } else {
            "[Live Board] TikTok helper: not found. Start tiktok-chat.js in Termux."
        };
        game.native_chat(text);
        return;
    }
    if word != "note" {
        return;
    }
    *ran = true;
    load(game);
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
    save(game, &history);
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
                        let extra = inbox.len().saturating_sub(40);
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
    stream.take(65536).read_to_end(&mut body).ok()?;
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

/// A filled rounded shape: three fills, the corners cut a little more than `soft`.
fn pill(game: &Game<'_>, batch: &mut horizon_client::hud::HudBatch, rect: [f32; 4], color: u32) {
    let [x, y, w, h] = rect;
    game.native_fill(batch, [x + 3.0, y, w - 6.0, h], color);
    game.native_fill(batch, [x + 1.0, y + 1.0, w - 2.0, h - 2.0], color);
    game.native_fill(batch, [x, y + 3.0, w, h - 6.0], color);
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

/// The text cut to fit `max` GUI pixels.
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

/// Drawn after the whole GUI: the note at the top, the comment bubbles at the right.
pub(super) fn draw(game: &Game<'_>, batch: &mut horizon_client::hud::HudBatch) {
    if !game.native_on(ID) || !game.native_window() || game.player.is_none() {
        return;
    }
    let (w, h) = (batch.width, batch.height);
    STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        if let Ok(mut inbox) = INBOX.lock() {
            for (name, text) in inbox.drain(..) {
                s.bubbles.push(Bubble { name, text, at: Instant::now() });
            }
        }
        s.bubbles.retain(|b| b.at.elapsed().as_secs_f32() < BUBBLE_SECS);
        let extra = s.bubbles.len().saturating_sub(BUBBLES);
        s.bubbles.drain(..extra);

        // The note: two times the size of normal text, in a soft glass pill at the top centre.
        if let Some(at) = s.note_at {
            let age = at.elapsed().as_secs_f32();
            if age < NOTE_SECS {
                let k = ((NOTE_SECS - age) / 1.0).min(1.0).min(age / 0.25 + 0.01);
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

        // The comments: name over text, newest at the bottom, fading out.
        let max = 150.0f32.min(w * 0.4);
        let mut y = 44.0;
        for b in &s.bubbles {
            let age = b.at.elapsed().as_secs_f32();
            let k = ((BUBBLE_SECS - age) / 1.5).min(1.0).min(age / 0.2 + 0.01);
            let name = clip_w(game, &b.name, max - 10.0);
            let text = clip_w(game, &b.text, max - 10.0);
            let bw = game.native_text_width(&name).max(game.native_text_width(&text)) + 10.0;
            let x = w - bw - 6.0;
            let start = batch.vertices.len();
            pill(game, batch, [x - 1.0, y - 1.0, bw + 2.0, 24.0], 0x38FFFFFF);
            pill(game, batch, [x, y, bw, 22.0], 0xA0101820);
            game.native_text(batch, &name, [x + 5.0, y + 3.0], 0x7CC4FF, true);
            game.native_text(batch, &text, [x + 5.0, y + 12.0], 0xFFFFFF, true);
            fade(batch, start, k);
            y += 27.0;
            if y > h - 60.0 {
                break;
            }
        }
    });
}
