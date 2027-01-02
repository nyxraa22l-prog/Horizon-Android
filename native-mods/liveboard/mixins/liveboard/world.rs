// The floating comments, drawn in the world (so they move and zoom as the world does).
fn liveboard_world(game: &crate::game::Game<'_>, primitives: &mut horizon_client::world_primitives::WorldPrimitives) {
    crate::game::liveboard::world(game, primitives);
}
