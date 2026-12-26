// While freecam is on, the view is the free camera's, not the character's. Cancels the
// original.
fn freecam_camera(
    game: &mut crate::game::Game<'_>,
    partial: f32,
) -> std::ops::ControlFlow<Option<(glam::DVec3, f32, f32)>> {
    use crate::game::freecam as m;
    let _ = partial;
    if !game.native_on(m::ID) || !game.native_window() || !m::on() {
        return std::ops::ControlFlow::Continue(());
    }
    let (pos, yaw, pitch) = m::advance(std::time::Instant::now());
    std::ops::ControlFlow::Break(Some((glam::DVec3::new(pos[0], pos[1], pos[2]), yaw, pitch)))
}
