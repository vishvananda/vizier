use super::*;
use crate::{ReminderPolicy, RulesTextRenderer};

fn source(oracle: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000327",
        "name": "Generic Scheduled Source", "layout": "normal",
        "type_line": "Artifact", "mana_cost": "{4}", "oracle_text": oracle,
    })
    .to_string()
}

fn catalog(oracle: &str) -> crate::DefinitionCatalog {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let mut compiled = crate::compile_json_line(&source(oracle), &ruleset).expect("scheduled card");
    // Route this mutation fixture to the program renderer. The ordinary
    // printed display is covered by the artifact round trip below.
    let primary = &mut compiled.abilities[0];
    primary.display = None;
    "effects.ordered".clone_into(&mut primary.mechanic_id);
    primary.spec.effects = vec![
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: crate::NumberExpr::Constant(3),
            recipient: EffectRecipient::Target,
        }),
        EffectSpec::ScheduleEffect {
            boundary: ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
            unless_paid: None,
            effect: crate::ScheduledPayload::CapturedObject {
                subject: EffectRecipient::Source,
                action: crate::ScheduledObjectAction::Destroy { condition: None },
            },
        },
    ];
    primary.program = analyze(&primary.spec)
        .expect("typed source schedule")
        .primary;
    primary.verification = ruleset
        .verify(&primary.program)
        .expect("verified source schedule");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    crate::build_catalog(vec![compiled], &linked).expect("catalog")
}

fn render(catalog: &crate::DefinitionCatalog) -> crate::RulesTextRenderReport {
    RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id)
}

#[test]
fn source_destruction_and_return_schedules_round_trip() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for oracle in [
        "{2}: This artifact deals 3 damage to any target. Destroy this artifact at the beginning of the next end step. Activate only if you've controlled this artifact continuously since the beginning of your most recent turn.",
        "{2}: Prevent the next 1 damage that would be dealt to any target this turn. Return this artifact to its owner's hand at the beginning of the next end step.",
    ] {
        let source = source(oracle);
        let card = crate::compile_json_line(&source, &ruleset).expect("source schedule");
        let evidence = crate::draft_evidence(&[card]).expect("evidence");
        let artifact = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&artifact).expect("load");
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), artifact);
        assert_eq!(
            render(&pack.catalog)
                .plain_text(&pack.catalog)
                .expect("text"),
            oracle
        );
    }
}

#[test]
fn source_schedule_rendering_rejects_unrepresented_bindings_and_payloads() {
    let oracle = "{2}: This artifact deals 3 damage to any target. Destroy this artifact at the beginning of the next end step.";
    let original = catalog(oracle);
    assert!(
        render(&original).is_complete(),
        "{:?}",
        render(&original).errors
    );
    let primary = original
        .programs
        .iter()
        .position(|program| program.kind == ProgramKind::Resolution)
        .unwrap();
    let linked = original
        .programs
        .iter()
        .position(|program| program.kind == ProgramKind::TriggerResolution)
        .unwrap();
    for mutation in 0..8 {
        let mut candidate = original.clone();
        match mutation {
            0 => candidate.programs[primary].captures[0].kind = CaptureKind::LockedTarget,
            1 => {
                let program = &mut candidate.programs[primary];
                let target = program.parameters[0];
                for operation in &mut program.operations {
                    if let Operation::Capture { value, .. } = operation {
                        *value = target;
                    }
                }
            }
            2 => {
                for operation in &mut candidate.programs[linked].operations {
                    if let Operation::ConstBool { value, .. } = operation {
                        *value = false;
                    }
                }
            }
            3 => candidate.programs[linked].operations.insert(
                0,
                Operation::ConstInt {
                    out: Register::new(20, ValueType::Int),
                    value: 9,
                },
            ),
            4 => {
                candidate
                    .abilities
                    .iter_mut()
                    .find(|ability| !ability.targets.is_empty())
                    .unwrap()
                    .targets[0]
                    .minimum = 0;
            }
            5 => {
                for operation in &mut candidate.programs[primary].operations {
                    if let Operation::ProposeEvent { inputs, .. } = operation {
                        inputs.swap(0, 1);
                    }
                }
            }
            6 => {
                for operation in &mut candidate.programs[primary].operations {
                    if let Operation::ApplyAction {
                        kind: ActionKind::ScheduleProgram,
                        item_bound,
                        ..
                    } = operation
                    {
                        *item_bound = 2;
                    }
                }
            }
            7 => candidate.programs[linked].parameters[0].value_type = ValueType::Player,
            _ => unreachable!(),
        }
        assert!(
            !render(&candidate).is_complete(),
            "unrepresented mutation {mutation}"
        );
    }
    let mut changed = original;
    for operation in &mut changed.programs[primary].operations {
        if let Operation::ConstScheduleBoundary { value, .. } = operation {
            *value = ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::Draw);
        }
    }
    assert_eq!(
        render(&changed)
            .plain_text(&changed)
            .expect("changed timing"),
        oracle.replace("next end step", "next draw step")
    );
}

#[test]
fn source_schedule_parser_rejects_unknown_or_extra_clauses() {
    let valid = "{2}: This artifact deals 3 damage to any target. Destroy this artifact at the beginning of the next end step.";
    let rules = crate::default_ruleset().unwrap();
    crate::compile_oracle_fixture(&source(valid), &rules).expect("source schedule");
    for suffix in [
        " Unknown effect.",
        " Activate only if an unknown condition.",
    ] {
        let text = format!("{valid}{suffix}");
        assert!(
            crate::compile_oracle_fixture(&source(&text), &rules).is_err(),
            "{text}"
        );
    }
}

#[test]
fn typed_same_target_effects_keep_order_before_source_registration() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = source(
        "{2}: Prevent the next 2 damage that would be dealt to any target this turn. Destroy this artifact at the beginning of the next end step.",
    );
    let mut card = crate::compile_oracle_fixture(&source, &ruleset).expect("source schedule");
    let primary = &mut card.abilities[0];
    primary.display = None;
    "effects.ordered".clone_into(&mut primary.mechanic_id);
    primary.spec.effects = vec![
        EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
            amount: crate::DamagePreventionAmount::Next(crate::NumberExpr::Constant(2)),
            subject: crate::DamagePreventionSubject::Recipient(EffectRecipient::Target),
            source: crate::DamageSourceSpec::Any,
            kind: crate::PreventedDamageKind::Any,
            rider: crate::DamagePreventionRider::None,
        }),
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: crate::NumberExpr::Constant(3),
            recipient: EffectRecipient::Target,
        }),
        EffectSpec::ScheduleEffect {
            boundary: ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
            unless_paid: None,
            effect: crate::ScheduledPayload::CapturedObject {
                subject: EffectRecipient::Source,
                action: crate::ScheduledObjectAction::Destroy { condition: None },
            },
        },
    ];
    primary.program = analyze(&primary.spec)
        .expect("independent immediate effects")
        .primary;
    primary.verification = ruleset.verify(&primary.program).expect("ordered program");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    assert_eq!(
        render(&catalog).plain_text(&catalog).expect("ordered text"),
        "{2}: Prevent the next 2 damage that would be dealt to any target this turn. This artifact deals 3 damage to that target. Destroy this artifact at the beginning of the next end step."
    );
}
