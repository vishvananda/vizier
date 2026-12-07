use super::{compile_json_line, default_ruleset};
use crate::{AbilityAst, EffectSpec, NumberExpr, NumberVariable};
#[path = "compiler_trigger_paralyze_tests.rs"]
mod paralyze_tests;
#[path = "compiler_trigger_payment_tests.rs"]
mod payment_tests;

#[path = "compiler_trigger_life_loss_tests.rs"]
mod life_loss_tests;
#[path = "compiler_trigger_source_life_tests.rs"]
mod source_life_tests;

#[test]
fn source_death_scheduling_and_state_absence_triggers_compile_generically() {
    crate::compiler_triggers::attached_creature_death_return::tests::attached_creature_death_returns_to_the_named_owner_destination();
    crate::compiler_triggers::attached_creature_death_return::tests::entry_counter_is_part_of_relocation_under_trigger_controller();
    crate::compiler_triggers::attached_creature_death_return::tests::attached_creature_death_return_compiles_and_renders_without_identity();
    crate::compiler_triggers::attached_zone_change_token::tests::attached_token_oracle_text_compiles_renders_and_roundtrips_without_identity();

    crate::compiler_triggers::source_graveyard_return::tests::aura_return_compiles_renders_and_roundtrips_composed_clauses();
    crate::compiler_triggers::source_graveyard_return::tests::aura_return_rendering_refuses_mutated_contracts();
    crate::compiler_triggers::source_dies_damage::tests::assert_source_dies_damage();
    crate::compiler_triggers::assert_source_death_draw_contract();
    crate::compiler_triggers::source_dies_token::tests::source_death_treasure_compiles_renders_and_roundtrips_without_identity();
    crate::class_trigger_shape::tests::assert_dies_draw_compiles_renders_and_decodes_exactly();
    let ruleset = default_ruleset().expect("ruleset");
    let rukh_source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000401","name":"Generic Delayed Egg","layout":"normal","mana_cost":"{3}{R}","type_line":"Creature — Bird Egg","oracle_text":"When this creature dies, create a 4/4 red Bird creature token with flying at the beginning of the next end step.","power":"0","toughness":"3"}"#;
    let rukh =
        crate::compile_oracle_fixture(rukh_source, &ruleset).expect("scheduled token trigger");
    assert_eq!(rukh.abilities.len(), 2);
    assert!(matches!(
        &rukh.abilities[0].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::ScheduleEffect { effect: crate::ScheduledPayload::Resolve(effect), .. }]
                if matches!(effect.as_ref(), EffectSpec::CreateToken { count: crate::ResolutionNumberExpression::Constant(1), token }
                    if token.name == "Bird Token"
                        && token.colors == [crate::ManaColor::Red]
                        && token.keywords == [crate::GrantedKeyword::Flying]))
    ));
    assert!(
        rukh.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::ScheduleProgram,
                    ..
                }
            ))
    );
    assert!(
        rukh.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::CreateToken,
                    ..
                }
            ))
    );
    assert!(
        crate::compile_oracle_fixture(
            &rukh_source.replace(
                "at the beginning of the next end step.",
                "at the beginning of the next upkeep.",
            ),
            &ruleset,
        )
        .is_err()
    );
    for (name, oracle_text, expected_controller) in [
        (
            "Generic Land-Dependent Creature",
            "When you control no lands, sacrifice this creature.",
            Some(crate::EffectRecipient::AbilityController),
        ),
        (
            "Generic Battlefield-Dependent Enchantment",
            "When there are no creatures on the battlefield, sacrifice this enchantment.",
            None,
        ),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-000000000402","name":"{name}","layout":"normal","mana_cost":"{{2}}{{G}}","type_line":"Enchantment Creature","oracle_text":"{oracle_text}","power":"2","toughness":"2"}}"#
        );
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("state trigger");
        let trigger = compiled.abilities[0]
            .spec
            .trigger
            .as_ref()
            .expect("trigger");
        assert_eq!(trigger.event, crate::TriggerEventKind::StateTrigger);
        assert!(trigger.object_filter.is_none());
        assert!(trigger.intervening_condition.is_none());
        let condition = trigger.observation_condition.as_ref().expect("observation");
        assert!(matches!(
            condition,
            crate::TriggerObservationCondition::PermanentSet(crate::EffectCondition::Not(_))
        ));
        assert_eq!(
            condition.object_set().expect("set").controller,
            expected_controller
        );
    }
    let discarded = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000333","name":"Generic Necropotence Trigger","layout":"normal","mana_cost":"{3}","type_line":"Enchantment","oracle_text":"Whenever you discard a card, exile that card from your graveyard."}"#,
        &ruleset,
    )
    .expect("discard exile trigger");
    assert!(matches!(
        &discarded.abilities[0].ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.event == crate::TriggerEventKind::ZoneChange
                && trigger.from_zone == Some(crate::AbilityZone::Hand)
                && trigger.to_zone.is_none()
                && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Discard
                && effects == &[crate::EffectSpec::Primitive(crate::EffectPrimitive::MoveResolutionObject { entry: None, object: 0, destination: crate::ZoneMoveDestination::SharedRegion {
                        region: vizier_rules::RegionKind::Exile,
                        placement: crate::ZoneMovePlacement::Top,
                    } })]
    ));
    source_life_tests::assert_source_life_triggers(&ruleset);
}
#[test]
fn damage_to_source_counter_trigger_compiles_generically() {
    crate::compiler_triggers::attached_damage_destroy::tests::attached_damage_destroy_compiles_and_renders_without_card_identity();

    crate::compiler_triggers::enrage_effects_compile_render_and_roundtrip_without_card_identity();
    crate::compiler_triggers::source_combat_counter::tests::combat_counter_preserves_trigger_and_counter_proposal();
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_json_line(
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000105","name":"Any Damage Grower","layout":"normal","mana_cost":"{3}{G}","type_line":"Creature — Fungus","oracle_text":"Whenever this creature is dealt damage, put a +1/+1 counter on it.","power":"2","toughness":"2"}"#,
        &ruleset,
    )
    .expect("damage-recipient trigger");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.subject == crate::TriggerSubject::DamageRecipientSource
                && matches!(effects.as_slice(), [EffectSpec::TriggerPlayerChange {
                    effect: crate::TriggerEffect::PutPlusOneCounterOnSource,
                }])
    ));
    let trigger = compiled.abilities[0]
        .spec
        .trigger
        .as_ref()
        .expect("damage trigger metadata");
    assert_eq!(trigger.event, crate::TriggerEventKind::Damage);
    assert_eq!(
        trigger.subject,
        crate::TriggerSubject::DamageRecipientSource
    );
    assert_eq!(trigger.object_filter, None);
    assert_eq!(
        compiled.abilities[0].program.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );
    assert!(matches!(
        compiled.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::ConstInt { value: 1, .. },
            vizier_rules::Operation::ConstInt { value: 1, .. },
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::CounterChange,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));
}
#[test]
fn source_becoming_tapped_can_damage_its_controller() {
    crate::compiler_triggers::attached_fixed_damage::tests::attached_entry_and_upkeep_damage_compile_with_damage_proposals();
    crate::compiler_triggers::inspired::tests::inspired_effects_compile_render_and_roundtrip_generically();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000306","name":"Generic Pain Land","layout":"normal","type_line":"Land","oracle_text":"Whenever this land becomes tapped, it deals 1 damage to you."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("source tap trigger");
    let ability = &compiled.abilities[0];
    assert!(ability.spec.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == crate::TriggerEventKind::PermanentTapped
            && trigger.subject == crate::TriggerSubject::Source
            && trigger.controller_scope == crate::TriggerControllerScope::SourceController
    }));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Damage,
            ..
        }
    )));
    assert!(
        crate::compile_oracle_fixture(
            &source.replace("becomes tapped", "becomes untapped"),
            &ruleset,
        )
        .is_err()
    );
}
#[test]
fn random_discard_spell_and_damage_trigger_compile_generically() {
    crate::compiler_triggers::entry_optional_hand_discard::tests::aura_entry_optional_nonland_discard_is_typed_and_targeted();
    crate::compiler_triggers::entry_optional_hand_discard::tests::private_optional_discard_artifact_and_rules_text_roundtrip();

    crate::compiler_curiosity_family_tests::assigned_card_aura_oracles_compile_and_render();
    crate::compiler_triggers::source_combat_draw::tests::assert_combat_draw_contract();
    let ruleset = default_ruleset().expect("ruleset");
    life_loss_tests::life_loss_sacrifice_unless_discard_compiles_its_trigger_contract();
    life_loss_tests::life_loss_sacrifice_unless_discard_keeps_its_own_activated_ability();
    life_loss_tests::life_loss_sacrifice_unless_discard_renders_from_typed_parts();
    let spell = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000103","name":"Any Mind Twist","layout":"normal","mana_cost":"{X}{B}","type_line":"Sorcery","oracle_text":"Target player discards X cards at random."}"#,
        &ruleset,
    )
    .expect("targeted random discard");
    let trigger = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000104","name":"Any Specter","layout":"normal","mana_cost":"{1}{U}{B}","type_line":"Creature — Specter","oracle_text":"Flying\nWhenever this creature deals damage to an opponent, that player discards a card at random.","power":"2","toughness":"2","keywords":["Flying"]}"#,
        &ruleset,
    )
    .expect("damage-triggered random discard");
    assert!(matches!(
        &spell.abilities[0].ast,
        AbilityAst::SpellEffects(spec)
            if matches!(spec.effects.as_slice(), [EffectSpec::RandomDiscard {
                count: NumberExpr::Variable(NumberVariable::ChosenX),
                recipient: crate::EffectRecipient::Target,
            }])
    ));
    assert_eq!(
        spell.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::Player
    );
    assert_eq!(
        spell.abilities[0].program.kind,
        vizier_rules::ProgramKind::Resolution
    );
    assert!(matches!(
        spell.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::ValidateTarget { .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::DiscardRandom,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));
    assert!(matches!(
        &trigger.abilities[0].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::RandomDiscard {
                count: NumberExpr::Constant(1),
                recipient: crate::EffectRecipient::TriggerEventPlayer,
            }])
    ));
    let trigger_spec = trigger.abilities[0]
        .spec
        .trigger
        .as_ref()
        .expect("damage trigger metadata");
    assert_eq!(trigger_spec.event, crate::TriggerEventKind::Damage);
    assert_eq!(trigger_spec.subject, crate::TriggerSubject::Source);
    assert_eq!(
        trigger_spec.object_filter,
        Some(crate::TargetSpecPredicate::OpponentPlayer)
    );
    assert_eq!(
        trigger.abilities[0].program.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );
    assert!(matches!(
        trigger.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::ConstInt { value: 1, .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::DiscardRandom,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));
    let life = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-0000-0000-00000000011c","name":"Any Damage Drainer","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Creature — Human Wizard","oracle_text":"Whenever this creature deals damage, you gain that much life.","power":"1","toughness":"1"}"#,
        &ruleset,
    )
    .expect("damage amount life trigger");
    assert!(matches!(
        life.abilities[0].ast,
        AbilityAst::TriggeredEffects { .. }
    ));
    assert_eq!(
        life.abilities[0]
            .program
            .parameters
            .iter()
            .map(|parameter| parameter.value_type)
            .collect::<Vec<_>>(),
        vec![
            vizier_rules::ValueType::Player,
            vizier_rules::ValueType::Int,
        ]
    );
    assert!(
        life.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::LifeChange,
                        ..
                    }
                )
            })
    );
    assert!(crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-0000-0000-00000000011d","name":"Near Damage Drainer","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Creature — Human Wizard","oracle_text":"Whenever this creature deals combat damage, you gain that much life.","power":"1","toughness":"1"}"#,
        &ruleset,
    )
    .is_err());
}
#[test]
fn upkeep_sacrifice_compiles_without_card_identity_dispatch() {
    crate::compiler_triggers::attached_upkeep_return_objects::tests::upkeep_return_reads_the_enchanted_object_and_returns_its_attached_auras();
    crate::compiler_triggers::attached_upkeep_return_objects::tests::generic_upkeep_return_aura_compiles_and_renders_without_identity();
    crate::compiler_kinship::tests::assert_foundation();
    super::trigger_card_tests::assert_upkeep_may_untap_target_and_source_compiles_as_typed_optional_action();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000095","name":"Any Hungry Demon","layout":"normal","mana_cost":"{4}{B}{B}{B}","type_line":"Creature — Demon","oracle_text":"Flying, trample\nAt the beginning of your upkeep, sacrifice a creature other than this creature. If you can't, this creature deals 7 damage to you.","power":"7","toughness":"7","keywords":["Flying","Trample"]}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("upkeep sacrifice creature");
    assert_eq!(compiled.abilities.len(), 1);
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::DealDamage {
                    player: crate::TriggerPlayer::AbilityController,
                    amount: 7,
                },
            }])
    ));
    let trigger = compiled.abilities[0]
        .spec
        .trigger
        .as_ref()
        .expect("trigger metadata");
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    let sacrifice = trigger
        .resolution_sacrifice
        .as_ref()
        .expect("resolution sacrifice");
    assert!(matches!(
        &sacrifice.predicate,
        crate::TargetSpecPredicate::PermanentTypes(types)
            if types == &[crate::PermanentType::Creature]
    ));
    assert_eq!(
        sacrifice.controller,
        crate::TriggerPlayer::AbilityController
    );
    assert_eq!(
        sacrifice.chooser,
        crate::ResolutionSacrificeChooser::Controller
    );
    assert!(sacrifice.exclude_source);
    assert_eq!(
        sacrifice.effect_on,
        crate::ResolutionSacrificeOutcome::Unavailable
    );
    assert!(trigger.resolution_payment.is_none());

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-0000000001b4","name":"Generic Leshrac Minion","layout":"normal","mana_cost":"{3}{B}{B}","type_line":"Creature — Minion","oracle_text":"Protection from black\nAt the beginning of your upkeep, this creature deals 5 damage to you unless you sacrifice a creature other than this creature. If this creature deals damage to you this way, tap it.\n{T}: Destroy target creature or land.","power":"2","toughness":"2","keywords":["Protection"]}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("upkeep damage and destroy");
    let upkeep = compiled
        .abilities
        .iter()
        .find(|ability| ability.spec.trigger.is_some())
        .expect("upkeep trigger");
    let trigger = upkeep.spec.trigger.as_ref().expect("trigger");
    let sacrifice = trigger
        .resolution_sacrifice
        .as_ref()
        .expect("sacrifice resolution");
    assert!(sacrifice.exclude_source);
    assert_eq!(sacrifice.minimum, 0);
    assert_eq!(
        sacrifice.effect_on,
        crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable
    );
    assert_eq!(trigger.resolution_payment, None);
    assert!(matches!(
        upkeep.spec.effects.as_slice(),
        [
            crate::EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: crate::NumberExpr::Constant(5),
                recipient: crate::EffectRecipient::AbilityController,
            }),
            crate::EffectSpec::SetObjectTappedIfDamageDealtToTarget { tapped: true }
        ]
    ));
    assert!(compiled.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [crate::EffectSpec::DestroyObject {
            recipient: crate::EffectRecipient::Target,
            regeneration_allowed: true,
        }]
    ) && matches!(
        ability.spec.targets.as_slice(),
        [crate::TargetSpec {
            predicate: crate::TargetSpecPredicate::PermanentTypes(types),
            ..
        }] if types == &[crate::PermanentType::Creature, crate::PermanentType::Land]
    )));

    let infernal = r#"{"oracle_id":"2f33aced-c737-4b3c-ba25-aff7b340c2d7","name":"Infernal Denizen","layout":"normal","mana_cost":"{7}{B}","type_line":"Creature — Demon","oracle_text":"At the beginning of your upkeep, sacrifice two Swamps. If you can't, tap this creature, and an opponent may gain control of a creature you control of their choice for as long as this creature remains on the battlefield.\n{T}: Gain control of target creature for as long as this creature remains on the battlefield.","power":"5","toughness":"7"}"#;
    let compiled = crate::compile_oracle_fixture(infernal, &ruleset).expect("Infernal Denizen");
    let trigger = compiled
        .abilities
        .iter()
        .find(|ability| ability.spec.trigger.is_some())
        .expect("Infernal upkeep trigger");
    assert!(matches!(
        trigger.spec.effects.as_slice(),
        [EffectSpec::SacrificeObjectSet { count: Some(2), .. }]
    ));
    assert!(trigger.spec.targets.is_empty());
    assert!(matches!(
        trigger
            .spec
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.resolution_payment.as_ref()),
        Some(crate::ResolutionPaymentSpec {
            payer: crate::TriggerPlayer::AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Declined,
            cost: crate::ResolutionPaymentCostSpec::MoveSelectedPermanents {
                mandatory: true,
                minimum: 2,
                maximum: 2,
                ..
            },
            ..
        })
    ));
    assert!(vizier_content_magic::upkeep_opponent_control_program::matches(&trigger.program));
    assert!(
        trigger
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    );
    assert!(matches!(
        trigger.continuous_programs.as_slice(),
        [program]
            if crate::decode_static_operation(program)
                == Ok(crate::StaticOperation::SetCapturedController {
                    target_capture: 0,
                    controller_capture: 1,
                })
    ));
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    crate::compile_oracle_fixture_artifact(infernal, &evidence)
        .expect("Infernal Denizen artifact and rules text");
}

