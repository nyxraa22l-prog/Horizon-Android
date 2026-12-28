// While freecam is on, every turn of the view (the mouse, a finger on the screen, a pad, the
// arrow keys) turns the camera, not the character: the game's own turn runs on the camera's
// angles and the character's are put back after it. Cancels the original; the nested call runs
// it unchanged.
fn freecam_turn(game: &mut crate::game::Game<'_>, xo: f64, yo: f64) -> std::ops::ControlFlow<()> {
    use crate::game::freecam as fm;
    if !game.native_on(fm::ID) || !game.native_window() || !fm::begin() {
        return std::ops::ControlFlow::Continue(());
    }
    let (yaw, pitch) = (game.yaw, game.pitch);
    let model = game.player_model.as_ref().map(|p| (p.previous_head_pitch, p.head_pitch));
    let (look_yaw, look_pitch) = fm::look();
    game.yaw = look_yaw;
    game.pitch = look_pitch;
    game.turn_player(xo, yo);
    fm::set_look(game.yaw, game.pitch);
    game.yaw = yaw;
    game.pitch = pitch;
    if let (Some(p), Some((before, now))) = (game.player_model.as_mut(), model) {
        p.previous_head_pitch = before;
        p.head_pitch = now;
    }
    fm::end();
    std::ops::ControlFlow::Break(())
}
