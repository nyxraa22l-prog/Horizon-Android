// Easy Place: the use button went down, so the block the ghost wants is brought to the ninth slot.
fn litematica_use(game: &mut crate::game::Game<'_>) {
    crate::game::litematica::before_use(game);
}