#[test]
fn fixed_upkeep_payments_compile_with_declined_outcomes() {
    crate::compiler_triggers::upkeep_life_loss::tests::assert_upkeep_life_loss_contract();
    let ruleset = default_ruleset().expect("ruleset");
    let sources = [
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000091","name":"Any Phantasmal Creature","layout":"normal","mana_cost":"{3}{U}","type_line":"Creature — Illusion","oracle_text":"Flying\nAt the beginning of your upkeep, sacrifice this creature unless you pay {U}.","power":"4","toughness":"1","keywords":["Flying"]}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000092","name":"Any Sustained Enchantment","layout":"normal","mana_cost":"{2}{W}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, sacrifice this enchantment unless you pay {W}{W}."}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000093","name":"Any Forceful Creature","layout":"normal","mana_cost":"{2}{G}{G}{G}{G}","type_line":"Creature — Elemental","oracle_text":"Trample\nAt the beginning of your upkeep, this creature deals 8 damage to you unless you pay {G}{G}{G}{G}.","power":"8","toughness":"8","keywords":["Trample"]}"#,
    ];
    let expected = [
        (
            vec![crate::ManaSymbol::Kind(crate::ManaKind::Blue)],
            EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice,
        ),
        (
            vec![
                crate::ManaSymbol::Kind(crate::ManaKind::White),
                crate::ManaSymbol::Kind(crate::ManaKind::White),
            ],
            EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice,
        ),
        (
            vec![crate::ManaSymbol::Kind(crate::ManaKind::Green); 4],
            EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::DealDamage {
                    player: crate::TriggerPlayer::AbilityController,
                    amount: 8,
                },
            },
        ),
    ];

    for (source, (symbols, unpaid_effect)) in sources.into_iter().zip(expected) {
        let compiled =
            crate::compile_oracle_fixture(source, &ruleset).expect("fixed upkeep payment");
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = &compiled.abilities[0].ast
        else {
            panic!("fixed upkeep payment AST")
        };
        assert_eq!(effects, &[unpaid_effect]);
        let payment = trigger
            .resolution_payment
            .as_ref()
            .expect("resolution payment");
        assert!(matches!(
            &payment.cost,
            crate::ResolutionPaymentCostSpec::Fixed(mana_cost)
                if mana_cost.symbols == symbols
        ));
        assert_eq!(
            trigger.controller_scope,
            crate::TriggerControllerScope::SourceController
        );
        assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
        assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    }

    let farmstead = crate::compile_oracle_fixture(
        r#"{"oracle_id":"0d71b157-09a0-4fd4-beb9-103117a784ad","name":"Farmstead","layout":"normal","mana_cost":"{W}{W}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nEnchanted land has \"At the beginning of your upkeep, you may pay {W}{W}. If you do, you gain 1 life.\""}"#,
        &ruleset,
    )
    .expect("Farmstead granted upkeep payment");
    assert_eq!(farmstead.abilities.len(), 3);
    assert!(matches!(
        &farmstead.abilities[1].ast,
        AbilityAst::StaticGrantAbility { selector, .. }
            if selector.permanent_types == [crate::PermanentType::Land]
                && selector.object_relation == crate::StaticObjectRelation::AttachedToSource
    ));
    assert!(!farmstead.abilities[2].intrinsic);
    assert!(matches!(
        &farmstead.abilities[2].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::GainLife {
                    player: crate::TriggerPlayer::AbilityController,
                    amount: 1,
                },
            }])
    ));
    let trigger = farmstead.abilities[2]
        .spec
        .trigger
        .as_ref()
        .expect("Farmstead upkeep trigger");
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    let payment = trigger
        .resolution_payment
        .as_ref()
        .expect("Farmstead resolution payment");
    assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    assert!(matches!(
        &payment.cost,
        crate::ResolutionPaymentCostSpec::Fixed(mana_cost)
            if mana_cost.symbols == [
                crate::ManaSymbol::Kind(crate::ManaKind::White),
                crate::ManaSymbol::Kind(crate::ManaKind::White),
            ]
    ));
}

