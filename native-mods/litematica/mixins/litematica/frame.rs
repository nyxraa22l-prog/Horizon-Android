fn litematica_frame(
    game: &crate::game::Game<'_>,
    camera: glam::DVec3,
    lines: &mut Vec<horizon_client::gizmos::Line>,
) {
    crate::game::litematica::frame(game, camera.to_array(), lines);
}
