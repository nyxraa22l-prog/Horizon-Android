// The mouse over the hand editor: clicks press its buttons, and every click is taken while it is open.
fn mouse_punchy(
    game: &mut crate::game::Game<'_>,
    event: &winit::event::WindowEvent,
    real: bool,
) -> std::ops::ControlFlow<bool> {
    if crate::game::punchy::mouse(game, event, real) {
        std::ops::ControlFlow::Break(true)
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
