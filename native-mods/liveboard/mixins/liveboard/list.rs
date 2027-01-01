// Live Board's row in Options > Mods, with its keys.
fn liveboard_listed(mods: &mut Vec<crate::game::native_hooks::NativeMod>) {
    use crate::game::liveboard as m;
    mods.push(crate::game::native_hooks::NativeMod {
        id: m::ID.into(),
        title: "Live Board".into(),
        description: m::DESCRIPTION.into(),
        keys: vec![
            [m::KEY.into(), "Write a note".into(), m::DEFAULT_KEY.into()],
            [m::MENU_KEY.into(), "Where the settings are".into(), m::DEFAULT_MENU_KEY.into()],
            [m::HISTORY_KEY.into(), "Chat history".into(), m::DEFAULT_HISTORY_KEY.into()],
        ],
    });
}
