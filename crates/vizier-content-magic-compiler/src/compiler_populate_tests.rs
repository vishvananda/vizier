use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
    ruleset_for_cards,
};
use vizier_rules::{ActionKind, Operation};

pub(crate) fn populate_forms_compile_and_roundtrip() {
    let ruleset = default_ruleset().expect("ruleset");
    for (index, kind, text) in [
        (1, "Sorcery", "Populate."),
        (2, "Sorcery", "Populate X times."),
        (3, "Enchantment", "Whenever you cast a spell, populate."),
        (4, "Instant", "Exile target creature, then populate."),
        (5, "Artifact", "{2}: Populate."),
        (
            6,
            "Sorcery",
            "Populate. (Create a token that's a copy of a creature token you control.)",
        ),
        (
            7,
            "Sorcery",
            "Populate X times. (To populate, create a token that's a copy of a creature token you control. Do this X times.)",
        ),
        (
            8,
            "Enchantment",
            "Whenever you cast a spell, populate. (Create a token that's a copy of a creature token you control.)",
        ),
        (
            9,
            "Instant",
            "Exile target creature, then populate. (Create a token that's a copy of a creature token you control.)",
        ),
    ] {
        let source = serde_json::json!({"oracle_id": format!("00000000-0000-0000-0000-00000000800{index}"), "name": "Generic Populate Subject", "layout": "normal", "mana_cost": if index == 2 || index == 7 {"{X}{X}{G}"} else {"{W}"}, "type_line": kind, "oracle_text": text, "keywords": ["Populate"]});
        let card =
            compile_json_line(&source.to_string(), &ruleset).expect("generic populate compiles");
        assert!(
            card.abilities
                .iter()
                .any(
                    |ability| ability.program.operations.iter().any(|operation| matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::Populate,
                            ..
                        }
                    ))
                )
        );
        // Node lowering prints the text without its reminder.
        let text = if card
            .abilities
            .iter()
            .all(crate::catalog_builder::display::is_node_lowered)
        {
            crate::compiler_reminder::strip(text)
                .expect("reminder")
                .trim()
                .to_owned()
        } else {
            text.to_owned()
        };
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence)
            .expect("artifact encoding");
        let loaded = crate::load_cardpack(&bytes).expect("artifact decoding");
        let roundtrip = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .expect("decoded rules text");
        assert_eq!(roundtrip, text);
        let linked =
            ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked ruleset");
        let catalog = build_catalog(vec![card], &linked).expect("catalog");
        let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("typed rules text");
        assert_eq!(rendered, text);
    }
}
