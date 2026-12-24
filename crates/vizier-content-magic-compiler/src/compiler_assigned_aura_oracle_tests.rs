use crate::{compile_json_line, default_ruleset};

fn assert_oracle_compiles(name: &str, oracle_id: &str, mana_cost: &str, oracle_text: &str) {
    let source = serde_json::json!({
        "oracle_id": oracle_id,
        "name": name,
        "layout": "normal",
        "mana_cost": mana_cost,
        "type_line": "Enchantment — Aura",
        "oracle_text": oracle_text,
        "keywords": ["Enchant"]
    })
    .to_string();
    let ruleset = default_ruleset().expect("default ruleset");
    let compiled = compile_json_line(&source, &ruleset)
        .unwrap_or_else(|coverage| panic!("{name} did not compile: {coverage:#?}"));
    assert!(
        !compiled.abilities.is_empty(),
        "{name} compiled no abilities"
    );
    crate::compiler::assert_packet_artifact_round_trip(&source);
}

pub(crate) fn one_with_the_stars_oracle_compiles() {
    assert_oracle_compiles(
        "One with the Stars",
        "0ab43fc3-53ec-4686-873d-8dbeee2634f4",
        "{3}{U}",
        "Enchant creature or enchantment\nEnchanted permanent is an enchantment and loses all other card types. (It still has its abilities, but it's no longer a creature.)",
    );
}

pub(crate) fn pooling_venom_oracle_compiles() {
    assert_oracle_compiles(
        "Pooling Venom",
        "4933c2a9-0ef7-4b59-8c55-faa1cb3abbc2",
        "{1}{B}",
        "Enchant land\nWhenever enchanted land becomes tapped, its controller loses 2 life.\n{3}{B}: Destroy enchanted land.",
    );
}

pub(crate) fn hard_cover_oracle_compiles() {
    assert_oracle_compiles(
        "Hard Cover",
        "8613d71b-4ac9-490d-b883-aefe03bcebce",
        "{U}",
        "Enchant creature\nEnchanted creature gets +0/+2 and has \"{T}: Draw a card, then discard a card.\"",
    );
}

pub(crate) fn prophetic_ravings_oracle_compiles() {
    assert_oracle_compiles(
        "Prophetic Ravings",
        "69af7bff-fb8c-4f59-88a1-6bfa87ba400a",
        "{R}",
        "Enchant creature\nEnchanted creature has haste and \"{T}, Discard a card: Draw a card.\"",
    );
}

pub(crate) fn generic_compositions_round_trip_and_reject_other_subjects() {
    for amount in [1, 3, 7] {
        assert_oracle_compiles(
            "Generic Tap Life Loss Aura",
            "00000000-0000-4000-8000-00000000af04",
            "{B}",
            &format!(
                "Enchant land\nWhenever enchanted land becomes tapped, its controller loses {amount} life.\n{{1}}: Destroy enchanted land."
            ),
        );
    }
    let ruleset = default_ruleset().expect("ruleset");
    {
        let text =
            "Enchant creature\nEquipped creature is an enchantment and loses all other card types.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000af04",
            "name": "Generic Unsupported Attachment Clause",
            "layout": "normal", "type_line": "Enchantment — Aura",
            "oracle_text": text, "keywords": ["Enchant"]
        })
        .to_string();
        assert!(compile_json_line(&source, &ruleset).is_err(), "{text}");
    }
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000af04",
        "name": "Generic Owner Attachment Clause",
        "layout": "normal", "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant land\nWhenever enchanted land becomes tapped, its owner loses 2 life.",
        "keywords": ["Enchant"]
    }).to_string();
    let card = compile_json_line(&source, &ruleset).unwrap();
    let program = &card.abilities[1].program;
    assert!(program.operations.iter().any(|op| matches!(op,
        vizier_rules::Operation::Query { kind: vizier_rules::QueryKind::ObjectOwner, inputs, .. }
            if inputs == &[program.parameters[0]])));
}
