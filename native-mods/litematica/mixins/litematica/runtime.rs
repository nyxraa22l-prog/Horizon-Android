// Litematica (core): load a `.litematic` from `config/litematica/` and see it as a ghost in the
// world while you build. The ghost is wire boxes, one colour per kind of block, drawn through the
// game's own debug lines (`native_frame_visuals`); a block that is already right in the world
// draws nothing, a wrong one is red. A panel of buttons moves, turns and hides it and shows the
// material list. The panel sits on the playing screen and is not a screen, so the game keeps
// running; touches outside it go to the game as usual. The file side is `litematica_schem`.
use super::litematica_schem as schem;
use super::*;
use std::{cell::RefCell, path::PathBuf, time::Instant};

pub(super) const ID: &str = "litematica";
pub(super) const DESCRIPTION: &str = "Load a .litematic from config/litematica and see it as a ghost in the world. A panel moves, turns and hides it and lists the materials.";
pub(super) const KEY: &str = "panel";
pub(super) const DEFAULT_KEY: &str = "key.keyboard.l";

/// Ghost boxes drawn at once, and how far from the camera (in blocks).
const MAX_BOXES: usize = 900;
const RADIUS: f64 = 40.0;

thread_local! { static STATE: RefCell<State> = RefCell::new(State::default()); }

#[derive(Default)]
struct State {
    files: Vec<String>,
    file: usize,
    schematic: Option<schem::Schematic>,
    materials: Vec<(String, u32)>,
    /// The world's block state each palette entry stands for (None: the game has no such block).
    expected: Vec<Option<horizon_world::registry::BlockStateId>>,
    /// Near the camera, as of the last frame: blocks still missing, and blocks that are wrong.
    missing: u32,
    wrong: u32,
    origin: [i32; 3],
    turns: u8,
    visible: bool,
    /// One level of the schematic (counted from its bottom) instead of all of it.
    layer: Option<i32>,
    panel: bool,
    show_materials: bool,
    status: String,
    hold: Option<Hold>,
    /// Fingers the panel took, so their moves and releases are the panel's too.
    owned: Vec<u64>,
}

#[derive(Clone, Copy)]
struct Hold {
    id: u64,
    act: Act,
    since: Instant,
    last: Instant,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    FilePrev,
    FileNext,
    Load,
    Toggle,
    Move(usize, i32),
    Rotate,
    Here,
    LayerDown,
    LayerUp,
    Materials,
    Close,
    Open,
}

struct Item {
    rect: [f32; 4],
    act: Act,
    label: String,
    on: bool,
}

fn hit(rect: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= rect[0] && p[0] <= rect[0] + rect[2] && p[1] >= rect[1] && p[1] <= rect[1] + rect[3]
}

fn dir() -> Option<PathBuf> {
    let dir = Game::native_config_dir().ok()?.join("litematica");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

fn refresh(state: &mut State) {
    let current = state.files.get(state.file).cloned();
    let mut files: Vec<String> = dir()
        .and_then(|dir| std::fs::read_dir(dir).ok())
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .filter(|entry| entry.path().extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("litematic")))
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    files.sort_by_key(|name| name.to_lowercase());
    state.file = current.and_then(|name| files.iter().position(|f| *f == name)).unwrap_or(0);
    state.files = files;
}

/// The block state of a palette entry (`minecraft:oak_stairs[facing=north]`) in this game.
fn expected_state(game: &Game<'_>, text: &str) -> Option<horizon_world::registry::BlockStateId> {
    let registry = &game.pack.assets.registry;
    let (base, properties) = match text.split_once('[') {
        Some((base, rest)) => (base, rest.trim_end_matches(']')),
        None => (text, ""),
    };
    let mut state = registry.default_state(base).and_then(|id| registry.state(id)).cloned()?;
    for pair in properties.split(',').filter(|pair| !pair.is_empty()) {
        if let Some((key, value)) = pair.split_once('=')
            && let Some(slot) = state.properties.get_mut(key)
        {
            *slot = value.to_owned();
        }
    }
    registry.id(&state)
}

fn read_file(path: &std::path::Path) -> std::result::Result<Vec<u8>, String> {
    use std::io::Read;
    let raw = std::fs::read(path).map_err(|error| error.to_string())?;
    if raw.len() > 96 << 20 {
        return Err("The file is bigger than 96 MB".into());
    }
    if !raw.starts_with(&[0x1f, 0x8b]) {
        return Ok(raw);
    }
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(&raw[..]).take(768 << 20).read_to_end(&mut out).map_err(|error| error.to_string())?;
    Ok(out)
}

fn feet(game: &Game<'_>) -> Option<[i32; 3]> {
    let eye = game.eye_position()?;
    Some([eye[0].floor() as i32, (eye[1] - 1.62).floor() as i32, eye[2].floor() as i32])
}

