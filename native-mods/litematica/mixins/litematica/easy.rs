// Litematica's Easy Place: the held block follows the ghost.
fn litematica_easy(game: &mut crate::game::Game<'_>) {
    crate::game::litematica::pointer_sync(game);
    crate::game::litematica::tick_mut(game);
}