#[test]
fn permanent_death_payment_compiles_without_card_identity_dispatch() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000101","name":"Any Death Toll","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"Whenever a creature dies, you may pay {2}. If you do, you gain 3 life."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("death payment trigger");

    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &compiled.abilities[0].ast
    else {
        panic!("death payment AST")
    };
    assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
    assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
    assert!(matches!(
        &trigger.object_filter,
        Some(crate::TargetSpecPredicate::PermanentTypes(permanent_types))
            if permanent_types == &[crate::PermanentType::Creature]
    ));
    assert!(matches!(
        effects.as_slice(),
        [crate::EffectSpec::TriggerPlayerChange {
            effect: crate::TriggerEffect::GainLife {
                player: crate::TriggerPlayer::AbilityController,
                amount: 3,
            }
        }]
    ));
    let payment = compiled.abilities[0]
        .spec
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.resolution_payment.as_ref())
        .expect("resolution payment");
    assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    assert!(matches!(
        &payment.cost,
        crate::ResolutionPaymentCostSpec::Fixed(mana_cost)
            if mana_cost.symbols == [crate::ManaSymbol::Generic(2)]
    ));

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000011e","name":"Any Life Construct","layout":"normal","mana_cost":"{3}","type_line":"Artifact Creature — Construct","oracle_text":"When this creature dies, you gain 2 life.","power":"2","toughness":"2"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("source death life trigger");
    let trigger = compiled.abilities[0]
        .spec
        .trigger
        .as_ref()
        .expect("source death trigger");
    assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::LifeChange,
                        ..
                    }
                )
            })
    );
}

