// The attack button went down: a bubble under the crosshair is broken instead of the block behind it.
fn liveboard_attack(game: &mut crate::game::Game<'_>) -> std::ops::ControlFlow<bool> {
    if crate::game::liveboard::attack(game) {
        std::ops::ControlFlow::Break(true)
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
