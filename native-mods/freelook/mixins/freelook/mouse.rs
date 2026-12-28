// While the key is held, every turn of the view (the mouse, a finger on the screen, a pad, the
// arrow keys) turns the camera, not the player: `Entity.turn`'s own arithmetic (0.15 degrees a
// unit, pitch within 90) on the camera's angles. The player's are not touched at all.
// Cancels the original.
fn freelook_turn(game: &mut crate::game::Game<'_>, xo: f64, yo: f64) -> std::ops::ControlFlow<()> {
    use crate::game::freelook as m;
    if !game.native_on(m::ID) || !game.native_window() || !m::held() {
        return std::ops::ControlFlow::Continue(());
    }
    let (yaw, pitch) = m::look(game.yaw, game.pitch);
    m::set_look(yaw + xo as f32 * 0.15, (pitch + yo as f32 * 0.15).clamp(-90.0, 90.0));
    std::ops::ControlFlow::Break(())
}