#[test]
fn source_death_can_destroy_related_combat_objects() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000267","name":"Any Avenger","layout":"normal","mana_cost":"{W}","type_line":"Creature — Human","oracle_text":"When this creature dies, destroy all creatures blocking or blocked by it. They can't be regenerated.","power":"0","toughness":"1"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("source death relation trigger");
    let ability = &compiled.abilities[0];
    assert!(matches!(
        &ability.ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.event == crate::TriggerEventKind::ZoneChange
                && trigger.subject == crate::TriggerSubject::Source
                && matches!(effects.as_slice(), [crate::EffectSpec::DestroyRelatedObjects {
                    selector: crate::RelatedObjectSetSelector {
                        subject: crate::EffectRecipient::Source,
                        relation: crate::ObjectRelationKind::CombatOpponent,
                        filters,
                    },
                    regeneration_allowed: false,
                }] if filters.is_empty())
    ));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::Select {
            selector: vizier_rules::SelectorKind::RelatedObjectsOfObject,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::DestroyObjects,
            ..
        }
    )));
}

#[test]
fn controlled_artifact_death_payment_reuses_the_zone_trigger_contract() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000202","name":"Any Artifact Memorial","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"Whenever an artifact you control is put into a graveyard from the battlefield, you may pay {1}. If you do, you gain 2 life."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("artifact death payment trigger");

    let trigger = compiled.abilities[0]
        .spec
        .trigger
        .as_ref()
        .expect("zone trigger");
    assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
    assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
    assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert!(matches!(
        &trigger.object_filter,
        Some(crate::TargetSpecPredicate::PermanentTypes(types))
            if types == &[crate::PermanentType::Artifact]
    ));
    assert!(matches!(
        trigger.resolution_payment.as_ref(),
        Some(crate::ResolutionPaymentSpec {
            effect_on: crate::ResolutionPaymentOutcome::Paid,
            ..
        })
    ));
}

