// Freecam: press a key (Z by default) and the camera leaves your character. The
// usual controls (the stick or WASD, jump, sneak, the mouse or a finger on the
// screen) now move and turn the camera, while the character stands still. Press the
// key again and the view goes back to the character. The wheel changes the speed.
// This file is both the mod's Cargo library (its tests run with `cargo test`) and the
// module the bundle adds to the game as crate::game::freecam.
use std::cell::Cell;
use std::time::Instant;

pub const ID: &str = "freecam";
pub const VERSION: &str = "0.1.0";
pub const DESCRIPTION: &str = "Press a key to send the camera flying free of your character, with the normal controls; press it again to return. The wheel changes the speed.";
pub const KEY: &str = "freecam";
pub const DEFAULT_KEY: &str = "key.keyboard.z";
/// Camera speed in blocks per second: the slowest, the fastest, the start.
pub const MIN_SPEED: f32 = 1.0;
pub const MAX_SPEED: f32 = 80.0;
pub const START_SPEED: f32 = 12.0;
/// Input older than this (a screen opened, the game paused) counts as none.
const STALE_SECS: f32 = 0.25;

#[derive(Clone, Copy)]
struct State {
    on: bool,
    /// The key is down (so key repeat does not toggle again).
    down: bool,
    pos: [f64; 3],
    yaw: f32,
    pitch: f32,
    /// One of our hooks is calling the game's own function again.
    busy: bool,
    /// Input: forward, strafe (left positive), up (jump up, sneak down).
    input: [f32; 3],
    input_at: Option<Instant>,
    last: Option<Instant>,
    speed: f32,
    /// The camera type before: 0 first person, 1 third person behind, 2 in front.
    before: u8,
}

thread_local! {
    static STATE: Cell<State> = const {
        Cell::new(State {
            on: false, down: false, pos: [0.0; 3], yaw: 0.0, pitch: 0.0, busy: false,
            input: [0.0; 3], input_at: None, last: None, speed: START_SPEED, before: 0,
        })
    };
}

fn update(f: impl FnOnce(&mut State)) {
    STATE.with(|s| {
        let mut v = s.get();
        f(&mut v);
        s.set(v);
    });
}

pub fn on() -> bool {
    STATE.with(|s| s.get().on)
}

/// The key went down or up. Some(true) when freecam must start now (the caller then
/// calls `start`), Some(false) when it ends, None when nothing changed. A press while
/// not playing (a screen is open) only ends freecam, never starts it.
pub fn key(playing: bool, pressed: bool) -> Option<bool> {
    let mut change = None;
    update(|s| {
        if !pressed {
            s.down = false;
            return;
        }
        if s.down {
            return;
        }
        s.down = true;
        if s.on {
            s.on = false;
            change = Some(false);
        } else if playing {
            s.on = true;
            change = Some(true);
        }
    });
    change
}

/// Puts the camera at `pos`, facing (`yaw`, `pitch`), remembering the camera type.
pub fn start(pos: [f64; 3], yaw: f32, pitch: f32, before: u8) {
    update(|s| {
        s.pos = pos;
        s.yaw = yaw;
        s.pitch = pitch.clamp(-90.0, 90.0);
        s.input = [0.0; 3];
        s.input_at = None;
        s.last = None;
        s.before = before;
    });
}

/// Turns freecam off again (the view could not be read when starting).
pub fn cancel() {
    update(|s| s.on = false);
}

pub fn before() -> u8 {
    STATE.with(|s| s.get().before)
}

/// The movement the player's controls gave this tick.
pub fn set_input(forward: f32, strafe: f32, up: f32, now: Instant) {
    update(|s| {
        s.input = [forward.clamp(-1.0, 1.0), strafe.clamp(-1.0, 1.0), up.clamp(-1.0, 1.0)];
        s.input_at = Some(now);
    });
}

/// Moves the camera by the time since the last call and returns its view.
pub fn advance(now: Instant) -> ([f64; 3], f32, f32) {
    let mut out = ([0.0; 3], 0.0, 0.0);
    update(|s| {
        let dt = s.last.map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f32().min(0.1));
        s.last = Some(now);
        let fresh = s
            .input_at
            .is_some_and(|t| now.saturating_duration_since(t).as_secs_f32() < STALE_SECS);
        if fresh && dt > 0.0 {
            let d = step(s.yaw, s.pitch, s.input, s.speed * dt);
            for i in 0..3 {
                s.pos[i] += f64::from(d[i]);
            }
        }
        out = (s.pos, s.yaw, s.pitch);
    });
    out
}

