// The in-game hand editor takes the touches while it is open (and its entry button's).
// Breaks with `true` when it took the touch, which skips the game's own touch controls.
fn touch_punchy(
    game: &mut crate::game::Game<'_>,
    touch: &winit::event::Touch,
) -> std::ops::ControlFlow<bool> {
    if crate::game::punchy::touch(game, touch) == 0 {
        std::ops::ControlFlow::Continue(())
    } else {
        std::ops::ControlFlow::Break(true)
    }
}