#[test]
fn attack_payment_damage_reuses_the_resolution_payment_contract() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000203","name":"Any Toll Raider","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Ogre","oracle_text":"Whenever Any Toll Raider attacks, it deals 3 damage to you unless you pay {2}.","power":"3","toughness":"2"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("attack payment trigger");

    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &compiled.abilities[0].ast
    else {
        panic!("attack payment AST")
    };
    assert_eq!(trigger.event, crate::TriggerEventKind::AttackersDeclared);
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert!(matches!(
        trigger.resolution_payment.as_ref(),
        Some(crate::ResolutionPaymentSpec {
            effect_on: crate::ResolutionPaymentOutcome::Declined,
            ..
        })
    ));
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::TriggerPlayerChange {
            effect: crate::TriggerEffect::DealDamage {
                player: crate::TriggerPlayer::AbilityController,
                amount: 3,
            },
        }]
    ));
}

#[test]
fn unblocked_attacker_life_trigger_uses_the_combat_event_axis() {
    crate::compiler_triggers::assert_unblocked_poison_contract();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000248","name":"Any Merchant","layout":"normal","mana_cost":"{U}","type_line":"Creature — Human","oracle_text":"Whenever this creature attacks and isn't blocked, you gain 2 life.","power":"0","toughness":"2"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("unblocked attacker trigger");

    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &compiled.abilities[0].ast
    else {
        panic!("unblocked attacker AST")
    };
    assert_eq!(trigger.event, crate::TriggerEventKind::AttackerUnblocked);
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::TriggerPlayerChange {
            effect: crate::TriggerEffect::GainLife {
                player: crate::TriggerPlayer::AbilityController,
                amount: 2,
            },
        }]
    ));
}

#[test]
fn spell_cast_payment_compiles_without_card_identity_dispatch() {
    super::trigger_card_tests::assert_spell_cast_may_pay_untap_target_compiles_for_each_color();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000106","name":"Any Blue Spell Observer","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"Whenever a player casts a blue spell, you may pay {2}. If you do, you gain 3 life."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("spell-cast payment trigger");

    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &compiled.abilities[0].ast
    else {
        panic!("spell-cast payment AST")
    };
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::TriggerPlayerChange {
            effect: crate::TriggerEffect::GainLife {
                player: crate::TriggerPlayer::AbilityController,
                amount: 3,
            },
        }]
    ));
    assert_eq!(trigger.event, crate::TriggerEventKind::SpellCast);
    assert_eq!(
        trigger.object_filter,
        Some(crate::TargetSpecPredicate::SpellColor(
            crate::ManaColor::Blue
        ))
    );
    let payment = trigger
        .resolution_payment
        .as_ref()
        .expect("resolution payment");
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    assert!(matches!(
        &payment.cost,
        crate::ResolutionPaymentCostSpec::Fixed(mana_cost)
            if mana_cost.symbols == [crate::ManaSymbol::Generic(2)]
    ));

    let source = r#"{"oracle_id":"98388eba-31ab-4302-be9e-ea67ea2b8c1a","name":"Leshrac's Sigil","layout":"normal","mana_cost":"{B}{B}","type_line":"Enchantment","oracle_text":"Whenever an opponent casts a green spell, you may pay {B}{B}. If you do, look at that player's hand and choose a card from it. The player discards that card.\n{B}{B}: Return this enchantment to its owner's hand.","colors":["B"]}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("chosen-discard trigger");
    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &compiled.abilities[0].ast
    else {
        panic!("chosen-discard trigger AST")
    };
    assert_eq!(trigger.event, crate::TriggerEventKind::SpellCast);
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::OpponentOfSourceController
    );
    assert_eq!(
        trigger.object_filter,
        Some(crate::TargetSpecPredicate::SpellColor(
            crate::ManaColor::Green
        ))
    );
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::Primitive(
            crate::EffectPrimitive::ChosenDiscard {
                count: crate::NumberExpr::Constant(1),
                player: crate::EffectRecipient::TriggerEventPlayer,
                chooser: crate::EffectRecipient::AbilityController,
            }
        )]
    ));
    let payment = trigger
        .resolution_payment
        .as_ref()
        .expect("chosen-discard payment");
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    assert!(matches!(
        &payment.cost,
        crate::ResolutionPaymentCostSpec::Fixed(mana_cost)
            if mana_cost.symbols == [
                crate::ManaSymbol::Kind(crate::ManaKind::Black),
                crate::ManaSymbol::Kind(crate::ManaKind::Black),
            ]
    ));
    let program = &compiled.abilities[0].program;
    assert_eq!(
        program
            .parameters
            .iter()
            .map(|parameter| parameter.value_type)
            .collect::<Vec<_>>(),
        [
            vizier_rules::ValueType::Object,
            vizier_rules::ValueType::Player
        ]
    );
    assert!(
        program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::DiscardChosen,
            ))
    );
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::Query {
            out,
            kind: vizier_rules::QueryKind::Controller,
            inputs,
        } if *out == vizier_rules::Register::new(2, vizier_rules::ValueType::Player)
            && inputs == &[vizier_rules::Register::new(0, vizier_rules::ValueType::Object)]
    )));
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::DiscardChosen,
            inputs,
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            continuation_slot: Some(0),
        } if inputs == &[
            vizier_rules::Register::new(2, vizier_rules::ValueType::Player),
            vizier_rules::Register::new(1, vizier_rules::ValueType::Player),
        ]
    )));
}

#[test]
fn spell_cast_optional_draw_compiles_without_card_identity_dispatch() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000107","name":"Any Enchantress","layout":"normal","mana_cost":"{1}{G}{G}","type_line":"Creature — Human Druid","oracle_text":"Whenever you cast an enchantment spell, you may draw a card.","power":"0","toughness":"2"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("spell-cast optional draw trigger");

    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::OptionalDraw {
                count: 1,
                recipient: crate::EffectRecipient::AbilityController,
            }])
    ));
    let trigger = compiled.abilities[0]
        .spec
        .trigger
        .as_ref()
        .expect("spell-cast trigger");
    assert_eq!(trigger.event, crate::TriggerEventKind::SpellCast);
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert_eq!(
        trigger.object_filter,
        Some(crate::TargetSpecPredicate::SpellType(
            crate::PermanentType::Enchantment
        ))
    );
    let program = &compiled.abilities[0].program;
    assert_eq!(program.kind, vizier_rules::ProgramKind::TriggerResolution);
    assert!(
        program
            .required_capabilities
            .contains(&vizier_rules::Capability::PlayerDecision)
    );
    assert!(
        program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::MayDrawCards
            ))
    );
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::MayDrawCards,
            inputs,
            continuation_slot: Some(0),
            item_bound: 1,
        } if inputs.len() == 2
    )));
    assert!(
        !program
            .operations
            .iter()
            .any(|operation| matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    );
}

