fn liveboard_fov(camera: [f64; 3], degrees: &mut f32) {
    crate::game::liveboard::camera(camera, *degrees);
}
