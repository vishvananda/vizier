use super::CardPack;

const DUAL_CASTING: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000991","name":"Generic Copy Grant Aura","layout":"normal","mana_cost":"{1}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature has \"{R}, {T}: Copy target instant or sorcery spell you control. You may choose new targets for the copy.\"","keywords":["Enchant"]}"#;

const FLOWSTONE_EMBRACE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000992","name":"Generic Flowstone Aura","layout":"normal","mana_cost":"{1}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\n{T}: Enchanted creature gets +2/-2 until end of turn.","keywords":["Enchant"]}"#;

pub(super) fn activated_aura_copy_and_temporary_pump_pass_cardpack_admission() {
    for (name, source) in [
        ("Dual Casting", DUAL_CASTING),
        ("Flowstone Embrace", FLOWSTONE_EMBRACE),
    ] {
        CardPack::from_json_lines(source)
            .unwrap_or_else(|error| panic!("{name} cardpack admission: {error}"));
    }
}