#[test]
fn land_mana_damage_compiles_without_card_identity_dispatch() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000102","name":"Any Painful Mana Field","layout":"normal","mana_cost":"{2}{R}","type_line":"Enchantment","oracle_text":"Whenever a player taps a land for mana, this enchantment deals 2 damage to that player."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("land mana trigger");

    assert!(matches!(
        compiled.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::TriggerPlayerChange {
            effect: crate::TriggerEffect::DealDamage { amount: 2, .. },
        }]
    ));
    let trigger = compiled.abilities[0]
        .spec
        .trigger
        .as_ref()
        .expect("activation trigger");
    assert_eq!(trigger.event, crate::TriggerEventKind::AbilityActivated);
    assert!(matches!(
        trigger.object_filter.as_ref(),
        Some(crate::TargetSpecPredicate::PermanentTypes(types))
            if types == &[crate::PermanentType::Land]
    ));
    assert_eq!(
        compiled.abilities[0].program.parameters[0].value_type,
        vizier_rules::ValueType::Player
    );

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000010a","name":"Any Growing Aura","layout":"normal","mana_cost":"{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nWhenever enchanted land is tapped for mana, its controller adds an additional {G}."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("attached-land mana trigger");
    assert_eq!(compiled.abilities.len(), 2);
    assert!(matches!(
        compiled.abilities[1].spec.effects.as_slice(),
        [crate::EffectSpec::TriggerPlayerChange {
            effect: crate::TriggerEffect::AddMana {
                color: crate::ManaColor::Green,
                amount: 1,
                ..
            }
        }]
    ));
    let trigger = compiled.abilities[1]
        .spec
        .trigger
        .as_ref()
        .expect("activation trigger");
    assert_eq!(trigger.event, crate::TriggerEventKind::AbilityActivated);
    assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
    assert_eq!(
        compiled.abilities[1].program.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000010b","name":"Any Global Mana Field","layout":"normal","mana_cost":"{2}{R}","type_line":"Enchantment","oracle_text":"Whenever a player taps a land for mana, that player adds one mana of any type that land produced."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("produced-kind mana trigger");
    assert!(matches!(
        compiled.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::TriggerPlayerChange {
            effect: crate::TriggerEffect::AddManaOfProducedKind { amount: 1, .. },
        }]
    ));
    let trigger = compiled.abilities[0]
        .spec
        .trigger
        .as_ref()
        .expect("activation trigger");
    assert_eq!(trigger.event, crate::TriggerEventKind::AbilityActivated);
    assert_eq!(trigger.subject, crate::TriggerSubject::Any);
    assert_eq!(
        compiled.abilities[0]
            .program
            .parameters
            .iter()
            .map(|parameter| parameter.value_type)
            .collect::<Vec<_>>(),
        vec![
            vizier_rules::ValueType::Player,
            vizier_rules::ValueType::Int,
        ]
    );

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000010c","name":"Any Red Gauntlet","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"Red creatures get +1/+1.\nWhenever a Mountain is tapped for mana, its controller adds an additional {R}."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("land-subtype mana trigger");
    assert_eq!(compiled.abilities.len(), 2);
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticPowerToughness {
                power: 1,
                toughness: 1,
                ..
            }])
    ));
    assert!(matches!(
        compiled.abilities[1].spec.effects.as_slice(),
        [crate::EffectSpec::ManaProduction {
            land_type: Some(crate::BasicLandType::Mountain),
            controller: None,
            output: crate::ManaColor::Red,
            amount: Some(1),
        }]
    ));
    assert!(matches!(
        compiled.abilities[1]
            .spec
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.object_filter.as_ref()),
        Some(crate::TargetSpecPredicate::PermanentSubtype(subtype))
            if subtype == "Mountain"
    ));
}

#[test]
fn attached_land_tap_damage_compiles_without_card_identity_dispatch() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000107","name":"Any Venomous Aura","layout":"normal","mana_cost":"{1}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nWhenever enchanted land becomes tapped, this Aura deals 2 damage to that land's controller."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("tap-trigger Aura");

    assert_eq!(compiled.abilities.len(), 2);
    assert!(matches!(
        compiled.abilities[1].spec.effects.as_slice(),
        [crate::EffectSpec::TriggerPlayerChange {
            effect: crate::TriggerEffect::DealDamage { amount: 2, .. },
        }]
    ));
    let trigger = compiled.abilities[1]
        .spec
        .trigger
        .as_ref()
        .expect("permanent-tapped trigger");
    assert_eq!(trigger.event, crate::TriggerEventKind::PermanentTapped);
    assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
    assert_eq!(
        compiled.abilities[1].program.parameters[0].value_type,
        vizier_rules::ValueType::Player
    );
    assert!(compiled.abilities[1].spec.uses_attached_object());
}

