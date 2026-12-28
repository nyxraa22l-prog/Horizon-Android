// Litematica's Lock: a block that does not belong where it is aimed is not placed.
fn litematica_lock(game: &mut crate::game::Game<'_>) -> std::ops::ControlFlow<bool> {
    if crate::game::litematica::deny_place(game) {
        std::ops::ControlFlow::Break(true)
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
