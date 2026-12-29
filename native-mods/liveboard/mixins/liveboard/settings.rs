// The settings page of Options > Mods: the buttons.
fn settings_liveboard(game: &crate::game::Game<'_>, mod_id: &str, buttons: &mut Vec<String>) {
    if mod_id == crate::game::liveboard::ID {
        crate::game::liveboard::settings(game, buttons);
    }
}