#[test]
fn opponent_forest_tap_life_compiles_without_card_identity_dispatch() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000108","name":"Any Forest Lifetap","layout":"normal","mana_cost":"{U}{U}","type_line":"Enchantment","oracle_text":"Whenever a Forest an opponent controls becomes tapped, you gain 1 life."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("opponent Forest tap trigger");

    assert_eq!(compiled.abilities.len(), 1);
    assert!(matches!(
        compiled.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::TriggerPlayerChange {
            effect: crate::TriggerEffect::GainLife { amount: 1, .. },
        }]
    ));
    let trigger = compiled.abilities[0]
        .spec
        .trigger
        .as_ref()
        .expect("permanent-tapped trigger");
    assert_eq!(trigger.event, crate::TriggerEventKind::PermanentTapped);
    assert_eq!(trigger.subject, crate::TriggerSubject::Any);
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::OpponentOfSourceController
    );
    assert!(matches!(
        trigger.object_filter,
        Some(crate::TargetSpecPredicate::PermanentSubtype(ref subtype)) if subtype == "Forest"
    ));
    assert_eq!(
        compiled.abilities[0].program.parameters[0].value_type,
        vizier_rules::ValueType::Player
    );
    let island = r#"{"oracle_id":"00000000-0000-0000-0000-000000000109","name":"Any Island Thoughtleech","layout":"normal","mana_cost":"{G}{G}","type_line":"Enchantment","oracle_text":"Whenever an Island an opponent controls becomes tapped, you may gain 1 life."}"#;
    let island =
        crate::compile_oracle_fixture(island, &ruleset).expect("opponent Island tap trigger");
    assert!(matches!(
        island.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::TriggerPlayerChange {
            effect: crate::TriggerEffect::MayGainLife { amount: 1, .. },
        }]
    ));
    let trigger = island.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::PermanentTapped);
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::OpponentOfSourceController
    );
    assert!(matches!(
        trigger.object_filter,
        Some(crate::TargetSpecPredicate::PermanentSubtype(ref subtype)) if subtype == "Island"
    ));
    assert!(
        island.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::OptionalLifeGain,
                        continuation_slot: Some(0),
                        item_bound: 1,
                        ..
                    }
                )
            })
    );
}

#[test]
fn permanent_tap_or_nontap_activation_triggers_share_typed_axes() {
    let ruleset = default_ruleset().expect("ruleset");
    let sources = [
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000245","name":"Generic Possession","layout":"normal","mana_cost":"{2}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant artifact\nWhenever enchanted artifact becomes tapped or a player activates an ability of enchanted artifact without {T} in its activation cost, this Aura deals 2 damage to that artifact's controller."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000246","name":"Generic Haunting","layout":"normal","mana_cost":"{3}{B}","type_line":"Enchantment","oracle_text":"Whenever an artifact becomes tapped or a player activates an artifact's ability without {T} in its activation cost, this enchantment deals 1 damage to that artifact's controller."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000247","name":"Generic Powerleech","layout":"normal","mana_cost":"{G}{G}","type_line":"Enchantment","oracle_text":"Whenever an artifact an opponent controls becomes tapped or an opponent activates an artifact's ability without {T} in its activation cost, you gain 1 life."}"#,
    ];
    let compiled = sources.map(|source| {
        crate::compile_oracle_fixture(source, &ruleset).expect("artifact interaction trigger")
    });

    for card in &compiled {
        let trigger = card
            .abilities
            .last()
            .unwrap()
            .spec
            .trigger
            .as_ref()
            .unwrap();
        assert_eq!(trigger.event, crate::TriggerEventKind::PermanentTapped);
        assert_eq!(
            trigger.additional_events,
            [crate::TriggerEventKind::AbilityActivated]
        );
        assert_eq!(
            trigger.activation_cost_filter,
            crate::TriggerActivationCostFilter::DoesNotTapSource
        );
        assert!(matches!(
            trigger.object_filter,
            Some(crate::TargetSpecPredicate::PermanentTypes(ref types))
                if types == &[crate::PermanentType::Artifact]
        ));
    }
    assert_eq!(
        compiled[0]
            .abilities
            .last()
            .unwrap()
            .spec
            .trigger
            .as_ref()
            .unwrap()
            .subject,
        crate::TriggerSubject::AttachedObject
    );
    assert_eq!(
        compiled[2]
            .abilities
            .last()
            .unwrap()
            .spec
            .trigger
            .as_ref()
            .unwrap()
            .controller_scope,
        crate::TriggerControllerScope::OpponentOfSourceController
    );
    let wind = r#"{"oracle_id":"00000000-0000-0000-0000-000000000110","name":"Any Wind Counter Enchantment","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"Enchantment","oracle_text":"Whenever a permanent becomes tapped, put a wind counter on it.","keywords":[]}"#;
    let wind = crate::compile_oracle_fixture(wind, &ruleset).expect("wind counter trigger");
    let trigger = wind.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::PermanentTapped);
    assert_eq!(trigger.subject, crate::TriggerSubject::Any);
    assert!(trigger.object_filter.is_none());
    assert!(matches!(
        wind.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::TriggerPlayerChange {
            effect: crate::TriggerEffect::PutCounterOnSubject {
                counter: crate::CounterKind::Wind,
                amount: 1,
            },
        }]
    ));
    assert!(
        wind.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::CounterChange,
                        inputs,
                    } if inputs.len() == 3
                )
            })
    );
}

#[test]
fn paralyze_clauses_compile_without_card_identity_dispatch() {
    paralyze_tests::paralyze_clauses_compile_without_card_identity_dispatch();
}

#[test]
fn variable_upkeep_payment_compiles_without_card_identity_dispatch() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000096","name":"Any Leaking Aura","layout":"normal","mana_cost":"{1}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAt the beginning of the upkeep of enchanted creature's controller, that player may pay any amount of mana. This Aura deals 2 damage to that player. Prevent X of that damage, where X is the amount of mana that player paid this way."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("variable-payment Aura");
    #[cfg(feature = "oracle-grammar")]
    {
        let typed = crate::OracleGrammarCompiler::load()
            .expect("pinned grammar")
            .compile_json_line(source, &ruleset)
            .expect("typed variable-payment Aura");
        assert_eq!(typed.abilities.len(), compiled.abilities.len());
        assert_eq!(typed.abilities[1].spec, compiled.abilities[1].spec);
        assert_eq!(typed.abilities[1].program, compiled.abilities[1].program);
        assert_eq!(
            typed.abilities[1].payment_alternate_program,
            compiled.abilities[1].payment_alternate_program,
        );
    }

    assert_eq!(compiled.abilities.len(), 2);
    assert!(matches!(
        &compiled.abilities[1].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::UpkeepAttachedControllerDamagePreventedByPayment {
                amount: 2,
            }])
    ));
    let payment = compiled.abilities[1]
        .spec
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.resolution_payment.as_ref())
        .expect("resolution payment");
    assert!(matches!(
        payment.cost,
        crate::ability_spec::ResolutionPaymentCostSpec::AnyAmount
    ));
    assert_eq!(
        payment.alternate_effects,
        vec![EffectSpec::UpkeepAttachedControllerDamage { amount: 2 }]
    );
    assert_eq!(
        compiled.abilities[1].payment_alternate_program,
        Some(crate::compiler_effects::player_effect_trigger(
            2,
            false,
            vizier_rules::ProposalKind::Damage
        ))
    );
    assert_eq!(
        compiled.abilities[1]
            .program
            .parameters
            .iter()
            .map(|parameter| parameter.value_type)
            .collect::<Vec<_>>(),
        vec![
            vizier_rules::ValueType::Player,
            vizier_rules::ValueType::Int
        ]
    );
    assert!(
        compiled.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::CheckedSubtractFloorZero { .. }
                )
            })
    );

    let creature_source = source.replace("enchantment", "creature");
    let creature = crate::compile_oracle_fixture(&creature_source, &ruleset)
        .expect("variable-payment creature Aura");
    assert!(matches!(
        &creature.abilities[1].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::UpkeepAttachedControllerDamagePreventedByPayment {
                amount: 2,
            }])
    ));
}