/// How far the camera moves: `dist` blocks along the input, where forward follows the
/// view (pitch included), strafe is sideways and up is straight up. Minecraft angles:
/// yaw 0 faces +Z, and a positive strafe is to the left.
pub fn step(yaw: f32, pitch: f32, input: [f32; 3], dist: f32) -> [f32; 3] {
    let (sy, cy) = yaw.to_radians().sin_cos();
    let (sp, cp) = pitch.to_radians().sin_cos();
    let forward = [-sy * cp, -sp, cy * cp];
    let left = [cy, 0.0, sy];
    let mut d = [0.0; 3];
    for i in 0..3 {
        d[i] = forward[i] * input[0] + left[i] * input[1];
    }
    d[1] += input[2];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if len > 1.0 {
        for v in &mut d {
            *v /= len;
        }
    }
    [d[0] * dist, d[1] * dist, d[2] * dist]
}

/// The wheel while on: faster (up) or slower (down). True when it was used.
pub fn wheel(steps: f32) -> bool {
    let mut on = false;
    update(|s| {
        on = s.on;
        if on {
            s.speed = (s.speed * 1.2f32.powf(steps)).clamp(MIN_SPEED, MAX_SPEED);
        }
    });
    on
}

/// Starts a hooked call; false when freecam is off or one is already running.
pub fn begin() -> bool {
    let s = STATE.with(|s| s.get());
    if !s.on || s.busy {
        return false;
    }
    update(|s| s.busy = true);
    true
}

pub fn end() {
    update(|s| s.busy = false);
}

/// The camera's (yaw, pitch).
pub fn look() -> (f32, f32) {
    STATE.with(|s| {
        let v = s.get();
        (v.yaw, v.pitch)
    })
}

pub fn set_look(yaw: f32, pitch: f32) {
    update(|s| {
        s.yaw = yaw;
        s.pitch = pitch.clamp(-90.0, 90.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_toggles_and_ignores_repeat() {
        assert_eq!(key(false, true), None, "not while a screen is open");
        key(false, false);
        assert_eq!(key(true, true), Some(true));
        assert_eq!(key(true, true), None, "key repeat");
        key(true, false);
        assert_eq!(key(false, true), Some(false), "a screen does not stop it ending");
        key(false, false);
        assert!(!on());
    }

    #[test]
    fn forward_follows_the_view() {
        let d = step(0.0, 0.0, [1.0, 0.0, 0.0], 2.0);
        assert!((d[2] - 2.0).abs() < 1e-5 && d[0].abs() < 1e-5 && d[1].abs() < 1e-5);
        let up = step(0.0, -90.0, [1.0, 0.0, 0.0], 1.0);
        assert!((up[1] - 1.0).abs() < 1e-5, "looking up, forward goes up");
        let left = step(0.0, 0.0, [0.0, 1.0, 0.0], 1.0);
        assert!((left[0] - 1.0).abs() < 1e-5);
        let both = step(0.0, 0.0, [1.0, 1.0, 0.0], 1.0);
        let len = (both[0] * both[0] + both[2] * both[2]).sqrt();
        assert!((len - 1.0).abs() < 1e-5, "diagonals are not faster");
    }

    #[test]
    fn the_camera_moves_with_fresh_input_only() {
        key(true, true);
        start([0.0, 64.0, 0.0], 0.0, 0.0, 1);
        let t0 = Instant::now();
        set_input(1.0, 0.0, 0.0, t0);
        advance(t0);
        let (p, _, _) = advance(t0 + std::time::Duration::from_millis(100));
        assert!(p[2] > 0.5, "moved forward");
        let (q, _, _) = advance(t0 + std::time::Duration::from_secs(5));
        assert!((q[2] - p[2]).abs() < 1e-9, "stale input does not move it");
        set_look(10.0, 200.0);
        assert_eq!(look(), (10.0, 90.0));
        assert!(wheel(1.0));
        key(true, false);
        key(true, true);
        assert!(!on());
        key(true, false);
    }

    #[test]
    fn a_hooked_call_is_not_hooked_twice() {
        key(true, true);
        assert!(begin());
        assert!(!begin());
        end();
        key(true, false);
        key(true, true);
        key(true, false);
        assert!(!begin());
    }
}
