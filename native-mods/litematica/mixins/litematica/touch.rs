// Litematica's panel takes the touches that land on it (and its entry button's). Cancels the
// original `android_aux_touch`; `Ok(true)` is "taken".
fn litematica_touch(
    game: &mut crate::game::Game<'_>,
    touch: &winit::event::Touch,
) -> std::ops::ControlFlow<Result<bool>> {
    if crate::game::litematica::touch(game, touch) == 0 {
        std::ops::ControlFlow::Continue(())
    } else {
        std::ops::ControlFlow::Break(Ok(true))
    }
}
