use super::{AbilityAst, EffectSpec, default_ruleset};

#[test]
fn permanent_selection_filters_round_trip_hash_and_reject_unbound_references() {
    use crate::{ResolutionObjectDefinition, ResolutionPaymentCost, TriggerPlayer};
    let source = include_str!("../../../fixtures/cards/permanent-selection.jsonl");
    let ruleset = default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(source, &ruleset).expect("selection source");
    let evidence = crate::draft_evidence(&[card]).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("pack");
    assert_eq!(crate::encode_cardpack(&pack).expect("round trip"), bytes);
    for (controller, creator, valid) in [
        (None, None, true),
        (Some(TriggerPlayer::AbilityController), None, true),
        (None, Some(ResolutionObjectDefinition::Source), true),
        (
            None,
            Some(ResolutionObjectDefinition::TargetGroup(0)),
            false,
        ),
        (
            None,
            Some(ResolutionObjectDefinition::TargetGroup(1)),
            false,
        ),
        (Some(TriggerPlayer::SubjectController), None, false),
    ] {
        let mut changed = pack.catalog.clone();
        let payment = changed.abilities[0]
            .resolution_payment
            .as_mut()
            .expect("payment");
        let ResolutionPaymentCost::PerSelectedPermanent { selection, .. } = &mut payment.cost
        else {
            panic!("selection cost");
        };
        selection.controller = controller;
        selection.creator = creator;
        assert_ne!(changed.canonical_hash(), pack.catalog.canonical_hash());
        assert_eq!(
            crate::validate::catalog_ability_shapes(&changed).is_ok(),
            valid
        );
        if valid {
            let report = crate::RulesTextRenderer::new(&changed, crate::ReminderPolicy::None)
                .render_card(changed.cards[0].id);
            assert!(
                !report.is_complete(),
                "legacy rendering must not erase new filters"
            );
        }
    }

    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000104","name":"Any Island Leviathan","layout":"normal","mana_cost":"{5}{U}{U}{U}{U}","type_line":"Creature — Leviathan","oracle_text":"Trample\nThis creature enters tapped and doesn't untap during your untap step.\nAt the beginning of your upkeep, you may sacrifice two Islands. If you do, untap this creature.\nThis creature can't attack unless you sacrifice two Islands.","power":"10","toughness":"10","keywords":["Trample"]}"#;
    let card = crate::compile_oracle_fixture(source, &ruleset).expect("subtype-filtered sacrifice");
    let evidence = crate::draft_evidence(&[card]).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("round-trip artifact");
    assert!(pack.catalog.registries.subtypes.id_for("Island").is_some());
}

