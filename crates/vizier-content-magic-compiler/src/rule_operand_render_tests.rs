use vizier_rules::{ActionKind, CapturedRuleKind, CombatMembershipKind, DurationKind, Operation};

use crate::{DefinitionCatalog, ReminderPolicy, RulesTextRenderer};

#[path = "rules_text_procedure_operand_tests.rs"]
mod procedures;

#[path = "rules_text_aura_return_tests.rs"]
mod aura_return;
#[path = "rules_text_consultation_operand_tests.rs"]
mod consultation;
#[path = "rules_text_marked_land_tests.rs"]
mod marked_land;
#[path = "rules_text_rampage_tests.rs"]
mod rampage;
#[path = "rules_text_rampage_spell_tests.rs"]
mod rampage_spell;

pub(crate) const YDWEN_EFREET_SOURCE: &str = r#"{"oracle_id":"15b9b0cc-47ef-4147-aba7-a7adae41921b","name":"Ydwen Efreet","layout":"normal","mana_cost":"{R}{R}{R}","type_line":"Creature — Efreet","power":"3","toughness":"6","oracle_text":"Whenever this creature blocks, flip a coin. If you lose the flip, remove this creature from combat and it can't block this turn. Creatures it was blocking that had become blocked by only this creature this combat become unblocked."}"#;

fn catalog(source: &str) -> DefinitionCatalog {
    let ruleset = crate::default_ruleset().unwrap();
    let card = crate::compile_json_line(source, &ruleset).unwrap();
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).unwrap();
    crate::load_cardpack(&artifact).unwrap().catalog
}

// Keep the executable program from normal compilation. Route mutations
// through the decoder without a retained display hiding a malformed operand.
pub(crate) fn program_catalog(source: &str, decoder: &str) -> DefinitionCatalog {
    let ruleset = crate::default_ruleset().unwrap();
    let mut card = crate::compile_oracle_fixture(source, &ruleset).unwrap();
    let ability = &mut card.abilities[0];
    ability.display = None;
    decoder.clone_into(&mut ability.mechanic_id);
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked).unwrap()
}

#[test]
fn relation_spells_render_after_artifact_round_trip() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000268","name":"Generic Relation Consumer","layout":"normal","type_line":"Creature — Human","oracle_text":"When this creature dies, destroy all creatures blocking or blocked by it. They can't be regenerated.","power":"1","toughness":"1"}"#;
    for source in [source, YDWEN_EFREET_SOURCE] {
        let ruleset = crate::default_ruleset().unwrap();
        let card = crate::compile_json_line(source, &ruleset).unwrap();
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let artifact = crate::compile_cardpack_artifact(source, &evidence).unwrap();
        let pack = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), artifact);
        let original = pack.catalog;
        let rendered = RulesTextRenderer::new(&original, ReminderPolicy::None)
            .render_card(original.cards[0].id);
        assert!(rendered.is_complete());
    }
}

