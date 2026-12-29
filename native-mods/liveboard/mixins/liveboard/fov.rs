fn liveboard_fov(partial: f32, camera: [f64; 3], degrees: &mut f32) {
    crate::game::liveboard::camera(partial, camera, *degrees);
}
