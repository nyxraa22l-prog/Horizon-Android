// The settings panel takes the touches that land on it.
fn liveboard_touch(
    game: &mut crate::game::Game<'_>,
    touch: &winit::event::Touch,
) -> std::ops::ControlFlow<bool> {
    if crate::game::liveboard::touch(game, touch) == 0 {
        std::ops::ControlFlow::Continue(())
    } else {
        std::ops::ControlFlow::Break(true)
    }
}
