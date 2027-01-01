// Litematica (core): load a `.litematic` from `config/litematica/` and see it as a ghost in the
// world while you build. The ghost is wire boxes, one colour per kind of block, drawn through the
// game's own debug lines (`native_frame_visuals`); a block that is already right in the world
// draws nothing, a wrong one is red. A panel of buttons moves, turns and hides it and shows the
// material list. The panel sits on the playing screen and is not a screen, so the game keeps
// running; touches outside it go to the game as usual. The file side is `litematica_schem`.
use super::litematica_schem as schem;
use super::*;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::Instant,
};

pub(super) const ID: &str = "litematica";
pub(super) const DESCRIPTION: &str = "Load a .litematic or .schem from config/litematica and see it as a ghost in the world. A panel moves, turns, mirrors and hides it and lists what is left to place.";
pub(super) const KEY: &str = "panel";
pub(super) const DEFAULT_KEY: &str = "key.keyboard.f10";

/// Ghost boxes drawn at once (after neighbours of one colour are merged), and how far from the
/// camera (in blocks).
const MAX_BOXES: usize = 1800;
const RADIUS: f64 = 64.0;
/// How far one press of a move button goes; the Step button cycles these.
const STEPS: [i32; 3] = [1, 5, 20];
const FILTERS: [&str; 3] = ["All", "Missing", "Wrong"];
const WRONG: u32 = 0xFFFF3030;
/// Missing blocks drawn with their own textures at once (the exposed ones, nearest first).
const GHOST_MAX: usize = 1500;
/// The hotbar slot Easy Place uses (the ninth).
const HAND: usize = 8;
const STYLES: [&str; 2] = ["Texture", "Lines"];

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
    /// The schematic flipped left to right (before it is turned).
    mirror: bool,
    /// Index into STEPS.
    step: usize,
    /// 0 all, 1 only what is missing, 2 only what is wrong.
    filter: u8,
    /// 0 the missing blocks with their own textures, 1 only wire boxes.
    style: u8,
    /// Easy Place: the held slot follows the ghost.
    easy: bool,
    /// The slot that was held before Easy Place selected the ninth, and ticks since the use ended.
    easy_prev: Option<usize>,
    /// The panel was open at the last tick (so a new opening shuts the hand editor).
    panel_seen: bool,
    easy_ticks: u8,
    /// The (turns, mirror) the `expected` states were made for.
    expected_key: (u8, bool),
    /// Lock: blocks that do not match the ghost cannot be placed inside it.
    lock: bool,
    /// Index of the schematic's blocks: x + z * width + y * width * length, u16::MAX for none.
    grid: Vec<u16>,
    /// A short message near the crosshair, and when it was set.
    note: String,
    note_at: Option<Instant>,
    cache: Cache,
    ghost: Ghost,
    /// Blocks still to place per kind, over the whole schematic (while the material list is open).
    remaining: HashMap<String, u32>,
    remaining_at: Option<Instant>,
    /// The selected layer: blocks right and blocks in all, counted every second or so.
    layer_done: u32,
    layer_total: u32,
    layer_at: Option<Instant>,
    /// Blocks still to place in the whole schematic, and blocks in all (counted every few seconds,
    /// and when the panel closes).
    left_total: u32,
    total_blocks: u32,
    /// When the panel last closed: its summary shows for a few seconds.
    toast_at: Option<Instant>,
    /// The ghost block the crosshair is on.
    aim: String,
    status: String,
    hold: Option<Hold>,
    /// Fingers the panel took, so their moves and releases are the panel's too.
    owned: Vec<u64>,
}

type CacheKey = ([i32; 3], u8, bool, Option<i32>, u8, u8, [i32; 3]);

/// The textured ghost: block models built relative to `base` (the camera at the last scan), moved
/// to the camera each frame.
#[derive(Default)]
struct Ghost {
    base: [f64; 3],
    verts: Vec<horizon_client::mesher::Vertex>,
}

/// What the ghost looked like at the last scan; the scan runs a few times a second, not every frame.
#[derive(Default)]
struct Cache {
    key: Option<CacheKey>,
    at: Option<Instant>,
    boxes: Vec<([i32; 3], [i32; 3], u32)>,
    /// World cell -> (colour, palette id), for the blocks that are drawn or hidden by the filter.
    cells: HashMap<[i32; 3], (u32, u16)>,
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
    Mirror,
    Step,
    Filter,
    Style,
    Easy,
    Lock,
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
                .filter(|entry| entry.path().extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("litematic") || e.eq_ignore_ascii_case("schem")))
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

fn flip_dir(dir: &str) -> &str {
    match dir {
        "east" => "west",
        "west" => "east",
        other => other,
    }
}

/// left <-> right in a value (`left`, `inner_right`, ...): what a mirror does to a stair's
/// shape, a door's hinge, a chest's half.
fn flip_side(value: &str) -> String {
    match value {
        "left" => "right".into(),
        "right" => "left".into(),
        _ => match (value.strip_suffix("_left"), value.strip_suffix("_right")) {
            (Some(base), _) => format!("{base}_right"),
            (_, Some(base)) => format!("{base}_left"),
            _ => value.to_owned(),
        },
    }
}

