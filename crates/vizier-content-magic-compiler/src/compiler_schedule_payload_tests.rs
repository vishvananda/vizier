use super::*;
use crate::{
    CompiledCard, DefinitionCatalog, ReminderPolicy, RulesTextRenderer, TriggerEffect,
    TriggerPlayer,
};

fn source(oracle: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000329",
        "name": "Generic Delayed Trigger", "layout": "normal", "type_line": "Creature",
        "power": "2", "toughness": "2", "oracle_text": oracle,
    })
    .to_string()
}

fn seed(cancellable: bool) -> CompiledCard {
    let oracle = if cancellable {
        "Whenever this creature deals damage to a player, that player loses 1 life at the beginning of their next draw step unless they pay {1} before that draw step."
    } else {
        "When this creature dies, create a 4/4 red Bird creature token with flying at the beginning of the next end step."
    };
    crate::compile_oracle_fixture(&source(oracle), &crate::default_ruleset().unwrap()).unwrap()
}

fn compile(ast: AbilityAst) -> Result<CompiledCard, Box<crate::CardCoverage>> {
    crate::compile_structured_card(
        serde_json::from_str(&source("")).unwrap(),
        &[crate::StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast,
        }],
        &crate::default_ruleset().unwrap(),
    )
}

fn catalog(card: CompiledCard) -> DefinitionCatalog {
    let rules = crate::ruleset_for_cards(
        &crate::default_ruleset().unwrap(),
        std::slice::from_ref(&card),
    )
    .unwrap();
    crate::build_catalog(vec![card], &rules).unwrap()
}

fn text(catalog: &DefinitionCatalog) -> String {
    let report =
        RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    report.plain_text(catalog).unwrap()
}

fn effects(ast: &mut AbilityAst) -> &mut Vec<EffectSpec> {
    match ast {
        AbilityAst::TriggeredEffects { effects, .. } => effects,
        AbilityAst::SpellEffects(spell) => &mut spell.effects,
        _ => panic!("scheduled test ability"),
    }
}

fn token_payload() -> EffectSpec {
    let EffectSpec::ScheduleEffect {
        effect: crate::ScheduledPayload::Resolve(effect),
        ..
    } = &seed(false).abilities[0].spec.effects[0]
    else {
        panic!("token seed");
    };
    *effect.clone()
}

#[test]
fn delayed_payloads_compose_with_cancellation_step_and_scope() {
    crate::compiler_delayed_draw::tests::assert_delayed_draw_support();
    let controller = TriggerPlayer::AbilityController;
    for cancellable in [false, true] {
        for (payload, phrase) in [
            (token_payload(), "4/4 red Bird creature token with flying"),
            (
                EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::GainLife {
                        player: controller,
                        amount: 3,
                    },
                },
                "gain",
            ),
            (
                EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::LoseLife {
                        player: controller,
                        amount: 2,
                    },
                },
                "lose",
            ),
            (
                EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::DealDamage {
                        player: controller,
                        amount: 4,
                    },
                },
                "deals 4 damage",
            ),
        ] {
            for (boundary, words) in [
                (
                    ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
                    "the next end step",
                ),
                (
                    ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::EndOfCombat),
                    "the next end of combat step",
                ),
                (
                    ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::Draw),
                    "the next draw step",
                ),
                (
                    ScheduleBoundaryKind::controller(vizier_rules::ScheduleStep::End),
                    "your next end step",
                ),
                (
                    ScheduleBoundaryKind::controller(vizier_rules::ScheduleStep::EndOfCombat),
                    "your next end of combat step",
                ),
                (
                    ScheduleBoundaryKind::controller(vizier_rules::ScheduleStep::Draw),
                    "your next draw step",
                ),
            ] {
                let words = if cancellable {
                    words.replace("your", "their")
                } else {
                    words.to_owned()
                };
                let mut ast = seed(cancellable).abilities[0].ast.clone();
                effects(&mut ast)[0] = if cancellable {
                    EffectSpec::ScheduleEffect {
                        boundary,
                        unless_paid: Some((EffectRecipient::TriggerEventPlayer, 2)),
                        effect: crate::ScheduledPayload::Resolve(Box::new(payload.clone())),
                    }
                } else {
                    EffectSpec::ScheduleEffect {
                        unless_paid: None,
                        boundary,
                        effect: crate::ScheduledPayload::Resolve(Box::new(payload.clone())),
                    }
                };
                let rendered = text(&catalog(compile(ast).unwrap()));
                assert!(rendered.contains(phrase), "{rendered}");
                assert!(rendered.contains(&words), "{rendered}");
                assert_eq!(
                    rendered.contains("unless they pay {2}"),
                    cancellable,
                    "{rendered}"
                );
            }
        }
    }
}

