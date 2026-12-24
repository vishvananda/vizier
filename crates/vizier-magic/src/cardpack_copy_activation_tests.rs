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

/// Each ability copies a spell that one target names, however the printed
/// words describe it.
#[test]
fn a_copy_of_a_described_target_spell_passes_cardpack_admission() {
    for source in [
        r#"{"oracle_id":"23e6df25-90db-42a4-8658-e592e67be15e","name":"Errant, Street Artist","layout":"normal","mana_cost":"{U}","type_line":"Legendary Creature — Human Rogue","oracle_text":"Flash\nDefender, haste\n{1}{U}, {T}: Copy target spell you control that wasn't cast. You may choose new targets for the copy.","power":"0","toughness":"3","keywords":["Haste","Flash","Defender"],"colors":["U"]}"#,
        r#"{"oracle_id":"34778e85-cd02-40c8-855c-4f4529aa458b","name":"Izzet Guildmage","layout":"normal","mana_cost":"{U/R}{U/R}","type_line":"Creature — Human Wizard","oracle_text":"({U/R} can be paid with either {U} or {R}.)\n{2}{U}: Copy target instant spell you control with mana value 2 or less. You may choose new targets for the copy.\n{2}{R}: Copy target sorcery spell you control with mana value 2 or less. You may choose new targets for the copy.","power":"2","toughness":"2","keywords":[],"colors":["R","U"]}"#,
        r#"{"oracle_id":"5482ddb1-7f7d-492a-aa3d-67c037062cc3","name":"Slick Imitator","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Ooze","oracle_text":"Start your engines! (If you have no speed, it starts at 1. It increases once on each of your turns when an opponent loses life. Max speed is 4.)\nMax speed — {1}, Sacrifice this creature: Copy target spell you control. You may choose new targets for the copy. (A copy of a permanent spell becomes a token.)","power":"1","toughness":"3","keywords":["Max speed","Start your engines!"],"colors":["U"]}"#,
        r#"{"oracle_id":"d6494704-54b2-4c80-acb4-184c9815c5f3","name":"Mirror Sheen","layout":"normal","mana_cost":"{1}{U/R}{U/R}","type_line":"Enchantment","oracle_text":"{1}{U/R}{U/R}: Copy target instant or sorcery spell that targets you. You may choose new targets for the copy.","keywords":[],"colors":["R","U"]}"#,
        r#"{"oracle_id":"ed2e8718-4b20-4310-96ce-05a29a24ef32","name":"Drafna, Founder of Lat-Nam","layout":"normal","mana_cost":"{1}{U}","type_line":"Legendary Creature — Human Artificer Advisor","oracle_text":"{1}{U}: Return target artifact you control to its owner's hand.\n{3}, {T}: Copy target artifact spell you control. (The copy becomes a token.)","power":"2","toughness":"1","keywords":[],"colors":["U"]}"#,
    ] {
        CardPack::from_json_lines(source)
            .unwrap_or_else(|error| panic!("cardpack admission of {source}: {error}"));
    }
}