fn load(game: &Game<'_>, state: &mut State) {
    let Some(name) = state.files.get(state.file).cloned() else {
        state.status = "No file: put a .litematic in config/litematica".into();
        return;
    };
    let result = dir()
        .ok_or_else(|| "The folder could not be made".to_owned())
        .and_then(|dir| read_file(&dir.join(&name)))
        .and_then(|bytes| schem::decode(&bytes, &name));
    match result {
        Ok(loaded) => {
            state.status = format!("Loaded {}: {} blocks", name, loaded.blocks.len());
            state.materials = schem::materials(&loaded);
            state.expected = loaded.palette.iter().map(|name| expected_state(game, name)).collect();
            state.schematic = Some(loaded);
            state.turns = 0;
            state.layer = None;
            state.visible = true;
            if let Some(at) = feet(game) {
                state.origin = at;
            }
        }
        Err(error) => state.status = format!("Could not load {name}: {error}"),
    }
}

/// Where the ghost's lowest corner is now, and its size, after the turns.
fn placed(state: &State) -> Option<([i32; 3], [i32; 3])> {
    let schematic = state.schematic.as_ref()?;
    Some((state.origin, schem::turned_size(schematic.size, state.turns)))
}

fn act(game: &Game<'_>, action: Act) {
    STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        let state = &mut *state;
        match action {
            Act::FilePrev | Act::FileNext => {
                refresh(state);
                if !state.files.is_empty() {
                    let n = state.files.len();
                    state.file = if action == Act::FilePrev { (state.file + n - 1) % n } else { (state.file + 1) % n };
                }
            }
            Act::Load => {
                refresh(state);
                load(game, state);
            }
            Act::Toggle => state.visible = !state.visible,
            Act::Move(axis, step) => state.origin[axis] += step,
            Act::Rotate => state.turns = (state.turns + 1) % 4,
            Act::Here => {
                if let Some(at) = feet(game) {
                    state.origin = at;
                }
            }
            Act::LayerDown => {
                state.layer = match state.layer {
                    Some(0) | None => None,
                    Some(layer) => Some(layer - 1),
                }
            }
            Act::LayerUp => {
                let top = state.schematic.as_ref().map_or(0, |s| s.size[1] - 1).max(0);
                state.layer = Some(state.layer.map_or(0, |layer| (layer + 1).min(top)));
            }
            Act::Materials => state.show_materials = !state.show_materials,
            Act::Close => {
                state.panel = false;
                state.show_materials = false;
                state.hold = None;
                state.owned.clear();
            }
            Act::Open => {
                refresh(state);
                state.panel = true;
                if state.files.is_empty() {
                    state.status = "Put .litematic files in config/litematica".into();
                }
            }
        }
    });
}

pub(super) fn key(game: &Game<'_>, key: &str, pressed: bool) {
    if !pressed || !game.native_on(ID) || !game.native_window() || !game.native_playing() {
        return;
    }
    if key == game.native_mod_key(ID, KEY, DEFAULT_KEY) {
        let open = STATE.with(|cell| cell.borrow().panel);
        act(game, if open { Act::Close } else { Act::Open });
    }
}

/// The ghost, once a frame: wire boxes near the camera for the blocks still to place, and the
/// schematic's outline.
pub(super) fn frame(game: &Game<'_>, camera: [f64; 3], lines: &mut Vec<horizon_client::gizmos::Line>) {
    if !game.native_on(ID) || !game.native_window() {
        return;
    }
    STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        let state = &mut *state;
        if !state.visible {
            return;
        }
        let Some(schematic) = state.schematic.as_ref() else { return };
        let origin = state.origin;
        let size = schem::turned_size(schematic.size, state.turns);
        let mut gizmos = horizon_client::gizmos::Gizmos::default();
        let low = origin.map(f64::from);
        gizmos.cuboid(low, [0, 1, 2].map(|i| low[i] + f64::from(size[i])), 0xFF33DDFF, 2.0);
        let colors: Vec<u32> = schematic.palette.iter().map(|name| schem::ghost_color(name, 0xFF)).collect();
        let (mut missing, mut wrong, mut drawn) = (0u32, 0u32, 0usize);
        for block in &schematic.blocks {
            if state.layer.is_some_and(|layer| layer != block.pos[1]) {
                continue;
            }
            let local = schem::turn(block.pos, schematic.size, state.turns);
            let at = [0, 1, 2].map(|i| origin[i] + local[i]);
            let min = at.map(f64::from);
            let (dx, dy, dz) = (min[0] + 0.5 - camera[0], min[1] + 0.5 - camera[1], min[2] + 0.5 - camera[2]);
            if dx * dx + dy * dy + dz * dz > RADIUS * RADIUS {
                continue;
            }
            let in_world = game.world.block(at[0], at[1], at[2]);
            let wanted = state.expected.get(usize::from(block.id)).copied().flatten();
            let color = if wanted == Some(in_world) {
                continue;
            } else if in_world == game.world.air {
                missing += 1;
                colors.get(usize::from(block.id)).copied().unwrap_or(0xFFFFFFFF)
            } else {
                wrong += 1;
                0xFFFF3030
            };
            if drawn < MAX_BOXES {
                // A little smaller than the block, so it does not flicker against a real one.
                gizmos.cuboid([min[0] + 0.04, min[1] + 0.04, min[2] + 0.04], [min[0] + 0.96, min[1] + 0.96, min[2] + 0.96], color, 1.5);
                drawn += 1;
            }
        }
        state.missing = missing;
        state.wrong = wrong;
        lines.extend(gizmos.lines);
    });
}

