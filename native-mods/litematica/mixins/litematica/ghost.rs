// Litematica's textured ghost blocks join the frame's entity batch.
fn litematica_ghost(
    game: &crate::game::Game<'_>,
    camera: glam::DVec3,
    out: &mut Vec<horizon_client::mesher::Vertex>,
) {
    crate::game::litematica::ghost_geometry(game, camera.to_array(), out);
}
