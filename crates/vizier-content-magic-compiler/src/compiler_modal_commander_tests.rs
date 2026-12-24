//! Conditional modes compose arbitrary supported instructions without source identity.
use crate::CoverageStatus;

const HEADER: &str =
    "Choose one. If you control a commander as you cast this spell, you may choose both instead.";

pub(crate) fn commander_modes_lower_render_and_roundtrip_without_source_text() {
    let ruleset = crate::default_ruleset().unwrap();
    for (oracle_id, name) in [
        (
            "00000000-0000-4000-8000-000000009033",
            "Generic Conditional Choice",
        ),
        (
            "00000000-0000-4000-8000-000000009034",
            "Unrelated Modal Source",
        ),
    ] {
        for (first, second) in [
            (
                "Target player draws X cards.",
                "Target player mills twice X cards.",
            ),
            ("Destroy target artifact.", "Destroy target creature."),
            ("You gain 3 life.", "Draw a card."),
            (
                "Target player mills X cards.",
                "Target player draws a card.",
            ),
        ] {
            let text = format!("{HEADER}\n• {first}\n• {second}");
            let source = serde_json::json!({
                "oracle_id":oracle_id,
                "name":name, "layout":"normal", "type_line":"Instant",
                "mana_cost":"{X}{2}{U}", "oracle_text":text,
            })
            .to_string();
            let mut card = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
            assert_eq!(
                card.coverage.status,
                CoverageStatus::Parsed,
                "{:#?}",
                card.coverage
            );
            assert_eq!(card.abilities.len(), 1);
            let choice = card.abilities[0].spec.mode_choice.as_ref().unwrap();
            assert!(choice.extension.commander_both);
            assert_eq!(
                (choice.minimum, choice.maximum, choice.modes.len()),
                (1, 2, 2)
            );
            assert!(card.abilities[0].modes.iter().all(|mode| {
                !mode
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(op, vizier_rules::Operation::NativeCall { .. }))
            }));
            if second.contains("twice X") {
                use vizier_rules::{Operation, SelectorKind};
                let program = &card.abilities[0].modes[1].program;
                let [_, x] = program.parameters.as_slice() else {
                    panic!("mill mode must take the target player and X");
                };
                assert_eq!(x.value_type, vizier_rules::ValueType::Int);
                assert!(program.operations.windows(3).any(|ops| matches!(ops, [
                    Operation::ConstInt { out: two, value: 2 },
                    Operation::CheckedMultiply { out: count, left, right },
                    Operation::Select { selector:SelectorKind::TopObjectsInRegion, inputs, .. }
                ] if left == two && right == x && inputs.get(1) == Some(count))));
            }
            card.abilities[0].source.clear();
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:#?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
            let evidence =
                crate::draft_evidence(&[crate::compile_oracle_fixture(&source, &ruleset).unwrap()])
                    .unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(loaded.catalog.abilities, catalog.abilities);
        }
    }
}

pub(crate) fn commander_modes_reject_modified_condition_and_invalid_cardinality() {
    let valid = format!("{HEADER}\n• Destroy target artifact.\n• Destroy target creature.");
    for text in [
        valid.replace("as you cast this spell", "as this spell resolves"),
        valid.replace("control a commander", "own a commander"),
        valid.replace("may choose both", "choose both"),
        valid.replace("• Destroy target creature.", "• Unsupported effect."),
        valid.replace("\n• Destroy target creature.", ""),
        format!("{valid}\n• Destroy target land."),
    ] {
        assert!(
            crate::compiler_modal::compile_test_modal(&text, &[]).is_err(),
            "{text}"
        );
    }
}
