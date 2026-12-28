// The mouse over Litematica's panel: clicks press its buttons, and every click is taken while it is open.
fn litematica_mouse(
    game: &mut crate::game::Game<'_>,
    event: &winit::event::WindowEvent,
    real: bool,
) -> std::ops::ControlFlow<bool> {
    if crate::game::litematica::mouse(game, event, real) {
        std::ops::ControlFlow::Break(true)
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