/// A block state as the schematic is turned (clockwise quarter turns) and mirrored (east and west
/// swapped, before the turn): which way it faces, a stair's shape, an axis, a sign's rotation,
/// the sides of a fence.
fn transform_state(text: &str, turns: u8, mirror: bool) -> String {
    let turns = turns % 4;
    if turns == 0 && !mirror {
        return text.to_owned();
    }
    let Some((base, rest)) = text.split_once('[') else { return text.to_owned() };
    let mut map: Vec<(String, String)> = rest.trim_end_matches(']').split(',').filter_map(|pair| pair.split_once('=')).map(|(k, v)| (k.to_owned(), v.to_owned())).collect();
    let sides = ["north", "east", "south", "west"];
    if mirror {
        let east = map.iter().position(|p| p.0 == "east");
        let west = map.iter().position(|p| p.0 == "west");
        if let (Some(e), Some(w)) = (east, west) {
            let value = map[e].1.clone();
            map[e].1 = map[w].1.clone();
            map[w].1 = value;
        }
        for (key, value) in &mut map {
            match key.as_str() {
                "facing" => *value = flip_dir(value).to_owned(),
                "shape" | "hinge" | "type" => *value = flip_side(value),
                "rotation" => {
                    if let Ok(r) = value.parse::<i32>() {
                        *value = ((16 - r) % 16).to_string();
                    }
                }
                _ => {}
            }
        }
    }
    if turns > 0 {
        let old = map.clone();
        for (key, value) in &mut map {
            match key.as_str() {
                "facing" => {
                    if let Some(i) = sides.iter().position(|s| s == value) {
                        *value = sides[(i + usize::from(turns)) % 4].to_owned();
                    }
                }
                "axis" => {
                    if turns % 2 == 1 {
                        match value.as_str() {
                            "x" => *value = "z".into(),
                            "z" => *value = "x".into(),
                            _ => {}
                        }
                    }
                }
                "rotation" => {
                    if let Ok(r) = value.parse::<i32>() {
                        *value = ((r + 4 * i32::from(turns)) % 16).to_string();
                    }
                }
                other => {
                    if let Some(i) = sides.iter().position(|s| *s == other) {
                        let from = sides[(i + 4 - usize::from(turns)) % 4];
                        if let Some(source) = old.iter().find(|p| p.0 == from) {
                            *value = source.1.clone();
                        }
                    }
                }
            }
        }
    }
    let list: Vec<String> = map.iter().map(|(k, v)| format!("{k}={v}")).collect();
    format!("{base}[{}]", list.join(","))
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

/// Where the schematic was last put, kept next to the file so the next visit starts there.
fn pos_path(name: &str) -> Option<PathBuf> {
    Some(dir()?.join(format!("{name}.pos")))
}

fn save_pos(state: &State) {
    let Some(name) = state.files.get(state.file) else { return };
    if state.schematic.is_none() {
        return;
    }
    if let Some(path) = pos_path(name) {
        let o = state.origin;
        let _ = std::fs::write(path, format!("{} {} {} {} {}", o[0], o[1], o[2], state.turns, u8::from(state.mirror)));
    }
}

fn load_pos(name: &str) -> Option<([i32; 3], u8, bool)> {
    let text = std::fs::read_to_string(pos_path(name)?).ok()?;
    let n: Vec<i32> = text.split_whitespace().filter_map(|part| part.parse().ok()).collect();
    if n.len() < 5 {
        return None;
    }
    Some(([n[0], n[1], n[2]], (n[3].rem_euclid(4)) as u8, n[4] != 0))
}

/// Where a block of the schematic (`pos`, from its lowest corner) stands in the world.
fn place(origin: [i32; 3], mirror: bool, turns: u8, size: [i32; 3], pos: [i32; 3]) -> [i32; 3] {
    let pos = if mirror { [size[0] - 1 - pos[0], pos[1], pos[2]] } else { pos };
    let local = schem::turn(pos, size, turns);
    [0, 1, 2].map(|i| origin[i] + local[i])
}

fn feet(game: &Game<'_>) -> Option<[i32; 3]> {
    let eye = game.eye_position()?;
    Some([eye[0].floor() as i32, (eye[1] - 1.62).floor() as i32, eye[2].floor() as i32])
}

fn load(game: &Game<'_>, state: &mut State) {
    let Some(name) = state.files.get(state.file).cloned() else {
        state.status = "No file: put a .litematic or .schem in config/litematica".into();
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
            let size = loaded.size;
            let volume = (size[0] as usize).saturating_mul(size[1] as usize).saturating_mul(size[2] as usize);
            state.grid = if volume > 0 && volume <= 80_000_000 {
                let mut grid = vec![u16::MAX; volume];
                for block in &loaded.blocks {
                    let at = block.pos[0] as usize + block.pos[2] as usize * size[0] as usize + block.pos[1] as usize * size[0] as usize * size[2] as usize;
                    if let Some(slot) = grid.get_mut(at) {
                        *slot = block.id;
                    }
                }
                grid
            } else {
                Vec::new()
            };
            state.schematic = Some(loaded);
            state.turns = 0;
            state.mirror = false;
            state.layer = None;
            state.visible = true;
            state.remaining.clear();
            state.remaining_at = None;
            state.cache.key = None;
            state.expected_key = (u8::MAX, false);
            if let Some((origin, turns, mirror)) = load_pos(&name) {
                state.origin = origin;
                state.turns = turns;
                state.mirror = mirror;
            } else if let Some(at) = feet(game) {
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

/// Counts what is still to place, now (when the panel closes, for its summary).
fn count_left(game: &Game<'_>, state: &mut State) {
    let Some(schematic) = state.schematic.as_ref() else { return };
    let (origin, mirror, turns) = (state.origin, state.mirror, state.turns);
    let mut left: HashMap<String, u32> = HashMap::new();
    let mut missing_total = 0u32;
    for block in &schematic.blocks {
        let at = place(origin, mirror, turns, schematic.size, block.pos);
        if state.expected.get(usize::from(block.id)).copied().flatten() == Some(game.world.block(at[0], at[1], at[2])) {
            continue;
        }
        missing_total += 1;
        if let Some(name) = schematic.palette.get(usize::from(block.id)) {
            *left.entry(schem::short_name(name).to_owned()).or_insert(0) += 1;
        }
    }
    let total = schematic.blocks.len() as u32;
    state.remaining = left;
    state.remaining_at = Some(Instant::now());
    state.left_total = missing_total;
    state.total_blocks = total;
}

/// Colour of a progress percentage: red far off, yellow halfway, green nearly done.
fn percent_color(percent: u32) -> u32 {
    if percent >= 80 {
        0x66DD66
    } else if percent >= 35 {
        0xFFD060
    } else {
        0xFF7070
    }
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
            Act::Move(axis, sign) => state.origin[axis] += sign * STEPS[state.step % STEPS.len()],
            Act::Mirror => state.mirror = !state.mirror,
            Act::Step => state.step = (state.step + 1) % STEPS.len(),
            Act::Filter => state.filter = (state.filter + 1) % FILTERS.len() as u8,
            Act::Style => state.style = (state.style + 1) % STYLES.len() as u8,
            Act::Easy => state.easy = !state.easy,
            Act::Lock => state.lock = !state.lock,
            Act::Rotate => state.turns = (state.turns + 1) % 4,
            Act::Here => {
                if let Some(at) = feet(game) {
                    state.origin = at;
                }
            }
            Act::LayerDown => {
                state.layer_at = None;
                state.layer = match state.layer {
                    Some(0) | None => None,
                    Some(layer) => Some(layer - 1),
                }
            }
            Act::LayerUp => {
                state.layer_at = None;
                let top = state.schematic.as_ref().map_or(0, |s| s.size[1] - 1).max(0);
                state.layer = Some(state.layer.map_or(0, |layer| (layer + 1).min(top)));
            }
            Act::Materials => state.show_materials = !state.show_materials,
            Act::Close => {
                count_left(game, state);
                state.toast_at = Some(Instant::now());
                state.panel = false;
                state.show_materials = false;
                state.hold = None;
                state.owned.clear();
            }
            Act::Open => {
                refresh(state);
                state.panel = true;
                if state.files.is_empty() {
                    state.status = "Put .litematic or .schem files in config/litematica".into();
                }
            }
        }
        if matches!(action, Act::Move(..) | Act::Rotate | Act::Mirror | Act::Here) {
            save_pos(state);
        }
    });
}

/// A short message near the crosshair for a few seconds.
fn say(text: &str) {
    STATE.with(|cell| {
        if let Ok(mut s) = cell.try_borrow_mut() {
            s.note = text.to_owned();
            s.note_at = Some(Instant::now());
        }
    });
}

/// Where a cell of the world sits in the schematic (counted from its lowest corner), or None
/// outside its box: the turn and the mirror undone.
fn unplace(origin: [i32; 3], mirror: bool, turns: u8, size: [i32; 3], cell: [i32; 3]) -> Option<[i32; 3]> {
    let out = [cell[0] - origin[0], cell[1] - origin[1], cell[2] - origin[2]];
    let [sx, _, sz] = size;
    let (mut x, y, z) = match turns % 4 {
        0 => (out[0], out[1], out[2]),
        1 => (out[2], out[1], sz - 1 - out[0]),
        2 => (sx - 1 - out[0], out[1], sz - 1 - out[2]),
        _ => (sx - 1 - out[2], out[1], out[0]),
    };
    if mirror {
        x = sx - 1 - x;
    }
    (x >= 0 && x < size[0] && y >= 0 && y < size[1] && z >= 0 && z < size[2]).then_some([x, y, z])
}

/// Lock: true when the click would put a block where the ghost does not want that block. Outside
/// the schematic's box nothing is placed either.
pub(super) fn deny_place(game: &mut Game<'_>) -> bool {
    if !game.native_on(ID) || !game.native_window() {
        return false;
    }
    let Some(hit) = game.pick() else { return false };
    let Some(held) = game.held().cloned() else { return false };
    if !game.items().get(&held.item).is_some_and(|item| item.block.is_some()) {
        return false;
    }
    let target = [0, 1, 2].map(|i| hit.pos[i] + hit.face[i]);
    STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        let s = &mut *s;
        if (!s.lock && s.layer.is_none()) || !s.visible || s.grid.is_empty() {
            return false;
        }
        let Some(schematic) = s.schematic.as_ref() else { return false };
        let size = schematic.size;
        let Some(local) = unplace(s.origin, s.mirror, s.turns, size, target) else {
            if !s.lock {
                return false;
            }
            s.note = "Lock: outside the schematic".to_owned();
            s.note_at = Some(Instant::now());
            return true;
        };
        // One layer selected: nothing goes anywhere else in the schematic.
        if let Some(layer) = s.layer {
            if local[1] != layer {
                s.note = format!("Layer {}: place blocks only here", layer + 1);
                s.note_at = Some(Instant::now());
                return true;
            }
        }
        if !s.lock {
            return false;
        }
        let index = local[0] as usize + local[2] as usize * size[0] as usize + local[1] as usize * size[0] as usize * size[2] as usize;
        let id = s.grid.get(index).copied().unwrap_or(u16::MAX);
        let wanted = schematic.palette.get(usize::from(id)).map(|name| item_for(schem::short_name(name)));
        let ok = wanted.as_deref().is_some_and(|item| &*held.item == item);
        if !ok {
            s.note = match wanted {
                Some(item) => format!("Lock: this spot wants {}", item.trim_start_matches("minecraft:").replace('_', " ")),
                None => "Lock: nothing goes here".to_owned(),
            };
            s.note_at = Some(Instant::now());
        }
        !ok
    })
}