include!("compiler_trigger_upkeep_damage_tests.rs");

include!("compiler_trigger_dynamic_upkeep_tests.rs");

#[test]
fn printed_gleaming_geardrake_keeps_investigate_and_artifact_sacrifice_trigger() {
    let source = serde_json::json!({
        "oracle_id": "af294df7-f8a0-4d52-88cb-086678463970",
        "name": "Gleaming Geardrake", "layout": "normal", "mana_cost": "{U}{R}",
        "type_line": "Artifact Creature — Drake", "power": "1", "toughness": "1",
        "oracle_text": "Flying\nWhen this creature enters, investigate. (Create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")\nWhenever you sacrifice an artifact, put a +1/+1 counter on this creature.",
        "keywords": ["Flying", "Investigate"]
    }).to_string();
    let rules = default_ruleset().unwrap();
    let card = crate::compile_oracle_fixture(&source, &rules).expect("complete printed card");
    assert!(
        card.abilities
            .iter()
            .any(|a| a.syntax_form == "trigger.source_enters_investigate")
    );
    let trigger = card
        .abilities
        .iter()
        .find(|a| a.syntax_form == "trigger.controller_sacrifice_source_counter")
        .expect("artifact sacrifice trigger");
    let crate::AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &trigger.ast
    else {
        panic!("triggered ability")
    };
    assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
    assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
    assert_eq!(trigger.to_zone, None);
    assert_eq!(
        trigger.zone_change_reason,
        crate::ZoneChangeReasonFilter::Sacrifice
    );
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert_eq!(trigger.subject, crate::TriggerSubject::Any);
    assert_eq!(
        trigger.object_filter,
        Some(crate::TargetSpecPredicate::PermanentTypes(vec![
            crate::PermanentType::Artifact
        ]))
    );
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::Primitive(
            crate::EffectPrimitive::ChangeObjectCounters {
                counter: Some(crate::CounterKind::PlusOnePlusOne),
                amount: crate::CounterChangeAmount::Fixed(1),
                recipient: crate::EffectRecipient::Source,
                optional: false,
            }
        )]
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("catalog admission");
    assert!(
        !catalog.faces[0].keywords.is_empty(),
        "printed flying keyword"
    );
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::Standard)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    let renamed = source
        .replace("Gleaming Geardrake", "Generic Artifact Observer")
        .replace(
            "af294df7-f8a0-4d52-88cb-086678463970",
            "00000000-0000-4000-8000-000000000944",
        );
    crate::compile_oracle_fixture(&renamed, &rules).expect("independent of card identity");
}

#[test]
fn printed_marionette_master_fabricates_and_observes_controlled_artifact_death() {
    let source = serde_json::json!({
        "oracle_id": "dabbf796-3b88-499e-8839-06fa36fe01ac",
        "name": "Marionette Master", "layout": "normal", "mana_cost": "{4}{B}{B}",
        "type_line": "Creature — Human Artificer", "power": "1", "toughness": "3",
        "oracle_text": "Fabricate 3 (When this creature enters, put three +1/+1 counters on it or create three 1/1 colorless Servo artifact creature tokens.)\nWhenever an artifact you control is put into a graveyard from the battlefield, target opponent loses life equal to this creature's power.",
        "keywords": ["Fabricate"]
    }).to_string();
    let rules = default_ruleset().unwrap();
    let card = crate::compile_oracle_fixture(&source, &rules).expect("complete printed card");
    assert!(card.abilities.iter().any(|ability| matches!(ability.spec.effects.as_slice(),
        [EffectSpec::Fabricate { amount: 3, token }]
            if token.permanent_types == [crate::PermanentType::Artifact, crate::PermanentType::Creature]
                && token.subtypes == ["Servo"] && token.power == 1 && token.toughness == 1
    )));
    let trigger = card
        .abilities
        .iter()
        .find(|a| {
            a.syntax_form == "trigger.controlled_permanent_death_target_life_loss_source_power"
        })
        .expect("artifact death trigger");
    let AbilityAst::TriggeredEffects {
        trigger: condition,
        targets,
        effects,
        ..
    } = &trigger.ast
    else {
        panic!("triggered ability")
    };
    assert_eq!(condition.event, crate::TriggerEventKind::ZoneChange);
    assert_eq!(condition.from_zone, Some(crate::AbilityZone::Battlefield));
    assert_eq!(condition.to_zone, Some(crate::AbilityZone::Graveyard));
    assert_eq!(
        condition.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert_eq!(condition.subject, crate::TriggerSubject::Any);
    assert_eq!(
        condition.object_filter,
        Some(crate::TargetSpecPredicate::PermanentTypes(vec![
            crate::PermanentType::Artifact
        ]))
    );
    assert!(
        matches!(targets.as_slice(), [target] if target.predicate == crate::TargetSpecPredicate::OpponentPlayer)
    );
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::LoseLife {
            amount: NumberExpr::Variable(NumberVariable::Star),
            recipient: crate::EffectRecipient::Target
        }]
    ));
    assert!(trigger.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::Query {
            kind: vizier_rules::QueryKind::ObjectPower,
            ..
        }
    )));
    assert!(trigger.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::CheckedSubtractFloorZero { .. }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("catalog admission");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::Standard)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    let renamed = source
        .replace("Marionette Master", "Generic Artifact Observer")
        .replace(
            "dabbf796-3b88-499e-8839-06fa36fe01ac",
            "00000000-0000-4000-8000-000000000945",
        );
    crate::compile_oracle_fixture(&renamed, &rules).expect("independent of source identity");
}
