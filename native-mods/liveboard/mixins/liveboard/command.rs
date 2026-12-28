fn liveboard_command(game: &mut crate::game::Game<'_>, command: &str, ran: &mut bool) {
    crate::game::liveboard::command(game, command, ran);
}