/// The item a block is placed from (a wall torch is a torch, a wall sign a sign).
fn item_for(block: &str) -> String {
    let name = match block {
        "wall_torch" => "torch".to_owned(),
        "soul_wall_torch" => "soul_torch".to_owned(),
        "redstone_wall_torch" => "redstone_torch".to_owned(),
        other => other.replace("_wall_sign", "_sign").replace("_wall_hanging_sign", "_hanging_sign"),
    };
    format!("minecraft:{name}")
}

/// Easy Place, when the use button goes down: where the crosshair would put a block and the ghost
/// wants one, the needed block is brought to the ninth hotbar slot (a swap click with the
/// inventory, as the game does it) and that slot is selected, so the block goes from there. The
/// slot held before is remembered and comes back a moment later (`tick_mut`). Everything else
/// can be held freely: nothing changes until a block is about to be placed.
pub(super) fn before_use(game: &mut Game<'_>) {
    if !game.native_on(ID) || !game.native_window() || !game.native_playing() || game.player.is_none() {
        return;
    }
    if !STATE.with(|cell| {
        let s = cell.borrow();
        s.easy && s.visible && s.schematic.is_some()
    }) {
        return;
    }
    let Some(hit) = game.pick() else { return };
    let target = [0, 1, 2].map(|i| hit.pos[i] + hit.face[i]);
    let wanted = STATE.with(|cell| {
        let s = cell.borrow();
        let (color, id) = *s.cache.cells.get(&target)?;
        if color == WRONG {
            return None;
        }
        let palette = &s.schematic.as_ref()?.palette;
        Some(item_for(schem::short_name(palette.get(usize::from(id))?)))
    });
    let Some(item) = wanted else { return };
    let has = |stack: &Option<_>| -> bool { stack.as_ref().is_some_and(|stack: &horizon_client::items::ItemStack| &*stack.item == item.as_str()) };
    if !has(&game.inventory[HAND]) {
        let Some(from) = (0..36).find(|&i| i != HAND && has(&game.inventory[i])) else {
            say(&format!("Easy: no {} in your inventory", item.trim_start_matches("minecraft:").replace('_', " ")));
            return;
        };
        // The game's own slot numbers of the inventory menu: 0..8 the hotbar, 9..35 the main part.
        let screen = std::mem::replace(&mut game.screen, Screen::Inventory);
        let done = game.menu_ops(&[(Some(from), HAND as i32, horizon_client::menu::Input::Swap)]);
        game.screen = screen;
        if !done {
            say("Easy: the swap failed");
            return;
        }
    }
    if game.selected != HAND {
        STATE.with(|cell| {
            let mut s = cell.borrow_mut();
            s.easy_prev.get_or_insert(game.selected);
            s.easy_ticks = 0;
        });
        game.selected = HAND;
    }
}

