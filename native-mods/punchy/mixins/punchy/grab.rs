// Lets go of the pointer while the hand editor is open and the mouse is in use.
fn grab_punchy(game: &mut crate::game::Game<'_>) {
    crate::game::punchy::pointer_sync(game);
}
