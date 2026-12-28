// The mouse over the settings panel: a click presses a button, and every click is taken while it is open.
fn liveboard_mouse(
    game: &mut crate::game::Game<'_>,
    event: &winit::event::WindowEvent,
    real: bool,
) -> std::ops::ControlFlow<bool> {
    if crate::game::liveboard::mouse(game, event, real) {
        std::ops::ControlFlow::Break(true)
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