/// Each tick: the slot held before Easy Place took the ninth comes back once the use button is up
/// and a couple of ticks have passed (so the placing went out from the ninth first).
/// Closes the panel when it is open (another mod's panel took the screen).
pub(super) fn close_panel(game: &Game<'_>) {
    if STATE.with(|cell| cell.borrow().panel) {
        act(game, Act::Close);
    }
}

pub(super) fn tick_mut(game: &mut Game<'_>) {
    if !game.native_on(ID) || !game.native_window() || !game.native_playing() || game.player.is_none() {
        return;
    }
    // The schematics folder is there from the first frame, so files can be put in it before the panel is opened.
    static FOLDER: std::sync::Once = std::sync::Once::new();
    FOLDER.call_once(|| {
        let _ = dir();
    });
    // One panel at a time: this panel opening closes the hand editor.
    let opened = STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        let opened = s.panel && !s.panel_seen;
        s.panel_seen = s.panel;
        opened
    });
    if opened {
        crate::game::punchy::close_edit(game);
    }
    let back = STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        let prev = s.easy_prev?;
        if game.selected != HAND {
            // The player chose another slot themselves: nothing is put back over their choice.
            s.easy_prev = None;
            return None;
        }
        if game.right {
            s.easy_ticks = 0;
            return None;
        }
        s.easy_ticks = s.easy_ticks.saturating_add(1);
        if s.easy_ticks < 3 {
            return None;
        }
        s.easy_prev = None;
        Some(prev)
    });
    if let Some(prev) = back {
        game.selected = prev;
    }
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

/// Neighbouring cells of one colour become one box: a wall is a few boxes, not hundreds.
fn merge(cells: &HashMap<[i32; 3], (u32, u16)>, only_wrong: bool) -> Vec<([i32; 3], [i32; 3], u32)> {
    let mut keys: Vec<[i32; 3]> = cells.iter().filter(|(_, c)| !only_wrong || c.0 == WRONG).map(|(p, _)| *p).collect();
    keys.sort_by_key(|p| (p[1], p[2], p[0]));
    let mut used: HashSet<[i32; 3]> = HashSet::new();
    let mut out = Vec::new();
    for p in keys {
        if used.contains(&p) {
            continue;
        }
        let color = cells[&p].0;
        let same = |q: [i32; 3], used: &HashSet<[i32; 3]>| !used.contains(&q) && cells.get(&q).is_some_and(|c| c.0 == color);
        let mut dx = 1;
        while dx < 32 && same([p[0] + dx, p[1], p[2]], &used) {
            dx += 1;
        }
        let mut dz = 1;
        while dz < 32 && (0..dx).all(|i| same([p[0] + i, p[1], p[2] + dz], &used)) {
            dz += 1;
        }
        let mut dy = 1;
        while dy < 32 && (0..dx).all(|i| (0..dz).all(|k| same([p[0] + i, p[1] + dy, p[2] + k], &used))) {
            dy += 1;
        }
        for i in 0..dx {
            for j in 0..dy {
                for k in 0..dz {
                    used.insert([p[0] + i, p[1] + j, p[2] + k]);
                }
            }
        }
        out.push((p, [dx, dy, dz], color));
    }
    out
}

/// The textured ghost, once a frame: the missing blocks' own models, moved to the camera.
pub(super) fn ghost_geometry(game: &Game<'_>, camera: [f64; 3], out: &mut Vec<horizon_client::mesher::Vertex>) {
    if !game.native_on(ID) || !game.native_window() {
        return;
    }
    STATE.with(|cell| {
        let Ok(state) = cell.try_borrow() else { return };
        if !state.visible || state.style != 0 || state.ghost.verts.is_empty() {
            return;
        }
        let by = [0, 1, 2].map(|i| (state.ghost.base[i] - camera[i]) as f32);
        game.mark_translucent_entity(out.len(), "");
        out.extend(state.ghost.verts.iter().map(|v| horizon_client::mesher::Vertex { pos: [v.pos[0] + by[0], v.pos[1] + by[1], v.pos[2] + by[2]], ..*v }));
    });
}

