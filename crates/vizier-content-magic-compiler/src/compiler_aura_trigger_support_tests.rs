use crate::{
    CoverageStatus, ReminderPolicy, RulesTextRenderer, compile_json_line, default_ruleset,
};

pub(crate) fn assigned_aura_cards_compile_and_render_from_oracle_text() {
    let sources = [
        serde_json::json!({
            "oracle_id": "3abc09a9-3baa-45ff-b048-53e42d4fa9f2",
            "name": "Flamespeaker's Will",
            "layout": "normal",
            "mana_cost": "{R}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature you control\nEnchanted creature gets +1/+1.\nWhenever enchanted creature deals combat damage to a player, you may sacrifice this Aura. If you do, destroy target artifact.",
            "keywords": ["Enchant"]
        }),
        serde_json::json!({
            "oracle_id": "ea29c489-bd04-4f36-8b59-bccaac153152",
            "name": "Mortal Obstinacy",
            "layout": "normal",
            "mana_cost": "{W}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature you control\nEnchanted creature gets +1/+1.\nWhenever enchanted creature deals combat damage to a player, you may sacrifice this Aura. If you do, destroy target enchantment.",
            "keywords": ["Enchant"]
        }),
        serde_json::json!({
            "oracle_id": "659a259d-f75e-4af3-b568-c63225e647de",
            "name": "Sporogenic Infection",
            "layout": "normal",
            "mana_cost": "{1}{B}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nWhen this Aura enters, target player sacrifices a creature of their choice other than enchanted creature.\nWhen enchanted creature is dealt damage, destroy it.",
            "keywords": ["Enchant"]
        }),
        serde_json::json!({
            "oracle_id": "8efbe68c-622c-4986-a375-7e0bf780eb2e",
            "name": "Consuming Ferocity",
            "layout": "normal",
            "mana_cost": "{1}{R}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant non-Wall creature\nEnchanted creature gets +1/+0.\nAt the beginning of your upkeep, put a +1/+0 counter on enchanted creature. If that creature has three or more +1/+0 counters on it, it deals damage equal to its power to its controller, then destroy that creature and it can't be regenerated.",
            "keywords": ["Enchant"]
        }),
    ];
    let ruleset = default_ruleset().expect("ruleset");
    let mut sources = sources.to_vec();
    for word in ["two", "five"] {
        let mut variant = sources[3].clone();
        variant["oracle_text"] = variant["oracle_text"]
            .as_str()
            .unwrap()
            .replace("three", word)
            .into();
        sources.push(variant);
    }
    for source in &sources {
        let source_line = source.to_string();
        let compiled = compile_json_line(&source_line, &ruleset)
            .unwrap_or_else(|coverage| panic!("uncompiled coverage: {coverage:#?}"));
        assert_eq!(
            compiled.coverage.status,
            CoverageStatus::Parsed,
            "coverage: {:#?}",
            compiled.coverage
        );
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let encoded = crate::compile_cardpack_artifact(&source_line, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&encoded).expect("decode");
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), encoded);
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(
            report.is_complete(),
            "{:?}; programs: {:#?}",
            report.errors,
            pack.catalog.programs
        );
        assert_eq!(
            report.plain_text(&pack.catalog).unwrap(),
            source["oracle_text"].as_str().unwrap()
        );
    }
}

#[cfg(test)]
pub(crate) fn assert_aura_damage_destroy_contracts() {
    crate::compiler_triggers::attached_combat_sacrifice_destroy::tests::optional_aura_sacrifice_gates_destroy_of_the_named_target_type();
    crate::compiler_triggers::attached_entry_sacrifice::tests::target_player_chooses_a_creature_other_than_the_enchanted_creature();
    crate::compiler_triggers::attached_upkeep_counter_power_destroy::tests::attached_upkeep_counter_threshold_damages_power_then_prevents_regeneration();
}
