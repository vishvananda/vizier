//! Compile the named Oracle witnesses used by attached-effects tests.
pub(crate) fn get() -> &'static crate::CasePackCompiler {
    static COMPILER: std::sync::OnceLock<crate::CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        crate::CasePackCompiler::for_named_cards(&[
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
            "Dizzy Spell",
            "Archery Training",
            "Amphin Cutthroat",
            "Arcane Teachings",
            "Armored Warhorse",
            "Urza's Bauble",
            "Demystify",
            "Fortress Crab",
            "Giant Growth",
            "Grizzly Bears",
        ])
        .expect("canonical attached-effects fixture sources")
    })
}