/// The ghost, once a frame: wire boxes near the camera for the blocks still to place, and the
/// schematic's outline. The scan of the schematic runs a few times a second and is kept.
pub(super) fn frame(game: &Game<'_>, camera: [f64; 3], lines: &mut Vec<horizon_client::gizmos::Line>) {
    if !game.native_on(ID) || !game.native_window() {
        return;
    }
    STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        let state = &mut *state;
        state.aim.clear();
        if !state.visible {
            return;
        }
        if state.expected_key != (state.turns % 4, state.mirror) {
            if let Some(schematic) = state.schematic.as_ref() {
                state.expected = schematic.palette.iter().map(|name| expected_state(game, &transform_state(name, state.turns, state.mirror))).collect();
                state.expected_key = (state.turns % 4, state.mirror);
                state.cache.key = None;
                state.remaining_at = None;
            }
        }
        let Some(schematic) = state.schematic.as_ref() else { return };
        let (origin, turns, mirror, layer, filter, style) = (state.origin, state.turns, state.mirror, state.layer, state.filter, state.style);
        let size = schem::turned_size(schematic.size, turns);
        let key: CacheKey = (origin, turns, mirror, layer, filter, style, [0, 1, 2].map(|i| (camera[i] / 6.0).floor() as i32));
        let stale = state.cache.key != Some(key) || state.cache.at.is_none_or(|at| at.elapsed().as_millis() >= 400);
        if stale {
            let colors: Vec<u32> = schematic.palette.iter().map(|name| schem::ghost_color(name, 0xFF)).collect();
            let mut cells: HashMap<[i32; 3], (u32, u16)> = HashMap::new();
            let (mut missing, mut wrong) = (0u32, 0u32);
            let mut missing_cells: Vec<([i32; 3], u16)> = Vec::new();
            for block in &schematic.blocks {
                if layer.is_some_and(|layer| layer != block.pos[1]) {
                    continue;
                }
                let at = place(origin, mirror, turns, schematic.size, block.pos);
                let (dx, dy, dz) = (f64::from(at[0]) + 0.5 - camera[0], f64::from(at[1]) + 0.5 - camera[1], f64::from(at[2]) + 0.5 - camera[2]);
                if dx * dx + dy * dy + dz * dz > RADIUS * RADIUS {
                    continue;
                }
                let in_world = game.world.block(at[0], at[1], at[2]);
                if state.expected.get(usize::from(block.id)).copied().flatten() == Some(in_world) {
                    continue;
                }
                let is_missing = in_world == game.world.air;
                if is_missing {
                    missing += 1;
                } else {
                    wrong += 1;
                }
                if (filter == 1 && !is_missing) || (filter == 2 && is_missing) {
                    continue;
                }
                let color = if is_missing { colors.get(usize::from(block.id)).copied().unwrap_or(0xFFFFFFFF) } else { WRONG };
                cells.insert(at, (color, block.id));
                if is_missing && style == 0 && state.expected.get(usize::from(block.id)).copied().flatten().is_some() {
                    missing_cells.push((at, block.id));
                }
            }
            let mut boxes = merge(&cells, style == 0);
            let distance = |b: &([i32; 3], [i32; 3], u32)| {
                let c = [0, 1, 2].map(|i| f64::from(b.0[i]) + f64::from(b.1[i]) / 2.0 - camera[i]);
                c[0] * c[0] + c[1] * c[1] + c[2] * c[2]
            };
            boxes.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
            boxes.truncate(MAX_BOXES);
            state.missing = missing;
            state.wrong = wrong;
            // The textured ghost: only the missing blocks with a side open to the air.
            let solid: HashSet<[i32; 3]> = missing_cells.iter().map(|c| c.0).collect();
            let mut shown: Vec<([i32; 3], u16)> = missing_cells
                .iter()
                .copied()
                .filter(|(p, _)| [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]].iter().any(|d| !solid.contains(&[p[0] + d[0], p[1] + d[1], p[2] + d[2]])))
                .collect();
            let near = |p: &[i32; 3]| {
                let d = [0, 1, 2].map(|i| f64::from(p[i]) + 0.5 - camera[i]);
                d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
            };
            shown.sort_by(|a, b| near(&a.0).total_cmp(&near(&b.0)));
            shown.truncate(GHOST_MAX);
            let mut verts: Vec<horizon_client::mesher::Vertex> = Vec::new();
            for (at, id) in &shown {
                let Some(Some(block_state)) = state.expected.get(usize::from(*id)).copied() else { continue };
                let by = glam::Vec3::new((f64::from(at[0]) - camera[0]) as f32, (f64::from(at[1]) - camera[1]) as f32, (f64::from(at[2]) - camera[2]) as f32);
                let light = horizon_client::block_entity_render::vertex_light(game.world.light(at[0], at[1], at[2]));
                game.block_model_vertices(block_state, 42, glam::Mat4::from_translation(by), light, true, &mut verts);
            }
            // See-through: about two thirds opaque.
            for v in &mut verts {
                v.color = (v.color & 0x00FF_FFFF) | 0xAA00_0000;
            }
            state.ghost = Ghost { base: camera, verts };
            state.cache = Cache { key: Some(key), at: Some(Instant::now()), boxes, cells };
        }
        // What is left: per kind (the material list) and in all (the progress), every few seconds.
        if state.remaining_at.is_none_or(|at| at.elapsed().as_millis() >= if state.show_materials { 2000 } else { 3000 }) {
            let mut left: HashMap<String, u32> = HashMap::new();
            let mut missing_total = 0u32;
            for block in &schematic.blocks {
                let at = place(origin, mirror, turns, schematic.size, block.pos);
                if state.expected.get(usize::from(block.id)).copied().flatten() == Some(game.world.block(at[0], at[1], at[2])) {
                    continue;
                }
                missing_total += 1;
                if let Some(name) = schematic.palette.get(usize::from(block.id)) {
                    *left.entry(schem::short_name(name).to_owned()).or_insert(0) += 1;
                }
            }
            state.remaining = left;
            state.remaining_at = Some(Instant::now());
            state.left_total = missing_total;
            state.total_blocks = schematic.blocks.len() as u32;
        }
        // How much of the selected layer is already right.
        if let Some(layer) = state.layer {
            if state.layer_at.is_none_or(|at| at.elapsed().as_millis() >= 1000) {
                let (mut total, mut done) = (0u32, 0u32);
                for block in &schematic.blocks {
                    if block.pos[1] != layer {
                        continue;
                    }
                    total += 1;
                    let at = place(origin, mirror, turns, schematic.size, block.pos);
                    if state.expected.get(usize::from(block.id)).copied().flatten() == Some(game.world.block(at[0], at[1], at[2])) {
                        done += 1;
                    }
                }
                state.layer_total = total;
                state.layer_done = done;
                state.layer_at = Some(Instant::now());
            }
        }
        // The ghost block under the crosshair.
        let forward = game.forward();
        let mut t = 0.5;
        while t <= 24.0 {
            let cell = [0, 1, 2].map(|i| (camera[i] + forward[i] * t).floor() as i32);
            if let Some((color, id)) = state.cache.cells.get(&cell) {
                let name = schematic.palette.get(usize::from(*id)).map_or("?", |state| schem::short_name(state));
                state.aim = format!("{} ({})", name.replace('_', " "), if *color == WRONG { "wrong block here" } else { "missing" });
                break;
            }
            t += 0.25;
        }
        let mut gizmos = horizon_client::gizmos::Gizmos::default();
        let low = origin.map(f64::from);
        gizmos.cuboid(low, [0, 1, 2].map(|i| low[i] + f64::from(size[i])), 0xFF33DDFF, 2.0);
        for (min, extent, color) in &state.cache.boxes {
            let lo = min.map(f64::from);
            // A little smaller than the blocks, so it does not flicker against a real one.
            gizmos.cuboid([lo[0] + 0.04, lo[1] + 0.04, lo[2] + 0.04], [0, 1, 2].map(|i| lo[i] + f64::from(extent[i]) - 0.04), *color, 1.5);
        }
        lines.extend(gizmos.lines);
    });
}

