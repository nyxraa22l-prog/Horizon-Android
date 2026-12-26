// While freecam is on, the movement controls move the camera and the character stands
// still: what was read is kept for the camera and zeroed for the character.
fn freecam_movement(
    game: &crate::game::Game<'_>,
    forward: &mut f32,
    strafe: &mut f32,
    jump: &mut bool,
    sneak: &mut bool,
) {
    use crate::game::freecam as m;
    if !game.native_on(m::ID) || !game.native_window() || !m::on() {
        return;
    }
    let up = f32::from(u8::from(*jump)) - f32::from(u8::from(*sneak));
    m::set_input(*forward, *strafe, up, std::time::Instant::now());
    *forward = 0.0;
    *strafe = 0.0;
    *jump = false;
    *sneak = false;
}
