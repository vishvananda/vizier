//! Generic Oracle subjects prove parsing, typed lowering, rendering and codecs.
use crate::{EffectSpec, NumberExpr, NumberVariable};
use vizier_rules::{ActionKind, Operation, ProgramKind};

fn source(name: &str, oracle: &str, type_line: &str, cost: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000d57",
        "name": name,
        "layout": "normal",
        "mana_cost": cost,
        "type_line": type_line,
        "oracle_text": oracle,
        "keywords": ["Discover"],
        "power": "2",
        "toughness": "2"
    })
    .to_string()
}

pub(crate) fn generic_discover_compiles_renders_and_roundtrips() {
    let base = crate::default_ruleset().unwrap();
    for (text, kind, cost) in [
        ("Discover 0.", "Sorcery", "{1}"),
        ("Discover 3.", "Sorcery", "{1}"),
        ("Discover 12.", "Instant", "{1}"),
        ("Discover X.", "Sorcery", "{X}"),
        (
            "Counter target artifact or creature spell. Discover X, where X is that spell's mana value.",
            "Instant",
            "{3}{U}{U}",
        ),
        (
            "Return up to one target permanent card from your graveyard to your hand. Discover 4.",
            "Sorcery",
            "{4}{G}",
        ),
        (
            "When this creature dies, discover 3.",
            "Creature — Bear",
            "{1}",
        ),
        (
            "When this creature enters, discover 4.",
            "Creature — Bear",
            "{1}",
        ),
        (
            "When this creature enters, if you cast it, discover 3.",
            "Creature — Bear",
            "{1}",
        ),
        ("{2}, {T}: Discover 5.", "Artifact", "{1}"),
    ] {
        for name in ["Generic Discoverer", "Unrelated Subject"] {
            let input = source(name, text, kind, cost);
            let card = crate::compile_json_line(&input, &base).unwrap();
            assert_eq!(
                card.abilities.len(),
                1,
                "keyword metadata duplicates action"
            );
            assert!(
                card.abilities[0]
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(
                        op,
                        Operation::ApplyAction {
                            kind: ActionKind::Discover,
                            ..
                        }
                    )),
                "{text}"
            );
            let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            let rendered = report.plain_text(&catalog).unwrap();
            assert_eq!(rendered, text);
            let compiled = crate::compile_json_line(&input, &base).unwrap();
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&input, &evidence).unwrap();
            assert_eq!(crate::load_cardpack(&bytes).unwrap().catalog, catalog);
        }
    }
}

pub(crate) fn discover_limits_and_program_kinds_are_typed() {
    for (limit, constant) in [
        (NumberExpr::Constant(0), Some(0)),
        (NumberExpr::Constant(4), Some(4)),
        (NumberExpr::Variable(NumberVariable::ChosenX), None),
    ] {
        for (kind, expected) in [
            (crate::AbilityKind::Spell, ProgramKind::Resolution),
            (crate::AbilityKind::Activated, ProgramKind::Resolution),
            (
                crate::AbilityKind::Triggered,
                ProgramKind::TriggerResolution,
            ),
        ] {
            let effect = EffectSpec::Discover {
                limit: limit.clone(),
            };
            let program = crate::compiler_discover::lower_effect(&effect, kind).unwrap();
            assert_eq!(program.kind, expected);
            assert_eq!(
                program.parameters.len(),
                if constant.is_some() { 1 } else { 2 }
            );
            if let Some(value) = constant {
                assert!(
                    matches!(program.operations.first(), Some(Operation::ConstInt { value: got, .. }) if *got == value)
                );
            }
            assert!(matches!(
                program.operations[program.operations.len() - 2],
                Operation::ApplyAction {
                    kind: ActionKind::Discover,
                    continuation_slot: Some(0),
                    ..
                }
            ));
            assert_eq!(
                ActionKind::from_tag(ActionKind::Discover.tag()),
                Some(ActionKind::Discover)
            );
        }
    }
    assert!(
        crate::compiler_discover::lower_effect(
            &EffectSpec::Discover {
                limit: NumberExpr::Constant(-1)
            },
            crate::AbilityKind::Spell,
        )
        .is_none()
    );
    assert!(
        crate::compiler_discover::lower_effect(
            &EffectSpec::Discover {
                limit: NumberExpr::Constant(3)
            },
            crate::AbilityKind::Static,
        )
        .is_none()
    );
}

pub(crate) fn discover_rejects_near_misses_and_unmodeled_guards() {
    let base = crate::default_ruleset().unwrap();
    for text in [
        "Discover.",
        "Discover -1.",
        "When this creature enters, if an opponent cast it, discover 3.",
    ] {
        assert!(
            crate::compile_json_line(
                &source("Generic Subject", text, "Creature — Bear", "{1}"),
                &base
            )
            .is_err(),
            "{text}"
        );
    }
}
