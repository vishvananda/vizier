//! Variable-cardinality modes reuse the shared mode IR and canonical verbs.
pub(crate) fn run() {
    choose_one_or_more_lowers_bounds_and_roundtrips_without_source();
}

use crate::{
    CoverageStatus, ReminderPolicy, RulesTextRenderer, build_catalog, default_ruleset,
    ruleset_for_cards,
};

fn choose_one_or_more_lowers_bounds_and_roundtrips_without_source() {
    let ruleset = default_ruleset().unwrap();
    for (type_line, prefix) in [("Instant", ""), ("Artifact", "{1}: ")] {
        for count in 2..=4 {
            let instructions = [
                "Destroy target artifact.",
                "Destroy target enchantment.",
                "Destroy target land.",
                "You gain 2 life.",
            ];
            let text = format!(
                "{prefix}Choose one or more —\n• {}",
                instructions[..count].join("\n• ")
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000004801",
                "name": "Generic Many Mode Source", "layout": "normal",
                "mana_cost": "{1}", "type_line": type_line, "oracle_text": text,
            })
            .to_string();
            let mut compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
            assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
            assert_eq!(compiled.abilities.len(), 1);
            let ability = &mut compiled.abilities[0];
            let choice = ability.spec.mode_choice.as_ref().unwrap();
            assert_eq!((choice.minimum, usize::from(choice.maximum)), (1, count));
            assert_eq!(choice.modes.len(), count);
            assert_eq!(ability.modes.len(), count);
            for (index, mode) in ability.modes.iter().enumerate() {
                assert_eq!(usize::try_from(mode.ordinal).unwrap(), index + 1);
                assert!(mode.verification.worst_case_work > 0);
                assert!(!mode.program.operations.iter().any(|operation| {
                    matches!(operation, vizier_rules::Operation::NativeCall { .. })
                }));
            }
            assert_ne!(choice.modes[0].targets, choice.modes[1].targets);
            if count == 4 {
                assert!(choice.modes[3].targets.is_empty());
            }
            // A node-lowered ability prints its Oracle text from its
            // display template.
            assert!(ability.display.is_some());
            ability.source.clear();
            let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
            let catalog = build_catalog(vec![compiled], &linked).unwrap();
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
            let evidence =
                crate::draft_evidence(&[crate::compile_oracle_fixture(&source, &ruleset).unwrap()])
                    .unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(
                loaded.catalog.abilities[0].mode_choice,
                catalog.abilities[0].mode_choice
            );
        }
    }
}