// ---- the panel ----

const PANEL: [f32; 4] = [4.0, 20.0, 206.0, 228.0];

fn materials_rect(w: f32) -> [f32; 4] {
    [(w - 156.0).max(0.0), 20.0, 152.0, 14.0 + MATERIAL_LINES as f32 * 10.0]
}

const MATERIAL_LINES: usize = 12;
const ROWS_Y: f32 = 86.0;

fn items(state: &State) -> Vec<Item> {
    let mut items = Vec::new();
    let rows: [[(Act, String, bool); 3]; 7] = [
        [(Act::FilePrev, "< File".into(), false), (Act::FileNext, "File >".into(), false), (Act::Load, "Load".into(), false)],
        [(Act::Move(0, -1), "X -".into(), false), (Act::Move(0, 1), "X +".into(), false), (Act::Toggle, (if state.visible { "Hide" } else { "Show" }).into(), !state.visible)],
        [(Act::Move(1, -1), "Y -".into(), false), (Act::Move(1, 1), "Y +".into(), false), (Act::Rotate, "Rotate".into(), false)],
        [(Act::Move(2, -1), "Z -".into(), false), (Act::Move(2, 1), "Z +".into(), false), (Act::Here, "Here".into(), false)],
        [(Act::LayerDown, "Layer -".into(), false), (Act::LayerUp, "Layer +".into(), false), (Act::Materials, "Materials".into(), state.show_materials)],
        [
            (Act::Mirror, "Mirror".into(), state.mirror),
            (Act::Step, format!("Step x{}", STEPS[state.step % STEPS.len()]), state.step != 0),
            (Act::Filter, FILTERS[usize::from(state.filter) % FILTERS.len()].into(), state.filter != 0),
        ],
        [
            (Act::Style, STYLES[usize::from(state.style) % STYLES.len()].into(), state.style != 0),
            (Act::Easy, "Easy".into(), state.easy),
            (Act::Lock, "Lock".into(), state.lock),
        ],
    ];
    for (row, cells) in rows.into_iter().enumerate() {
        for (col, (action, label, on)) in cells.into_iter().enumerate() {
            items.push(Item { rect: [8.0 + col as f32 * 66.0, ROWS_Y + row as f32 * 20.0, 64.0, 18.0], act: action, label, on });
        }
    }
    items.push(Item { rect: [8.0, ROWS_Y + 140.0, 196.0, 18.0], act: Act::Close, label: "Close".into(), on: false });
    items
}

fn entry_visible(game: &Game<'_>) -> bool {
    game.native_on(ID) && game.native_window() && game.native_playing() && !game.ui.hide_gui && game.player.is_some()
}

/// One finger. 0: not ours. 1: taken.
pub(super) fn touch(game: &mut Game<'_>, t: &winit::event::Touch) -> u8 {
    touch_at(game, t.id, t.phase, [t.location.x, t.location.y])
}

