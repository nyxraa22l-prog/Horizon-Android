// Litematica's row in Options > Mods, with its key.
fn litematica_listed(mods: &mut Vec<crate::game::native_hooks::NativeMod>) {
    use crate::game::litematica as m;
    mods.push(crate::game::native_hooks::NativeMod {
        id: m::ID.into(),
        title: "Litematica".into(),
        description: m::DESCRIPTION.into(),
        keys: vec![[m::KEY.into(), "Open the panel".into(), m::DEFAULT_KEY.into()]],
    });
}