// ---- the panel ----

fn entry_rect(w: f32, h: f32) -> [f32; 4] {
    [w - 48.0, (h * 0.42).max(40.0) + 22.0, 44.0, 18.0]
}

const PANEL: [f32; 4] = [4.0, 20.0, 206.0, 168.0];

fn materials_rect(w: f32) -> [f32; 4] {
    [(w - 156.0).max(0.0), 20.0, 152.0, 14.0 + MATERIAL_LINES as f32 * 10.0]
}

const MATERIAL_LINES: usize = 12;

fn items(state: &State) -> Vec<Item> {
    let mut items = Vec::new();
    let rows: [[(Act, String, bool); 3]; 5] = [
        [(Act::FilePrev, "< File".into(), false), (Act::FileNext, "File >".into(), false), (Act::Load, "Load".into(), false)],
        [(Act::Move(0, -1), "X -".into(), false), (Act::Move(0, 1), "X +".into(), false), (Act::Toggle, (if state.visible { "Hide" } else { "Show" }).into(), !state.visible)],
        [(Act::Move(1, -1), "Y -".into(), false), (Act::Move(1, 1), "Y +".into(), false), (Act::Rotate, "Rotate".into(), false)],
        [(Act::Move(2, -1), "Z -".into(), false), (Act::Move(2, 1), "Z +".into(), false), (Act::Here, "Here".into(), false)],
        [(Act::LayerDown, "Layer -".into(), false), (Act::LayerUp, "Layer +".into(), false), (Act::Materials, "Materials".into(), state.show_materials)],
    ];
    for (row, cells) in rows.into_iter().enumerate() {
        for (col, (action, label, on)) in cells.into_iter().enumerate() {
            items.push(Item { rect: [8.0 + col as f32 * 66.0, 66.0 + row as f32 * 20.0, 64.0, 18.0], act: action, label, on });
        }
    }
    items.push(Item { rect: [8.0, 166.0, 196.0, 18.0], act: Act::Close, label: "Close".into(), on: false });
    items
}

fn entry_visible(game: &Game<'_>) -> bool {
    game.native_on(ID) && game.native_window() && game.native_playing() && !game.ui.hide_gui && game.player.is_some()
}

/// One finger. 0: not ours. 1: taken.
pub(super) fn touch(game: &mut Game<'_>, t: &winit::event::Touch) -> u8 {
    use winit::event::TouchPhase;
    if !game.native_on(ID) || !game.native_window() {
        return 0;
    }
    let Some(b) = game.gui_scale() else { return 0 };
    let p = [t.location.x as f32 / b.scale, t.location.y as f32 / b.scale];
    let (open, owned, mats) = STATE.with(|cell| {
        let s = cell.borrow();
        (s.panel, s.owned.contains(&t.id), s.show_materials)
    });
    if owned {
        if matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            STATE.with(|cell| {
                let mut s = cell.borrow_mut();
                s.owned.retain(|id| *id != t.id);
                if s.hold.is_some_and(|hold| hold.id == t.id) {
                    s.hold = None;
                }
            });
        }
        return 1;
    }
    if t.phase != TouchPhase::Started {
        return 0;
    }
    if !open {
        if entry_visible(game) && hit(entry_rect(b.width, b.height), p) {
            act(game, Act::Open);
            STATE.with(|cell| cell.borrow_mut().owned.push(t.id));
            return 1;
        }
        return 0;
    }
    if !game.native_playing() {
        return 0;
    }
    let inside_panel = hit(PANEL, p) || (mats && hit(materials_rect(b.width), p));
    if !inside_panel {
        return 0;
    }
    STATE.with(|cell| cell.borrow_mut().owned.push(t.id));
    let items = STATE.with(|cell| items(&cell.borrow()));
    if let Some(item) = items.iter().find(|item| hit(item.rect, p)) {
        act(game, item.act);
        if matches!(item.act, Act::Move(..)) {
            let now = Instant::now();
            STATE.with(|cell| cell.borrow_mut().hold = Some(Hold { id: t.id, act: item.act, since: now, last: now }));
        }
    }
    1
}

