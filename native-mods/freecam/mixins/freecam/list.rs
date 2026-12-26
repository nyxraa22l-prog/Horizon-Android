// Freecam's row in Options > Mods, with its key.
fn freecam_listed(mods: &mut Vec<crate::game::native_hooks::NativeMod>) {
    use crate::game::freecam as m;
    mods.push(crate::game::native_hooks::NativeMod {
        id: m::ID.into(),
        title: "Freecam".into(),
        description: m::DESCRIPTION.into(),
        keys: vec![[m::KEY.into(), "Freecam key".into(), m::DEFAULT_KEY.into()]],
    });
}
