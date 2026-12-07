use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_oracle_fixture, default_ruleset,
    ruleset_for_cards,
};
use vizier_rules::{ActionKind, Operation};

fn source(text: &str, kind: &str) -> String {
    serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000c101", "name":"Generic Cloak Procedure",
        "layout":"normal", "type_line":kind, "mana_cost":"{0}", "oracle_text":text, "keywords":["Cloak"]
    }).to_string()
}

fn cloak_lowers_to_distinct_action_and_grants_ward_only_to_hidden_profile() {
    let base = default_ruleset().unwrap();
    for (text, kind) in [
        ("Cloak the top card of your library.", "Sorcery"),
        ("{T}: Cloak a card from your hand.", "Artifact"),
    ] {
        let card = compile_oracle_fixture(&source(text, kind), &base).expect("cloak compiles");
        assert_eq!(card.abilities[0].mechanic_id, "cloak");
        assert!(
            card.abilities
                .iter()
                .any(|ability| ability.mechanic_id == "cloak.ward")
        );
        let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card], &ruleset).unwrap();
        assert_eq!(
            catalog.faces[0].abilities.len(),
            1,
            "ward belongs to the face-down profile"
        );
        assert!(
            catalog
                .programs
                .iter()
                .any(|program| program.operations.iter().any(|op| matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::Cloak,
                        ..
                    }
                )))
        );
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}

fn cloak_rejects_other_sources_and_manifest_dread_meaning() {
    let base = default_ruleset().unwrap();
    for text in [
        "Cloak dread.",
        "Cloak a card from an opponent's hand.",
        "Cloak the bottom card of your library.",
        "Cloak a card from your graveyard.",
        "Cloaked the top card of your library.",
    ] {
        assert!(
            compile_oracle_fixture(&source(text, "Sorcery"), &base).is_err(),
            "{text}"
        );
    }
}

fn cloak_action_survives_artifact_round_trip() {
    let json = source("Cloak the top card of your library.", "Sorcery");
    let card = compile_oracle_fixture(&json, &default_ruleset().unwrap()).unwrap();
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let encoded = crate::compile_oracle_fixture_artifact(&json, &evidence).unwrap();
    let decoded = crate::load_cardpack(&encoded).unwrap();
    assert!(
        decoded
            .catalog
            .registries
            .card_types
            .id_for("Creature")
            .is_some()
    );
    assert!(
        decoded
            .catalog
            .programs
            .iter()
            .any(|program| program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::Cloak,
                    ..
                }
            )))
    );
    assert_eq!(ActionKind::Cloak.tag(), 240);
}

fn inspected_cloak_counts_and_plural_sources_are_typed_and_rendered() {
    let base = default_ruleset().unwrap();
    for text in [
        "Cloak the top two cards of your library.",
        "Look at the top five cards of your library, cloak two of them, and put the rest on the bottom of your library in a random order.",
    ] {
        let card = compile_oracle_fixture(&source(text, "Sorcery"), &base)
            .expect("counted cloak compiles");
        let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card], &ruleset).unwrap();
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
    for text in [
        "Look at the top five cards of your library, cloak six of them, and put the rest on the bottom of your library in a random order.",
        "Look at the top five cards of your library, cloak two of them, and put the rest on the bottom of your library in any order.",
        "Cloak the top zero cards of your library.",
    ] {
        assert!(
            compile_oracle_fixture(&source(text, "Sorcery"), &base).is_err(),
            "{text}"
        );
    }
}

pub(crate) fn assert_cloak_compiler_contract() {
    cloak_lowers_to_distinct_action_and_grants_ward_only_to_hidden_profile();
    cloak_rejects_other_sources_and_manifest_dread_meaning();
    cloak_action_survives_artifact_round_trip();
    inspected_cloak_counts_and_plural_sources_are_typed_and_rendered();
    step_modal_cloak_and_colorless_counters_round_trip();
}

fn step_modal_cloak_and_colorless_counters_round_trip() {
    let text = "At the beginning of combat on your turn, choose one —\n• Cloak a card from your hand.\n• Put a +1/+1 counter on each colorless creature you control.";
    let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000c104", "name":"Generic Combat Cloaker", "layout":"normal", "type_line":"Creature — Wizard", "mana_cost":"{2}{G}{U}", "power":"3", "toughness":"4", "oracle_text":text, "keywords":["Cloak"]}).to_string();
    let base = default_ruleset().unwrap();
    let card = compile_oracle_fixture(&source, &base).expect("step modes compile");
    let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
    let catalog = build_catalog(vec![card], &ruleset).unwrap();
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).unwrap(), text);
}