/// A panel that is open while the player is no longer playing (a screen opened) is put away.
pub(super) fn guard(game: &Game<'_>) {
    let stale = STATE.with(|cell| cell.borrow().panel) && (!game.native_playing() || game.player.is_none());
    if stale {
        act(game, Act::Close);
    }
}

fn button(game: &Game<'_>, batch: &mut horizon_client::hud::HudBatch, item: &Item, pressed: bool) {
    let [x, y, w, h] = item.rect;
    let fill = if item.on {
        0xE02F6FDB
    } else if pressed {
        0xE0626872
    } else {
        0xC0262A30
    };
    game.native_fill(batch, [x - 1.0, y - 1.0, w + 2.0, h + 2.0], 0xC0000000);
    game.native_fill(batch, [x, y, w, h], fill);
    game.native_fill(batch, [x, y, w, 1.0], 0x40FFFFFF);
    game.native_fill(batch, [x, y + h - 1.0, w, 1.0], 0x50000000);
    let width = game.native_text_width(&item.label);
    game.native_text(batch, &item.label, [x + (w - width) / 2.0, y + (h - 8.0) / 2.0], 0xFFFFFF, true);
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        let head: String = text.chars().take(max.saturating_sub(1)).collect();
        format!("{head}~")
    }
}

/// Drawn after the whole GUI: the entry button while playing, the panel while it is open.
pub(super) fn draw(game: &Game<'_>, batch: &mut horizon_client::hud::HudBatch) {
    if !game.native_on(ID) || !game.native_window() || game.player.is_none() {
        return;
    }
    let (w, h) = (batch.width, batch.height);
    let open = STATE.with(|cell| cell.borrow().panel);
    if !open {
        if entry_visible(game) {
            let item = Item { rect: entry_rect(w, h), act: Act::Open, label: "Lit".into(), on: false };
            button(game, batch, &item, false);
        }
        return;
    }
    // Holding a move button repeats it after a short wait.
    let repeat = STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        let mut hold = s.hold?;
        let now = Instant::now();
        if now.duration_since(hold.since).as_millis() < 350 || now.duration_since(hold.last).as_millis() < 90 {
            return None;
        }
        hold.last = now;
        s.hold = Some(hold);
        Some(hold.act)
    });
    if let Some(action) = repeat {
        act(game, action);
    }
    let (items, held, lines, materials) = STATE.with(|cell| {
        let s = cell.borrow();
        let file = match s.files.get(s.file) {
            Some(name) => format!("{} ({}/{})", clip(name.trim_end_matches(".litematic"), 22), s.file + 1, s.files.len()),
            None => "No files".to_owned(),
        };
        let info = match (&s.schematic, placed(&s)) {
            (Some(schematic), Some((origin, _))) => format!(
                "{}x{}x{}  at {} {} {}  turn {}  layer {}",
                schematic.size[0],
                schematic.size[1],
                schematic.size[2],
                origin[0],
                origin[1],
                origin[2],
                u32::from(s.turns) * 90,
                s.layer.map_or("all".to_owned(), |l| (l + 1).to_string())
            ),
            _ => "Nothing loaded".to_owned(),
        };
        let mats: Vec<(String, u32)> = if s.show_materials { s.materials.iter().take(MATERIAL_LINES).cloned().collect() } else { Vec::new() };
        let near = if s.schematic.is_some() { format!("Near: {} missing, {} wrong", s.missing, s.wrong) } else { String::new() };
        (items(&s), s.hold.map(|hold| hold.act), [file, clip(&info, 40), near, clip(&s.status, 40)], mats)
    });
    game.native_fill(batch, [PANEL[0], PANEL[1], PANEL[2], PANEL[3] + 2.0], 0xA0000000);
    for (n, line) in lines.iter().enumerate() {
        game.native_text(batch, line, [8.0, 23.0 + n as f32 * 10.0], if n == 0 { 0xFFFFFF } else { 0xB8C0CC }, true);
    }
    for item in &items {
        button(game, batch, item, held == Some(item.act));
    }
    if !materials.is_empty() {
        let rect = materials_rect(w);
        game.native_fill(batch, rect, 0xA0000000);
        game.native_text(batch, "Materials", [rect[0] + 4.0, rect[1] + 3.0], 0xFFFFFF, true);
        for (n, (name, count)) in materials.iter().enumerate() {
            let line = format!("{count} {}", clip(name, 18));
            game.native_text(batch, &line, [rect[0] + 4.0, rect[1] + 14.0 + n as f32 * 10.0], 0xB8C0CC, true);
        }
    }
}
