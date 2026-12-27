// Litematica's panel takes the touches that land on it (and its entry button's). Breaks with
// `true` when it took the touch, which skips the game's own touch controls.
fn litematica_touch(
    game: &mut crate::game::Game<'_>,
    touch: &winit::event::Touch,
) -> std::ops::ControlFlow<bool> {
    if crate::game::litematica::touch(game, touch) == 0 {
        std::ops::ControlFlow::Continue(())
    } else {
        std::ops::ControlFlow::Break(true)
    }
}