#[test]
fn upkeep_payments_and_damage_results_compile_as_typed_composition() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000100","name":"Any Mana Vault","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"This artifact doesn't untap during your untap step.\nAt the beginning of your upkeep, you may pay {4}. If you do, untap this artifact.\nAt the beginning of your draw step, if this artifact is tapped, it deals 1 damage to you.\n{T}: Add {C}{C}{C}."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("Mana Vault clauses");

    assert_eq!(compiled.abilities.len(), 4);
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticUntapRestriction(_)])
    ));
    assert!(matches!(
        &compiled.abilities[1].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::SetTapped {
                tapped: false,
                recipient: crate::EffectRecipient::Source,
            }])
    ));
    let payment_trigger = compiled.abilities[1]
        .spec
        .trigger
        .as_ref()
        .expect("upkeep payment trigger");
    assert_eq!(
        payment_trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert_eq!(
        payment_trigger
            .resolution_payment
            .as_ref()
            .expect("fixed payment")
            .effect_on,
        crate::ResolutionPaymentOutcome::Paid
    );
    assert!(matches!(
        compiled.abilities[1].program.operations.first(),
        Some(vizier_rules::Operation::ValidateTarget { target_spec, .. })
            if *target_spec == vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC
    ));
    assert!(matches!(
        &compiled.abilities[2].ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.step == Some(crate::TriggerStep::Draw)
                && trigger.controller_scope == crate::TriggerControllerScope::SourceController
                && trigger.source_tap_condition == crate::SourceTapCondition::Tapped
                && matches!(effects.as_slice(), [crate::EffectSpec::TriggerPlayerChange {
                    effect: crate::TriggerEffect::DealDamage {
                player: crate::TriggerPlayer::AbilityController,
                amount: 1,
            }}])
    ));
    assert!(matches!(
        &compiled.abilities[3].ast,
        AbilityAst::ActivatedEffects { activation, effects, .. }
            if activation.taps_source
                && matches!(effects.as_slice(), [crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
                    choices,
                    recipient: crate::ResourceRecipient::ActivatingPlayer,
                    stored_kind: None,
                    dynamic_count: None,
                    validation: false,
                })] if choices == &[vec![crate::ManaColor::Colorless; 3]])
    ));

    let creature = r#"{"oracle_id":"00000000-0000-0000-0000-000000000101","name":"Any Resting Creature","layout":"normal","mana_cost":"{1}","type_line":"Artifact Creature — Construct","oracle_text":"This creature doesn't untap during your untap step.\nAt the beginning of your upkeep, you may pay {1}. If you do, untap this creature.","power":"1","toughness":"1"}"#;
    let compiled =
        crate::compile_oracle_fixture(creature, &ruleset).expect("creature untap clauses");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticUntapRestriction(_)])
    ));
    assert!(matches!(
        &compiled.abilities[1].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::SetTapped {
                tapped: false,
                recipient: crate::EffectRecipient::Source,
            }])
    ));

    let magnetic = r#"{"oracle_id":"00000000-0000-0000-0000-000000000102","name":"Any Magnetic Mountain","layout":"normal","mana_cost":"{1}{R}{R}","type_line":"Enchantment","oracle_text":"Blue creatures don't untap during their controllers' untap steps.\nAt the beginning of each player's upkeep, that player may choose any number of tapped blue creatures they control and pay {4} for each creature chosen this way. If the player does, untap those creatures."}"#;
    let compiled =
        crate::compile_oracle_fixture(magnetic, &ruleset).expect("selection payment clauses");
    assert_eq!(compiled.abilities.len(), 2);
    let payment = compiled.abilities[1]
        .spec
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.resolution_payment.as_ref())
        .expect("per-selected payment");
    assert!(matches!(
        &payment.cost,
        crate::ability_spec::ResolutionPaymentCostSpec::PerSelectedPermanent {
            selection: crate::ability_spec::ResolutionPermanentSelectionSpec {
                permanent_types,
                required_subtypes: _,
                color: Some(crate::ManaColor::Blue),
                tapped: Some(true),
                excluded_keywords,
                controller: Some(crate::TriggerPlayer::ActivePlayer),
                creator: None,
            },
            ..
        } if permanent_types == &[crate::PermanentType::Creature]
            && excluded_keywords.is_empty()
    ));
    assert!(
        compiled.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::ForEach { operations, .. }
                    if operations.iter().any(|operation| matches!(
                        operation,
                        vizier_rules::Operation::ApplyAction {
                            kind: vizier_rules::ActionKind::SetObjectTapped,
                            ..
                        }
                    ))
            ))
    );
    mudslide_selection_and_untap_restriction_preserve_without_flying();
}

fn mudslide_selection_and_untap_restriction_preserve_without_flying() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000103","name":"Any Mudslide","layout":"normal","mana_cost":"{2}{R}","type_line":"Enchantment","oracle_text":"Creatures without flying don't untap during their controllers' untap steps.\nAt the beginning of each player's upkeep, that player may choose any number of tapped creatures without flying they control and pay {2} for each creature chosen this way. If the player does, untap those creatures."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("Mudslide clauses");

    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::StaticEffects { effects, .. }
            if effects == &[EffectSpec::StaticUntapRestriction(
                crate::UntapRestrictionSubject::CreatureWithoutKeyword {
                    keyword: crate::GrantedKeyword::Flying,
                }
            )]
    ));
    let payment = compiled.abilities[1]
        .spec
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.resolution_payment.as_ref())
        .expect("per-selected payment");
    assert!(matches!(
        &payment.cost,
        crate::ability_spec::ResolutionPaymentCostSpec::PerSelectedPermanent {
            selection: crate::ability_spec::ResolutionPermanentSelectionSpec {
                permanent_types,
                required_subtypes: _,
                color: None,
                tapped: Some(true),
                excluded_keywords,
                controller: Some(crate::TriggerPlayer::ActivePlayer),
                creator: None,
            },
            ..
        } if permanent_types == &[crate::PermanentType::Creature]
            && excluded_keywords == &[crate::GrantedKeyword::Flying]
    ));
}

