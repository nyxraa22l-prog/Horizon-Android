// A click on a button of the settings page.
fn click_liveboard(game: &crate::game::Game<'_>, mod_id: &str, button: usize) {
    if mod_id == crate::game::liveboard::ID {
        crate::game::liveboard::click(game, button);
    }
}