/// A finger or the mouse (`loc` in physical pixels) at one point of the panel.
fn touch_at(game: &mut Game<'_>, id: u64, phase: winit::event::TouchPhase, loc: [f64; 2]) -> u8 {
    use winit::event::TouchPhase;
    if !game.native_on(ID) || !game.native_window() {
        return 0;
    }
    let Some(b) = game.gui_scale() else { return 0 };
    let p = [loc[0] as f32 / b.scale, loc[1] as f32 / b.scale];
    let (open, owned, mats) = STATE.with(|cell| {
        let s = cell.borrow();
        (s.panel, s.owned.contains(&id), s.show_materials)
    });
    if owned {
        if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            STATE.with(|cell| {
                let mut s = cell.borrow_mut();
                s.owned.retain(|owned| *owned != id);
                if s.hold.is_some_and(|hold| hold.id == id) {
                    s.hold = None;
                }
            });
        }
        return 1;
    }
    if phase != TouchPhase::Started {
        return 0;
    }
    if !open {
        return 0;
    }
    if !game.native_playing() {
        return 0;
    }
    let inside_panel = hit(PANEL, p) || (mats && hit(materials_rect(b.width), p));
    if !inside_panel {
        return 0;
    }
    STATE.with(|cell| cell.borrow_mut().owned.push(id));
    let items = STATE.with(|cell| items(&cell.borrow()));
    if let Some(item) = items.iter().find(|item| hit(item.rect, p)) {
        act(game, item.act);
        if matches!(item.act, Act::Move(..)) {
            let now = Instant::now();
            STATE.with(|cell| cell.borrow_mut().hold = Some(Hold { id: id, act: item.act, since: now, last: now }));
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

/// A filled rectangle with its corners taken off: soft, and still two fills.
fn soft(game: &Game<'_>, batch: &mut horizon_client::hud::HudBatch, rect: [f32; 4], color: u32) {
    let [x, y, w, h] = rect;
    game.native_fill(batch, [x + 1.0, y, w - 2.0, h], color);
    game.native_fill(batch, [x, y + 1.0, w, h - 2.0], color);
}

fn button(game: &Game<'_>, batch: &mut horizon_client::hud::HudBatch, item: &Item, pressed: bool) {
    let [x, y, w, h] = item.rect;
    let fill = if item.on {
        0xE03A78E8
    } else if pressed {
        0xE05A6472
    } else {
        0xC0222830
    };
    soft(game, batch, [x - 1.0, y - 1.0, w + 2.0, h + 2.0], if item.on { 0xE0A8CCFF } else { 0xC0000000 });
    soft(game, batch, [x, y, w, h], fill);
    game.native_fill(batch, [x + 2.0, y, w - 4.0, 1.0], 0x30FFFFFF);
    let width = game.native_text_width(&item.label);
    game.native_text(batch, &item.label, [x + (w - width) / 2.0, y + (h - 8.0) / 2.0], 0xFFFFFF, true);
}

/// The text cut to fit `max` GUI pixels.
fn clip_w(game: &Game<'_>, text: &str, max: f32) -> String {
    if game.native_text_width(text) <= max {
        return text.to_owned();
    }
    let mut out: String = text.to_owned();
    while !out.is_empty() && game.native_text_width(&format!("{out}~")) > max {
        out.pop();
    }
    format!("{out}~")
}

/// Drawn after the whole GUI: the ghost block's name at the crosshair, and the panel while it is open.
pub(super) fn draw(game: &Game<'_>, batch: &mut horizon_client::hud::HudBatch) {
    if !game.native_on(ID) || !game.native_window() || game.player.is_none() {
        return;
    }
    let (w, h) = (batch.width, batch.height);
    let open = STATE.with(|cell| cell.borrow().panel);
    if !open {
        let (aim, note) = STATE.with(|cell| {
            let s = cell.borrow();
            let fresh = s.note_at.is_some_and(|at| at.elapsed().as_millis() < 2500);
            (s.aim.clone(), if fresh { s.note.clone() } else { String::new() })
        });
        if entry_visible(game) {
            let (text, color) = if note.is_empty() { (aim, 0xFFFFFF) } else { (note, 0xFFD060) };
            if !text.is_empty() {
                let width = game.native_text_width(&text);
                let (x, y) = ((w - width) / 2.0, h / 2.0 + 16.0);
                soft(game, batch, [x - 4.0, y - 3.0, width + 8.0, 13.0], 0xA00E1218);
                game.native_text(batch, &text, [x, y], color, true);
            }
            // The progress: a summary for a few seconds after the panel closes, then a small
            // line in the corner while the ghost is shown.
            let lines: Vec<(String, u32)> = STATE.with(|cell| {
                let s = cell.borrow();
                if s.schematic.is_none() || !s.visible || s.total_blocks == 0 {
                    return Vec::new();
                }
                let done = s.total_blocks.saturating_sub(s.left_total);
                let percent = done * 100 / s.total_blocks;
                let layer = s.layer.map(|l| {
                    if s.layer_total > 0 {
                        let p = s.layer_done * 100 / s.layer_total;
                        (format!("Layer {}: {p}%  ({}/{})", l + 1, s.layer_done, s.layer_total), percent_color(p))
                    } else {
                        (format!("Layer {}", l + 1), 0xB8C0CC)
                    }
                });
                if s.toast_at.is_some_and(|at| at.elapsed().as_secs_f32() < 7.0) {
                    let name = s.files.get(s.file).map_or("Litematica", |n| n.rsplit_once('.').map_or(n.as_str(), |(stem, _)| stem));
                    let mut out = vec![(format!("{name}: {percent}% done  ({done}/{})", s.total_blocks), percent_color(percent))];
                    if s.left_total == 0 {
                        out.push(("Everything is placed".to_owned(), 0x66DD66));
                    } else {
                        let mut kinds: Vec<(&String, &u32)> = s.remaining.iter().collect();
                        kinds.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
                        let list: Vec<String> = kinds.iter().take(3).map(|(n, c)| format!("{} x{c}", n.replace('_', " "))).collect();
                        out.push((format!("Missing {}: {}", s.left_total, list.join(", ")), 0xB8C0CC));
                    }
                    out.extend(layer);
                    out
                } else {
                    let mut out = vec![(format!("Litematica {percent}%"), percent_color(percent))];
                    out.extend(layer);
                    out
                }
            });
            let toast = STATE.with(|cell| cell.borrow().toast_at.is_some_and(|at| at.elapsed().as_secs_f32() < 7.0));
            for (n, (line, color)) in lines.iter().enumerate() {
                let width = game.native_text_width(line);
                let (x, y) = if toast { ((w - width) / 2.0, 24.0 + n as f32 * 13.0) } else { (6.0, 22.0 + n as f32 * 12.0) };
                soft(game, batch, [x - 4.0, y - 3.0, width + 8.0, 13.0], 0xA00E1218);
                game.native_text(batch, line, [x, y], *color, true);
            }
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
        let count = if s.files.len() > 1 { format!("  {}/{}", s.file + 1, s.files.len()) } else { String::new() };
        let file = match s.files.get(s.file) {
            Some(name) => {
                let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem);
                format!("{}{count}", clip_w(game, stem, 196.0 - game.native_text_width(&count)))
            }
            None => "No files".to_owned(),
        };
        let (place_line, view_line) = match (&s.schematic, placed(&s)) {
            (Some(schematic), Some((origin, _))) => (
                format!("{}x{}x{}  at {} {} {}", schematic.size[0], schematic.size[1], schematic.size[2], origin[0], origin[1], origin[2]),
                format!(
                    "turn {}  layer {}{}",
                    u32::from(s.turns) * 90,
                    s.layer.map_or("all".to_owned(), |l| if s.layer_total > 0 { format!("{} {}%", l + 1, s.layer_done * 100 / s.layer_total) } else { (l + 1).to_string() }),
                    if s.mirror { "  mirrored" } else { "" }
                ),
            ),
            _ => ("Nothing loaded".to_owned(), String::new()),
        };
        let mats: Vec<(String, u32, u32)> = if s.show_materials {
            let mut list: Vec<(String, u32, u32)> = s
                .materials
                .iter()
                .map(|(name, total)| (name.clone(), *total, if s.remaining_at.is_some() { s.remaining.get(name).copied().unwrap_or(0) } else { *total }))
                .collect();
            list.sort_by(|a, b| (b.2 == 0).cmp(&(a.2 == 0)).reverse().then(b.2.cmp(&a.2)));
            list.truncate(MATERIAL_LINES);
            list
        } else {
            Vec::new()
        };
        let progress = if s.schematic.is_some() && s.total_blocks > 0 {
            let done = s.total_blocks.saturating_sub(s.left_total);
            format!("Done {}%  ({}/{})", done * 100 / s.total_blocks, done, s.total_blocks)
        } else {
            String::new()
        };
        let near = if !s.status.is_empty() {
            s.status.clone()
        } else if s.schematic.is_some() {
            format!("Near: {} missing, {} wrong", s.missing, s.wrong)
        } else {
            String::new()
        };
        (items(&s), s.hold.map(|hold| hold.act), [file, place_line, view_line, progress, near], mats)
    });
    soft(game, batch, [PANEL[0] - 1.0, PANEL[1] - 1.0, PANEL[2] + 2.0, PANEL[3] + 2.0], 0xB05A90E0);
    soft(game, batch, PANEL, 0xD00E1218);
    game.native_fill(batch, [PANEL[0] + 1.0, PANEL[1] + 1.0, PANEL[2] - 2.0, 12.0], 0xE01C2838);
    game.native_text(batch, "Litematica", [9.0, 23.0], 0x9CC8FF, true);
    for (n, line) in lines.iter().enumerate() {
        let text = clip_w(game, line, 198.0);
        let color = if n == 0 {
            0xFFFFFF
        } else if n == 3 && !line.is_empty() {
            let done = STATE.with(|cell| {
                let s = cell.borrow();
                if s.total_blocks > 0 { s.total_blocks.saturating_sub(s.left_total) * 100 / s.total_blocks } else { 0 }
            });
            percent_color(done)
        } else {
            0xB8C0CC
        };
        game.native_text(batch, &text, [8.0, 36.0 + n as f32 * 10.0], color, true);
    }
    for item in &items {
        button(game, batch, item, held == Some(item.act));
    }
    if !materials.is_empty() {
        let rect = materials_rect(w);
        game.native_fill(batch, rect, 0xA0000000);
        game.native_text(batch, "Left / total", [rect[0] + 4.0, rect[1] + 3.0], 0xFFFFFF, true);
        for (n, (name, total, left)) in materials.iter().enumerate() {
            let (line, color) = if *left == 0 { (format!("ok {}", name.replace('_', " ")), 0x66DD66) } else { (format!("{left}/{total} {}", name.replace('_', " ")), 0xB8C0CC) };
            let text = clip_w(game, &line, rect[2] - 8.0);
            game.native_text(batch, &text, [rect[0] + 4.0, rect[1] + 14.0 + n as f32 * 10.0], color, true);
        }
    }
}

/// The physical mouse over a mod's panel: where it is, whether the left button is down, and
/// whether the mouse is what the player is using (then the game lets go of the pointer while
/// the panel is open, so the cursor shows and the view stops turning).
#[derive(Clone, Copy, Default)]
struct Pointer {
    pos: [f64; 2],
    down: bool,
    mode: bool,
    was_open: bool,
}

thread_local! {
    static POINTER: std::cell::Cell<Pointer> = std::cell::Cell::new(Pointer::default());
}

const MOUSE_ID: u64 = u64::MAX - 7;

/// A mouse event while the panel is open: moves and the left button act like one finger; every
/// click is taken so the game does not attack or place behind the panel.
pub(super) fn mouse(game: &mut Game<'_>, event: &winit::event::WindowEvent, real: bool) -> bool {
    use winit::event::{ElementState, MouseButton, TouchPhase, WindowEvent};
    if !real || !game.native_on(ID) || !STATE.with(|cell| cell.borrow().panel) {
        return false;
    }
    let mut p = POINTER.with(|c| c.get());
    p.mode = true;
    let taken = match event {
        WindowEvent::CursorMoved { position, .. } => {
            p.pos = [position.x, position.y];
            POINTER.with(|c| c.set(p));
            if p.down {
                touch_at(game, MOUSE_ID, TouchPhase::Moved, p.pos);
            }
            return false;
        }
        WindowEvent::MouseInput { state, button, .. } => {
            if *button == MouseButton::Left {
                let pressed = *state == ElementState::Pressed;
                p.down = pressed;
                POINTER.with(|c| c.set(p));
                touch_at(game, MOUSE_ID, if pressed { TouchPhase::Started } else { TouchPhase::Ended }, p.pos);
            }
            true
        }
        _ => false,
    };
    POINTER.with(|c| c.set(p));
    taken
}

/// Once a tick: while the panel is open and the mouse is in use, the pointer is let go; when the
/// panel closes it is taken back.
pub(super) fn pointer_sync(game: &mut Game<'_>) {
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
