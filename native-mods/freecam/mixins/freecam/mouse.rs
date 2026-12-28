// While freecam is on, every turn of the view (the mouse, a finger on the screen, a pad, the
// arrow keys) turns the camera, not the character: `Entity.turn`'s own arithmetic (0.15 degrees
// a unit, pitch within 90) on the camera's angles. The character is not touched at all.
// Cancels the original.
fn freecam_turn(game: &mut crate::game::Game<'_>, xo: f64, yo: f64) -> std::ops::ControlFlow<()> {
    use crate::game::freecam as fm;
    if !game.native_on(fm::ID) || !game.native_window() || !fm::on() {
        return std::ops::ControlFlow::Continue(());
    }
    let (yaw, pitch) = fm::look();
    fm::set_look(yaw + xo as f32 * 0.15, (pitch + yo as f32 * 0.15).clamp(-90.0, 90.0));
    std::ops::ControlFlow::Break(())
}
