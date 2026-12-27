// The in-game hand editor takes the touches while it is open (and its entry button's).
// Cancels the original `android_aux_touch`; `Ok(true)` is "taken".
fn touch_punchy(
    game: &mut crate::game::Game<'_>,
    touch: &winit::event::Touch,
) -> std::ops::ControlFlow<Result<bool>> {
    match crate::game::punchy::touch(game, touch) {
        0 => std::ops::ControlFlow::Continue(()),
        1 => std::ops::ControlFlow::Break(Ok(true)),
        _ => {
            game.android_release_touch_keys(true);
            std::ops::ControlFlow::Break(Ok(true))
        }
    }
}
