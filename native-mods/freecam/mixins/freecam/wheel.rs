// While freecam is on, the wheel changes the camera's speed instead of the hotbar.
fn freecam_wheel(game: &crate::game::Game<'_>, steps: f32, claimed: &mut bool) {
    use crate::game::freecam as m;
    if game.native_on(m::ID) && m::wheel(steps) {
        *claimed = true;
    }
}