#[test]
fn delayed_payloads_reject_unavailable_bindings_and_invalid_quantities() {
    let mut invalid_token = token_payload();
    let EffectSpec::CreateToken { count, .. } = &mut invalid_token else {
        unreachable!();
    };
    *count = crate::ResolutionNumberExpression::Constant(-1);
    for (index, payload) in [
        invalid_token,
        EffectSpec::GrantKeyword {
            keyword: crate::GrantedKeyword::Flying,
            recipient: EffectRecipient::Target,
        },
        EffectSpec::ScheduleEffect {
            boundary: ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
            unless_paid: None,
            effect: crate::ScheduledPayload::CapturedObject {
                subject: crate::EffectRecipient::Source,
                action: crate::ScheduledObjectAction::Destroy { condition: None },
            },
        },
        EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::LoseLife {
                player: TriggerPlayer::AbilityController,
                amount: i64::MIN,
            },
        },
        EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::GainLife {
                player: TriggerPlayer::SubjectController,
                amount: 1,
            },
        },
    ]
    .into_iter()
    .enumerate()
    {
        let mut ast = seed(false).abilities[0].ast.clone();
        effects(&mut ast)[0] = EffectSpec::ScheduleEffect {
            unless_paid: None,
            boundary: ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
            effect: crate::ScheduledPayload::Resolve(Box::new(payload)),
        };
        let error = compile(ast).unwrap_err();
        let expected = if index == 0 {
            crate::UnsupportedReason::InvalidSource
        } else {
            crate::UnsupportedReason::InvalidIr
        };
        assert!(
            error
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.reason == expected),
            "{error:?}"
        );
    }
}

fn object_set_seed() -> AbilityAst {
    crate::compile_oracle_fixture(&source("Creatures the active player controls attack this turn if able.\nAt the beginning of the next end step, destroy all non-Wall creatures that player controls that didn't attack this turn. Ignore this effect for each creature the player didn't control continuously since the beginning of the turn."), &crate::default_ruleset().unwrap()).unwrap().abilities[0].ast.clone()
}

#[test]
fn scheduled_object_sets_reject_missing_subjects_and_unsupported_conditions() {
    for mutation in 0..5 {
        let mut ast = object_set_seed();
        let EffectSpec::DestroyObjectSet {
            selector,
            conditions,
            ..
        } = &mut effects(&mut ast)[1]
        else {
            panic!("scheduled set");
        };
        match mutation {
            0 => selector.exclude_source = true,
            1 => selector.owner = Some(crate::EffectPlayer::AbilityController),
            2 => conditions.push(EffectCondition::AbilityActivationsThisTurnAtLeast(1)),
            3 => conditions.push(
                EffectCondition::ObjectContinuouslyControlledBySinceTurnStart {
                    player: EffectRecipient::AbilityController,
                },
            ),
            4 => conditions.push(EffectCondition::Not(Box::new(
                EffectCondition::ObjectAttackedThisTurn,
            ))),
            _ => unreachable!(),
        }
        let error = compile(ast).unwrap_err();
        assert!(
            error
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.reason == crate::UnsupportedReason::InvalidIr),
            "{error:?}"
        );
    }
}

#[test]
fn capture_free_rendering_rejects_extra_operations_and_changed_trigger_metadata() {
    for cancellable in [false, true] {
        let original = catalog(seed(cancellable));
        for mutation in 0..4 {
            let mut changed = original.clone();
            let primary = changed
                .abilities
                .iter()
                .find(|ability| ability.ordinal == 0)
                .unwrap()
                .id;
            let linked = changed.linked_ability_pair(primary).unwrap();
            let linked_program = changed
                .ability(linked)
                .unwrap()
                .programs
                .resolution
                .unwrap();
            let program_index = changed
                .programs
                .iter()
                .position(|program| std::ptr::eq(program, changed.program(linked_program).unwrap()))
                .unwrap();
            match mutation {
                0 => changed.programs[program_index].operations.insert(
                    0,
                    Operation::ConstInt {
                        out: Register::new(90, ValueType::Int),
                        value: 7,
                    },
                ),
                1 => {
                    changed
                        .abilities
                        .iter_mut()
                        .find(|ability| ability.id == linked)
                        .unwrap()
                        .trigger
                        .as_mut()
                        .unwrap()
                        .step = Some(TriggerStep::Upkeep);
                }
                2 => {
                    changed
                        .abilities
                        .iter_mut()
                        .find(|ability| ability.id == primary)
                        .unwrap()
                        .trigger
                        .as_mut()
                        .unwrap()
                        .exclude_source = true;
                }
                3 => changed.programs[program_index].captures.push(CaptureSpec {
                    tag: 0,
                    kind: CaptureKind::ChosenValue,
                    value_type: ValueType::Int,
                }),
                _ => unreachable!(),
            }
            assert!(
                !RulesTextRenderer::new(&changed, ReminderPolicy::None)
                    .render_card(changed.cards[0].id)
                    .is_complete()
            );
        }
    }
}