#[test]
fn nonsacrificed_artifact_payment_draw_reuses_the_zone_trigger_contract() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000204","name":"Any Salvage Miter","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"Whenever an artifact you control is put into a graveyard from the battlefield, if it wasn't sacrificed, you may pay {3}. If you do, draw a card."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("nonsacrifice payment trigger");
    let ability = &compiled.abilities[0];
    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &ability.ast
    else {
        panic!("zone-change trigger AST")
    };
    assert_eq!(
        trigger.zone_change_reason,
        crate::ZoneChangeReasonFilter::NotSacrifice
    );
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::TriggerPlayerDraw {
            player: crate::TriggerPlayer::AbilityController,
            count: 1,
        }]
    ));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Draw,
            ..
        }
    )));

    let remora = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000701","name":"Generic Mystic Remora","layout":"normal","mana_cost":"{U}","type_line":"Enchantment","oracle_text":"Whenever an opponent casts a noncreature spell, you may draw a card unless that player pays {4}."}"#,
        &ruleset,
    )
    .expect("noncreature spell payment trigger");
    let remora_trigger = remora.abilities[0].spec.trigger.as_ref().expect("trigger");
    assert_eq!(
        remora_trigger.object_filter,
        Some(crate::TargetSpecPredicate::SpellNoncreature)
    );
    let remora_payment = remora_trigger.resolution_payment.as_ref().expect("payment");
    assert_eq!(
        remora_payment.payer,
        crate::TriggerPlayer::SubjectController
    );
    assert_eq!(
        remora_payment.effect_on,
        crate::ResolutionPaymentOutcome::Declined
    );
    assert!(matches!(
        &remora.abilities[0].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::OptionalDraw {
                count: 1,
                recipient: crate::EffectRecipient::AbilityController,
            }])
    ));
    let chasm = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000702","name":"Generic Chasm","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"Cumulative upkeep—Pay 2 life.\nWhen this land enters, sacrifice a land.\nCreatures you control can't attack.\nPrevent all damage that would be dealt to you."}"#,
        &ruleset,
    )
    .expect("Glacial Chasm clauses");
    let chasm_trigger = chasm
        .abilities
        .iter()
        .filter_map(|ability| ability.spec.trigger.as_ref())
        .find(|trigger| trigger.to_zone == Some(crate::AbilityZone::Battlefield))
        .expect("land entry trigger");
    assert_eq!(
        chasm_trigger.object_filter,
        Some(crate::TargetSpecPredicate::PermanentTypes(vec![
            crate::PermanentType::Land,
        ]))
    );
    assert_eq!(
        chasm_trigger
            .resolution_sacrifice
            .as_ref()
            .expect("sacrifice")
            .effect_on,
        crate::ResolutionSacrificeOutcome::Always
    );
    assert!(chasm.abilities.iter().any(|ability| matches!(
        &ability.ast,
        AbilityAst::TriggeredEffects { trigger, .. }
            if matches!(
                trigger.resolution_payment.as_ref().map(|payment| &payment.cost),
                Some(crate::ability_spec::ResolutionPaymentCostSpec::PerSourceCounterLife {
                    amount: 2,
                    counter: crate::CounterKind::Age,
                })
            )
    )));
    assert!(chasm.abilities.iter().any(|ability| matches!(
        &ability.ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticSelectedPermanentEffects {
                selector,
                effects,
            }] if selector.controller == crate::StaticControllerScope::SourceController
                && effects == &[crate::StaticPermanentEffect::RestrictAttacking])
    )));
    assert!(chasm.abilities.iter().any(|ability| matches!(
        &ability.ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticDamageInterception {
                source: crate::StaticDamageSource::Any,
                recipient: crate::StaticDamageRecipient::Controller,
                condition: crate::StaticDamageCondition::Always,
                outcome: crate::StaticDamageOutcome::Prevent,
            }])
    )));
    let storm = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000703","name":"Generic Energy Storm","layout":"normal","mana_cost":"{1}{W}","type_line":"Enchantment","oracle_text":"Cumulative upkeep {1}\nPrevent all damage that would be dealt by instant and sorcery spells.\nCreatures with flying don't untap during their controllers' untap steps."}"#,
        &ruleset,
    )
    .expect("Energy Storm clauses");
    assert!(storm.abilities.iter().any(|ability| matches!(
        &ability.ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::StaticDamageInterception {
                source: crate::StaticDamageSource::CardTypes(card_types),
                recipient: crate::StaticDamageRecipient::All,
                condition: crate::StaticDamageCondition::Always,
                outcome: crate::StaticDamageOutcome::Prevent,
            }] if card_types == &[
                crate::StaticDamageCardType::Instant,
                crate::StaticDamageCardType::Sorcery,
            ])
    )));
    assert!(storm.abilities.iter().any(|ability| matches!(
        &ability.ast,
        AbilityAst::StaticEffects { effects, .. }
            if effects == &[EffectSpec::StaticUntapRestriction(
                crate::UntapRestrictionSubject::PermanentTypeAndKeyword {
                    permanent_type: crate::PermanentType::Creature,
                    keyword: crate::GrantedKeyword::Flying,
                }
            )]
    )));
}