#[test]
fn combat_membership_program_preserves_kind_and_history_selection() {
    let original = catalog(YDWEN_EFREET_SOURCE);
    let branch = original
        .programs
        .iter()
        .flat_map(|program| &program.operations)
        .find_map(|operation| {
            if let Operation::If {
                then_operations, ..
            } = operation
            {
                Some(then_operations)
            } else {
                None
            }
        })
        .expect("random branch");
    let kinds = branch
        .iter()
        .filter_map(|operation| {
            if let Operation::ConstCombatMembership { value, .. } = operation {
                Some(*value)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        kinds,
        [
            CombatMembershipKind::Remove,
            CombatMembershipKind::BecomeUnblocked
        ]
    );
    assert!(branch.iter().any(|operation| matches!(
        operation,
        Operation::Select {
            selector: vizier_rules::SelectorKind::ObjectsInSetBlockedOnlyByObjectThisCombat,
            ..
        }
    )));
}

#[test]
fn attack_requirement_rendering_preserves_supported_operands_and_rejects_bad_contracts() {
    let sources = include_str!("../../../fixtures/cards/supported-playtest.jsonl");
    for name in ["Siren's Call", "Nettling Imp"] {
        let mut source = sources
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .find(|source| source["name"] == name)
            .unwrap();
        source["name"] = "Generic Rule Consumer".into();
        source["oracle_id"] = "00000000-0000-4000-8000-000000000207".into();
        let original = if name == "Siren's Call" {
            // This mutation test exercises the ordered-effects decoder.
            // The normal node path has its own display and its scheduled
            // program and captures are checked in compiler_attack_requirement.
            let ruleset = crate::default_ruleset().unwrap();
            source["oracle_text"] = serde_json::Value::Null;
            let structured = crate::compile_structured_card(
                serde_json::from_str(&source.to_string()).unwrap(),
                &[crate::StructuredAbility {
                    face_index: 0,
                    ordinal: 0,
                    ast: crate::compiler_attack_requirement::mass_attack_requirement(),
                }],
                &ruleset,
            )
            .unwrap();
            let linked =
                crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&structured)).unwrap();
            crate::build_catalog(vec![structured], &linked).unwrap()
        } else {
            catalog(&source.to_string())
        };
        assert!(
            RulesTextRenderer::new(&original, ReminderPolicy::None)
                .render_card(original.cards[0].id)
                .is_complete()
        );
        for mutation in 0..6 {
            let mut changed = original.clone();
            let program = changed
                .programs
                .iter_mut()
                .find(|program| {
                    program.operations.iter().any(|operation| {
                        matches!(
                            operation,
                            Operation::ApplyAction {
                                kind: ActionKind::CreateRuleEffect,
                                ..
                            }
                        )
                    })
                })
                .unwrap();
            for operation in &mut program.operations {
                match (mutation, operation) {
                    (0, Operation::ConstCapturedRule { value, .. }) => {
                        *value = CapturedRuleKind::CantBlock;
                    }
                    (1, Operation::ConstDuration { value, .. }) => {
                        *value = DurationKind::Permanent;
                    }
                    (5, Operation::ConstDuration { value, .. }) => {
                        *value = DurationKind::UntilEndOfCombat;
                    }
                    (
                        2,
                        Operation::ApplyAction {
                            kind: ActionKind::CreateRuleEffect,
                            inputs,
                            ..
                        },
                    ) => {
                        inputs[1] =
                            vizier_rules::Register::new(99, vizier_rules::ValueType::Target);
                    }
                    (
                        3,
                        Operation::ApplyAction {
                            kind: ActionKind::CreateRuleEffect,
                            item_bound,
                            ..
                        },
                    ) => {
                        *item_bound = 2;
                    }
                    (
                        4,
                        Operation::ApplyAction {
                            kind: ActionKind::CreateRuleEffect,
                            continuation_slot,
                            ..
                        },
                    ) => {
                        *continuation_slot = Some(0);
                    }
                    _ => {}
                }
            }
            let report = RulesTextRenderer::new(&changed, ReminderPolicy::None)
                .render_card(changed.cards[0].id);
            if name == "Nettling Imp" && matches!(mutation, 0 | 5) {
                let text = report.plain_text(&changed).unwrap();
                assert!(
                    text.contains(if mutation == 0 {
                        "That creature can't block until end of turn."
                    } else {
                        "That creature attacks if able until end of combat."
                    }),
                    "{text}"
                );
                assert!(
                    text.contains("next end step if it didn't attack this turn"),
                    "{text}"
                );
            } else if name == "Siren's Call" && mutation == 5 {
                let text = report.plain_text(&changed).unwrap();
                assert!(
                    text.contains(
                        "Creatures the active player controls attack if able until end of combat."
                    ),
                    "{text}"
                );
                assert!(
                    text.contains("At the beginning of the next end step"),
                    "{text}"
                );
            } else {
                assert!(!report.is_complete(), "{name}, mutation {mutation}");
            }
        }
    }
}
