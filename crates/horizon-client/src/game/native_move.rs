//! The movement controls a mod may take for itself (Freecam): they are read each tick and shown to
//! `native_movement_input`; when the mod zeroes them, the character stands still that tick.
use super::*;

impl Game<'_> {
    /// True when a mod zeroed controls that were held. `playing` is false on a screen, asleep or
    /// in a dialog: nothing is read then.
    pub(super) fn mods_take_movement(&self, playing: bool, stick: Option<[f32; 2]>) -> bool {
        if !playing {
            return false;
        }
        let held = |key| self.keys.contains(&key);
        let axis = |plus: bool, minus: bool| f32::from(u8::from(plus)) - f32::from(u8::from(minus));
        // Positive strafe is left, as the hook says.
        let (mut forward, mut strafe) = match stick {
            Some([left, ahead]) => (ahead, left),
            None => (
                axis(held(KeyCode::KeyW), held(KeyCode::KeyS)),
                axis(held(KeyCode::KeyA), held(KeyCode::KeyD)),
            ),
        };
        let mut jump = held(KeyCode::Space);
        let mut sneak = held(KeyCode::ShiftLeft);
        let was_held = forward != 0.0 || strafe != 0.0 || jump || sneak;
        self.native_movement_input(&mut forward, &mut strafe, &mut jump, &mut sneak);
        was_held && forward == 0.0 && strafe == 0.0 && !jump && !sneak
    }
}
