// The freecam key: the camera leaves the character, or comes back to it.
fn freecam_key(game: &mut crate::game::Game<'_>, key: &str, pressed: bool) {
    use crate::game::freecam as m;
    use crate::game::perspective::CameraType;
    if !game.native_on(m::ID) || !game.native_window() {
        return;
    }
    if key != game.native_mod_key(m::ID, m::KEY, m::DEFAULT_KEY) {
        return;
    }
    let playing = game.native_playing();
    // Read the character's view BEFORE the toggle: once freecam is on, our own camera hook
    // answers `camera_view` with the free camera, which has no position yet.
    let view = if m::on() { None } else { game.camera_view(1.0) };
    match m::key(playing, pressed) {
        Some(true) => {
            let before = match game.camera_type {
                CameraType::FirstPerson => 0,
                CameraType::ThirdPersonBack => 1,
                CameraType::ThirdPersonFront => 2,
            };
            match view {
                Some((pos, yaw, pitch)) => {
                    m::start([pos.x, pos.y, pos.z], yaw, pitch, before);
                    // Third person so the character's body is drawn, standing there.
                    game.camera_type = CameraType::ThirdPersonBack;
                }
                None => m::cancel(),
            }
        }
        Some(false) => {
            game.camera_type = match m::before() {
                1 => CameraType::ThirdPersonBack,
                2 => CameraType::ThirdPersonFront,
                _ => CameraType::FirstPerson,
            };
        }
        None => {}
    }
}
