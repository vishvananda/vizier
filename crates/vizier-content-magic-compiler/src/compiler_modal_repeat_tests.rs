pub(crate) fn run() {
    repeatable_modes_compile_render_and_round_trip_with_their_own_targets();
    repeated_header_does_not_admit_nearby_unsupported_permissions();
    modal_reminders_do_not_leave_whitespace_in_mode_instructions();
}

use crate::{CoverageStatus, ReminderPolicy, RulesTextRenderer, default_ruleset};

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000004751",
        "name": "Generic Repeated Modes", "layout": "normal",
        "mana_cost": "{0}", "type_line": "Instant", "oracle_text": text,
    })
    .to_string()
}

pub(crate) fn repeatable_modes_compile_render_and_round_trip_with_their_own_targets() {
    let ruleset = default_ruleset().unwrap();
    for text in [
        "Choose three. You may choose the same mode more than once.\n• Destroy target artifact.\n• You gain 2 life.",
        "Choose three. You may choose the same mode more than once.\n• Proliferate.\n• Target creature phases out.\n• Counter target activated or triggered ability.",
    ] {
        let json = source(text);
        let mut compiled = crate::compile_oracle_fixture(&json, &ruleset).unwrap();
        assert_eq!(
            compiled.coverage.status,
            CoverageStatus::Parsed,
            "{:?}",
            compiled.coverage
        );
        let choice = compiled.abilities[0].spec.mode_choice.as_ref().unwrap();
        assert!(choice.allow_repetition);
        assert_eq!((choice.minimum, choice.maximum), (3, 3));
        assert!(compiled.abilities[0].modes.iter().all(|mode| {
            !mode
                .program
                .operations
                .iter()
                .any(|op| matches!(op, vizier_rules::Operation::NativeCall { .. }))
        }));
        compiled.abilities[0].source.clear();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
        let evidence =
            crate::draft_evidence(&[crate::compile_oracle_fixture(&json, &ruleset).unwrap()])
                .unwrap();
        let artifact = crate::compile_oracle_fixture_artifact(&json, &evidence).unwrap();
        let loaded = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(
            loaded.catalog.abilities[0].mode_choice,
            catalog.abilities[0].mode_choice
        );
    }
}

pub(crate) fn repeated_header_does_not_admit_nearby_unsupported_permissions() {
    for header in [
        "Choose three. You must choose the same mode more than once.",
        "Choose three. You may choose the same mode exactly twice.",
        "Choose three. You may choose any mode more than once.",
    ] {
        let text = format!("{header}\n• Draw a card.\n• You gain 2 life.");
        assert!(crate::compiler_modal::compile_test_modal(&text, &[]).is_err());
    }
}

pub(crate) fn modal_reminders_do_not_leave_whitespace_in_mode_instructions() {
    let text = "Choose three. You may choose the same mode more than once.\n• Proliferate. (Choose any number of permanents and/or players, then give each another counter of each kind already there.)\n• Target creature phases out. (Treat it and anything attached to it as though they don't exist until its controller's next turn.)\n• Counter target activated or triggered ability.";
    let ruleset = default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(&source(text), &ruleset).unwrap();
    assert_eq!(compiled.abilities[0].modes.len(), 3);
}
