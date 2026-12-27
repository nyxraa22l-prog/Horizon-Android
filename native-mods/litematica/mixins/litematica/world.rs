fn litematica_world(
    game: &crate::game::Game<'_>,
    camera: [f64; 3],
    primitives: &mut horizon_client::mod_api::WorldPrimitives,
) {
    crate::game::litematica::primitives(game, camera, primitives);
}
