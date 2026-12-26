// While freecam is on, the mouse (or a finger on the screen) turns the camera, not the
// character: the game's own look runs on the camera's angles and the character's are put
// back after it. Cancels the original; the nested call runs it unchanged.
fn freecam_mouse(game: &mut crate::game::Game<'_>) -> std::ops::ControlFlow<()> {
    use crate::game::freecam as m;
    if !game.native_on(m::ID) || !game.native_window() || !m::begin() {
        return std::ops::ControlFlow::Continue(());
    }
    let (yaw, pitch) = (game.yaw, game.pitch);
    let (look_yaw, look_pitch) = m::look();
    game.yaw = look_yaw;
    game.pitch = look_pitch;
    game.apply_mouse_look();
    m::set_look(game.yaw, game.pitch);
    game.yaw = yaw;
    game.pitch = pitch;
    m::end();
    std::ops::ControlFlow::Break(())
}
