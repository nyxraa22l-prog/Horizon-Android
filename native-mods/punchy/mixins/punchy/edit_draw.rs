// Entry button and edit-mode controls of the in-game hand editor, drawn after the whole GUI.
fn edit_draw_punchy(game: &crate::game::Game<'_>, batch: &mut horizon_client::hud::HudBatch) {
    crate::game::punchy::edit_draw(game, batch);
}
