// Each frame while the voice chat menu is open: apply what was clicked,
// then hand the menu the latest state. When the screen closes, the menu
// closes with it and the pointer goes back to the game.
pub(super) fn run(game: &mut crate::game::Game<'_>) {
    use crate::game::official_voicechat as m;
    use horizon_client::options_ui::voicechat_menu as menu;
    // Live Board's menu is run by Live Board.
    if !menu::is_open() || menu::is_live() {
        return;
    }
    menu::set_indonesian(horizon_client::ui_theme::i18n::indonesian());
    if game.screen != crate::game::Screen::Options || !menu::shows(&game.ui.options) {
        menu::closed();
        voicechat_engine::set_testing(false);
        if game.screen == crate::game::Screen::Playing {
            game.capture(true);
        }
        return;
    }
    if menu::take_done() {
        let _ = game.options_key(winit::keyboard::KeyCode::Escape, None);
        return;
    }
    m::sync_menu(game);
}
