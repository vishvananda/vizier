use vizier_rules::{
    ActionKind, Capability, IntegerDivisionRounding, Operation, ProposalKind, QueryKind,
};

use crate::{
    AbilityAst, ActivationAuthority, EffectSpec, ManaColor, NumberExpr, NumberVariable,
    compile_oracle_fixture, default_ruleset,
};

#[test]
fn static_damage_clauses_compile_to_one_identity_independent_contract() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000260","name":"Generic Damage Ward","layout":"normal","mana_cost":"{2}","type_line":"Creature — Human","oracle_text":"Prevent all damage that would be dealt to this creature by artifact sources.\nAs long as this creature is untapped, all damage that would be dealt to you by artifacts is dealt to this creature instead.","power":"1","toughness":"4","keywords":[]}"#;
    let compiled = compile_oracle_fixture(source, &ruleset).expect("static damage restrictions");

    assert_eq!(compiled.abilities.len(), 2);
    let restrictions = compiled
        .abilities
        .iter()
        .map(|ability| crate::decode_static_restriction(&ability.program))
        .collect::<Result<Vec<_>, _>>()
        .expect("typed restrictions");
    assert_eq!(
        restrictions,
        vec![
            crate::StaticRestriction::DamageInterception {
                source: crate::StaticDamageSource::PermanentTypes(vec![
                    crate::PermanentType::Artifact,
                ]),
                recipient: crate::StaticDamageRecipient::Source,
                condition: crate::StaticDamageCondition::Always,
                outcome: crate::StaticDamageOutcome::Prevent,
            },
            crate::StaticRestriction::DamageInterception {
                source: crate::StaticDamageSource::PermanentTypes(vec![
                    crate::PermanentType::Artifact,
                ]),
                recipient: crate::StaticDamageRecipient::Controller,
                condition: crate::StaticDamageCondition::SourceUntapped,
                outcome: crate::StaticDamageOutcome::RedirectToSource,
            },
        ]
    );
}

#[test]
fn attacking_band_and_subtype_damage_clause_retains_both_scopes() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000261","name":"Generic Caravan","layout":"normal","mana_cost":"{W}","type_line":"Creature — Camel","oracle_text":"As long as this creature is attacking, prevent all damage Deserts would deal to this creature and to creatures banded with this creature.","power":"0","toughness":"1","keywords":[]}"#;
    let compiled = compile_oracle_fixture(source, &default_ruleset().expect("ruleset"))
        .expect("attacking-band prevention");
    assert_eq!(
        crate::decode_static_restriction(&compiled.abilities[0].program),
        Ok(crate::StaticRestriction::DamageInterception {
            source: crate::StaticDamageSource::Subtype("Desert".to_owned()),
            recipient: crate::StaticDamageRecipient::SourceAndCreaturesBandedWithSource,
            condition: crate::StaticDamageCondition::SourceAttacking,
            outcome: crate::StaticDamageOutcome::Prevent,
        })
    );
    assert_fem_band_cards_compile_from_oracle_text();
}

fn assert_fem_band_cards_compile_from_oracle_text() {
    let ruleset = default_ruleset().expect("ruleset");
    let infantry = compile_oracle_fixture(
        r#"{"oracle_id":"9eb274f3-ef55-4545-81b4-29454a48f075","name":"Icatian Infantry","layout":"normal","mana_cost":"{W}{W}","type_line":"Creature — Human Soldier","oracle_text":"{1}: This creature gains first strike until end of turn.\n{1}: This creature gains banding until end of turn.","power":"1","toughness":"1"}"#,
        &ruleset,
    )
    .expect("Icatian Infantry");
    for keyword in [
        crate::GrantedKeyword::FirstStrike,
        crate::GrantedKeyword::Banding,
    ] {
        assert!(infantry.abilities.iter().any(|ability| {
            ability.spec.activation.is_some()
                && ability.spec.duration == Some(crate::EffectDuration::UntilEndOfTurn)
                && matches!(
                    ability.spec.effects.as_slice(),
                    [EffectSpec::GrantKeyword {
                        keyword: actual,
                        recipient: crate::EffectRecipient::Source,
                    }] if *actual == keyword
                )
        }));
    }

    let skirmishers = compile_oracle_fixture(
        r#"{"oracle_id":"8ddbe82b-7fc9-4b2c-85de-dc747adbb3ca","name":"Icatian Skirmishers","layout":"normal","mana_cost":"{3}{W}","type_line":"Creature — Human Soldier","oracle_text":"First strike; banding (Any creatures with banding, and up to one without, can attack in a band. Bands are blocked as a group. If any creatures with banding you control are blocking or being blocked by a creature, you divide that creature's combat damage, not its controller, among any of the creatures it's being blocked by or is blocking.)\nWhenever this creature attacks, all creatures banded with it gain first strike until end of turn.","keywords":["First strike","Banding"],"power":"1","toughness":"1"}"#,
        &ruleset,
    )
    .expect("Icatian Skirmishers");
    let ability = skirmishers
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::RelatedObjectsGainKeyword {
                    keyword: crate::GrantedKeyword::FirstStrike,
                    selector: crate::RelatedObjectSetSelector {
                        subject: crate::EffectRecipient::Source,
                        relation: crate::ObjectRelationKind::CombatBandmate,
                        filters,
                    },
                }] if filters.is_empty()
            )
        })
        .expect("bandmate trigger");
    assert_eq!(
        ability.spec.trigger.as_ref().map(|trigger| trigger.event),
        Some(crate::TriggerEventKind::AttackersDeclared)
    );
    assert_eq!(
        ability.spec.duration,
        Some(crate::EffectDuration::UntilEndOfTurn)
    );
}

#[test]
fn guardian_angel_compiles_chosen_x_shield_and_repeatable_payment_permission() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000142","name":"Guardian Angel","layout":"normal","mana_cost":"{X}{W}","type_line":"Instant","oracle_text":"Prevent the next X damage that would be dealt to any target this turn. Until end of turn, you may pay {1} any time you could cast an instant. If you do, prevent the next 1 damage that would be dealt to that permanent or player this turn."}"#,
        &ruleset,
    )
    .expect("Guardian Angel");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::SpellEffects(spell)
            if matches!(spell.effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                amount: crate::DamagePreventionAmount::Next(NumberExpr::Variable(NumberVariable::ChosenX)),
                rider: crate::DamagePreventionRider::RepeatablePayment(
                    crate::PreventionPaymentSpec { amount: 1, .. }
                ),
                ..
            })])
    ));
    let native = compiled.abilities[0]
        .program
        .operations
        .iter()
        .filter_map(|operation| match operation {
            Operation::NativeCall { operation_id, .. } => Some(*operation_id),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(native.is_empty());
    let actions = compiled.abilities[0]
        .program
        .operations
        .iter()
        .filter(|operation| matches!(operation, Operation::ApplyAction { .. }))
        .collect::<Vec<_>>();
    assert!(matches!(actions.as_slice(), [Operation::ApplyAction {
        kind: ActionKind::CreatePreventionShield,
        inputs,
        ..
    }] if inputs.len() == 4 && inputs[1].value_type == vizier_rules::ValueType::Int));
}

#[test]
fn activated_controller_prevention_compiles_without_a_target_or_card_identity() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000151","name":"Any Conservator","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{3}, {T}: Prevent the next 2 damage that would be dealt to you this turn."}"#,
        &ruleset,
    )
    .expect("activated controller prevention");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { activation, effects, .. }
            if activation.taps_source && matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                amount: crate::DamagePreventionAmount::Next(NumberExpr::Constant(2)),
                subject: crate::DamagePreventionSubject::Recipient(
                    crate::EffectRecipient::AbilityController
                ),
                ..
            })])
    ));
    assert!(compiled.abilities[0].spec.targets.is_empty());
    assert!(matches!(
        compiled.abilities[0].program.parameters.as_slice(),
        [parameter] if parameter.value_type == vizier_rules::ValueType::Player
    ));
    assert!(compiled.abilities[0].program.operations.iter().any(
        |operation| matches!(operation, Operation::AsTarget { input, .. }
                if input.value_type == vizier_rules::ValueType::Player)
    ));
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreatePreventionShield,
                    ..
                }
            ))
    );
}

#[test]
fn activated_targeted_prevention_reuses_the_any_target_shield() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000155","name":"Any Targeted Healer","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Human Cleric","oracle_text":"{T}: Prevent the next 1 damage that would be dealt to any target this turn.","power":"1","toughness":"1"}"#,
        &ruleset,
    )
    .expect("activated targeted prevention");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { activation, effects, .. }
            if activation.taps_source && matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                amount: crate::DamagePreventionAmount::Next(NumberExpr::Constant(1)),
                subject: crate::DamagePreventionSubject::Recipient(
                    crate::EffectRecipient::Target
                ),
                ..
            })])
    ));
    assert_eq!(compiled.abilities[0].spec.targets.len(), 1);
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreatePreventionShield,
                    ..
                }
            ))
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, Operation::AsTarget { .. }))
    );
}

#[test]
fn fixed_prevention_recipient_phrases_compose_target_filters() {
    let ruleset = default_ruleset().expect("ruleset");
    let creature = compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000156","name":"Any Oasis","layout":"normal","type_line":"Land","oracle_text":"{T}: Prevent the next 1 damage that would be dealt to target creature this turn."}"#,
        &ruleset,
    )
    .expect("creature prevention");
    assert!(matches!(
        creature.abilities[0].spec.targets.as_slice(),
        [crate::TargetSpec {
            predicate: crate::TargetSpecPredicate::PermanentTypes(types),
            ..
        }] if types == &[crate::PermanentType::Creature]
    ));

    let artifact_creature = compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000157","name":"Any Smith","layout":"normal","mana_cost":"{2}{W}","type_line":"Creature — Artificer","oracle_text":"{T}: Prevent the next 2 damage that would be dealt to target artifact creature this turn.","power":"1","toughness":"1","colors":["W"]}"#,
        &ruleset,
    )
    .expect("artifact creature prevention");
    assert!(matches!(
        artifact_creature.abilities[0].spec.targets.as_slice(),
        [crate::TargetSpec {
            predicate: crate::TargetSpecPredicate::PermanentCharacteristics {
                required_types,
                ..
            },
            ..
        }] if required_types == &[crate::PermanentType::Artifact, crate::PermanentType::Creature]
    ));
}

#[test]
fn chosen_source_prevention_compiles_by_color_without_card_identity() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000160","name":"Generic Blue Ward","layout":"normal","mana_cost":"{1}{W}","type_line":"Enchantment","oracle_text":"{1}: The next time a blue source of your choice would deal damage to you this turn, prevent that damage."}"#,
        &ruleset,
    )
    .expect("chosen-source prevention");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { activation, effects, .. }
            if !activation.taps_source && matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                amount: crate::DamagePreventionAmount::All,
                subject: crate::DamagePreventionSubject::Recipient(
                    crate::EffectRecipient::AbilityController
                ),
                source: crate::DamageSourceSpec::Chosen {
                    color: Some(ManaColor::Blue),
                },
                kind: crate::PreventedDamageKind::Any,
                rider: crate::DamagePreventionRider::None,
            })])
    ));
    assert!(compiled.abilities[0].spec.targets.is_empty());
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateChosenSourceDamagePrevention,
                    inputs,
                    continuation_slot: Some(0),
                    ..
                } if inputs.len() == 3
            ))
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
    );

    let multicolor = compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000161","name":"Generic Black Red Ward","layout":"normal","mana_cost":"{3}{W}","type_line":"Enchantment","oracle_text":"{1}{W}: The next time a black or red source of your choice would deal damage to you this turn, prevent that damage."}"#,
        &ruleset,
    )
    .expect("black-or-red chosen-source prevention");
    assert!(matches!(
        &multicolor.abilities[0].ast,
        AbilityAst::ActivatedEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                source: crate::DamageSourceSpec::ChosenColors(mask),
                ..
            })] if *mask == ManaColor::Black.runtime_bit() | ManaColor::Red.runtime_bit())
    ));
    assert!(
        multicolor.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::ConstInt { value: 12, .. }))
    );
}

#[test]
fn chosen_source_prevention_compiles_by_permanent_type_without_card_identity() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000324","name":"Generic Artifact Circle","layout":"normal","mana_cost":"{1}{W}","type_line":"Enchantment","oracle_text":"{1}: The next time an artifact source of your choice would deal damage to you this turn, prevent that damage."}"#,
        &ruleset,
    )
    .expect("permanent-type chosen-source prevention");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                amount: crate::DamagePreventionAmount::All,
                subject: crate::DamagePreventionSubject::Recipient(
                    crate::EffectRecipient::AbilityController
                ),
                source: crate::DamageSourceSpec::ChosenPermanentType(
                    crate::PermanentType::Artifact
                ),
                kind: crate::PreventedDamageKind::Any,
                rider: crate::DamagePreventionRider::None,
            })])
    ));
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::CreateChosenSourceDamagePrevention,
                        inputs,
                        ..
                    } if inputs.len() == 3
                )
            })
    );
}

#[test]
fn jade_monolith_compiles_as_targeted_chosen_source_redirection() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_oracle_fixture(
        r#"{"oracle_id":"1e105ab7-fb10-4cfd-ac2f-5e11488cf1b0","name":"Jade Monolith","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{1}: The next time a source of your choice would deal damage to target creature this turn, that source deals that damage to you instead."}"#,
        &ruleset,
    )
    .expect("Jade Monolith");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { activation, effects, .. }
            if !activation.taps_source
                && matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::ReplaceDamage {
                    amount: crate::DamageReplacementAmount::All,
                    recipient: crate::EffectRecipient::Target,
                    source: crate::DamageSourceSpec::Chosen { color: None },
                    outcome: crate::DamageReplacementOutcome::RedirectTo(
                        crate::EffectPlayer::AbilityController
                    ),
                })])
    ));
    assert_eq!(compiled.abilities[0].spec.targets.len(), 1);
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::CreateChosenSourceDamageRedirection,
                        inputs,
                        continuation_slot: Some(0),
                        ..
                    } if inputs.len() == 1
                )
            })
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
    );
    let opponent_chosen = compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000162","name":"Generic Opponent Redirector","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{3}: The next time a source of your choice would deal damage to you this turn, that damage is dealt to target creature of an opponent's choice instead."}"#,
        &ruleset,
    )
    .expect("opponent-chosen source redirection");
    assert!(matches!(
        &opponent_chosen.abilities[0].ast,
        AbilityAst::ActivatedEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::ReplaceDamage {
                amount: crate::DamageReplacementAmount::All,
                recipient: crate::EffectRecipient::AbilityController,
                source: crate::DamageSourceSpec::Chosen { color: None },
                outcome: crate::DamageReplacementOutcome::RedirectToOpponentChosenTarget,
            })])
    ));
    assert!(matches!(
        opponent_chosen.abilities[0].spec.targets.as_slice(),
        [target] if target.chooser == crate::TargetChooser::OpponentChosenByAbilityController
    ));
    assert!(
        vizier_content_magic::is_chosen_source_damage_redirection_to_target(
            &opponent_chosen.abilities[0].program
        )
    );
    assert!(
        opponent_chosen.abilities[0]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
    );
}

#[test]
fn personal_incarnation_compiles_redirection_and_owner_life_loss() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_oracle_fixture(
        r#"{"oracle_id":"6e49a5b8-6bc4-4c7b-82c1-957f1fb0ca5f","name":"Personal Incarnation","layout":"normal","mana_cost":"{3}{W}{W}{W}","type_line":"Creature — Avatar Incarnation","oracle_text":"{0}: The next 1 damage that would be dealt to this creature this turn is dealt to its owner instead. Only this creature's owner may activate this ability.\nWhen this creature dies, its owner loses half their life, rounded up.","power":"6","toughness":"6","colors":["W"]}"#,
        &ruleset,
    )
    .expect("Personal Incarnation");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { activation, effects, .. }
            if activation.authority == crate::ActivationAuthority::SourceOwner
                && matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::ReplaceDamage {
                    amount: crate::DamageReplacementAmount::Next(NumberExpr::Constant(1)),
                    recipient: crate::EffectRecipient::Source,
                    source: crate::DamageSourceSpec::Any,
                    outcome: crate::DamageReplacementOutcome::RedirectTo(
                        crate::EffectPlayer::SourceOwner
                    ),
                })])
    ));
    assert!(matches!(
        &compiled.abilities[1].ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.subject == crate::TriggerSubject::Source
                && matches!(effects.as_slice(), [EffectSpec::SourceOwnerLosesHalfLifeRoundedUp])
    ));
    assert_eq!(
        compiled.abilities[0]
            .spec
            .activation
            .as_ref()
            .expect("activated ability")
            .authority,
        ActivationAuthority::SourceOwner
    );
    assert!(
        compiled
            .abilities
            .iter()
            .flat_map(|ability| &ability.program.operations)
            .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
    );
    let redirection = &compiled.abilities[0].program;
    assert_eq!(
        redirection.required_capabilities,
        std::collections::BTreeSet::from([
            Capability::OwnerQuery,
            Capability::CoreAction(ActionKind::CreateDamageRedirectionToPlayer),
        ])
    );
    assert!(matches!(
        redirection.operations.as_slice(),
        [
            Operation::Query {
                kind: QueryKind::Owner,
                ..
            },
            Operation::ConstInt { value: 1, .. },
            Operation::ApplyAction {
                kind: ActionKind::CreateDamageRedirectionToPlayer,
                ..
            },
            Operation::Return,
        ]
    ));
    let life_loss = &compiled.abilities[1].program;
    assert_eq!(
        life_loss.required_capabilities,
        std::collections::BTreeSet::from([
            Capability::OwnerQuery,
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ])
    );
    assert!(matches!(
        life_loss.operations.as_slice(),
        [
            Operation::Query {
                kind: QueryKind::ObjectOwner,
                ..
            },
            Operation::Query {
                kind: QueryKind::PlayerLifeTotal,
                ..
            },
            Operation::ConstInt { value: 0, .. },
            Operation::CheckedSubtractFloorZero { .. },
            Operation::ConstInt { value: 2, .. },
            Operation::CheckedDivide {
                rounding: IntegerDivisionRounding::Ceiling,
                ..
            },
            Operation::CheckedNegate { .. },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                ..
            },
            Operation::Return,
        ]
    ));
}

#[test]
fn forcefield_compiles_without_card_identity_dispatch() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000169","name":"Generic Forcefield","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{1}: The next time an unblocked creature of your choice would deal combat damage to you this turn, prevent all but 1 of that damage."}"#,
        &ruleset,
    )
    .expect("chosen unblocked combat prevention");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { activation, effects, .. }
            if !activation.taps_source && matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                amount: crate::DamagePreventionAmount::AllBut(NumberExpr::Constant(1)),
                subject: crate::DamagePreventionSubject::Recipient(
                    crate::EffectRecipient::AbilityController
                ),
                source: crate::DamageSourceSpec::ChosenUnblockedCreature,
                kind: crate::PreventedDamageKind::Combat,
                rider: crate::DamagePreventionRider::None,
            })])
    ));
    assert!(compiled.abilities[0].spec.targets.is_empty());
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::CreateUnblockedCombatDamagePrevention,
                        inputs,
                        continuation_slot: Some(0),
                        ..
                    } if inputs.len() == 1
                )
            })
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
    );
}

#[test]
fn chosen_source_prevention_with_life_gain_compiles_without_card_identity() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000161","name":"Generic Reverse Damage","layout":"normal","mana_cost":"{1}{W}{W}","type_line":"Instant","oracle_text":"The next time a source of your choice would deal damage to you this turn, prevent that damage. You gain life equal to the damage prevented this way."}"#,
        &ruleset,
    )
    .expect("chosen-source prevention with life gain");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::SpellEffects(spell)
            if matches!(spell.effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                amount: crate::DamagePreventionAmount::All,
                subject: crate::DamagePreventionSubject::Recipient(
                    crate::EffectRecipient::AbilityController
                ),
                source: crate::DamageSourceSpec::Chosen { color: None },
                kind: crate::PreventedDamageKind::Any,
                rider: crate::DamagePreventionRider::GainLifeEqualToPrevented,
            })])
    ));
    assert!(compiled.abilities[0].spec.targets.is_empty());
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::CreateChosenSourceDamagePrevention,
                        inputs,
                        continuation_slot: Some(0),
                        ..
                    } if inputs.len() == 3
                )
            })
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
    );
}

#[test]
fn chosen_source_damage_reflection_compiles_without_card_identity() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000171","name":"Generic Reprisal","layout":"normal","mana_cost":"{W}{W}","type_line":"Instant","oracle_text":"The next time a source of your choice would deal damage to you this turn, instead that source deals that much damage to you and Generic Reprisal deals that much damage to that source's controller."}"#,
        &ruleset,
    )
    .expect("chosen-source damage reflection");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::SpellEffects(spell)
            if matches!(spell.effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::ReplaceDamage {
                amount: crate::DamageReplacementAmount::All,
                recipient: crate::EffectRecipient::AbilityController,
                source: crate::DamageSourceSpec::Chosen { color: None },
                outcome: crate::DamageReplacementOutcome::ReflectToSourceController,
            })])
    ));
    assert!(compiled.abilities[0].spec.targets.is_empty());
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::CreateChosenSourceDamageReflection,
                        inputs,
                        continuation_slot: Some(0),
                        ..
                    } if inputs.is_empty()
                )
            })
    );
}

#[test]
fn chosen_source_damage_reflection_rejects_a_changed_recipient() {
    let ruleset = default_ruleset().expect("ruleset");
    let result = compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000172","name":"Generic Reprisal","layout":"normal","mana_cost":"{W}{W}","type_line":"Instant","oracle_text":"The next time a source of your choice would deal damage to you this turn, instead that source deals that much damage to you and Generic Reprisal deals that much damage to that source's owner."}"#,
        &ruleset,
    );
    assert!(result.is_err());
}

fn creature_damage_redirection_replacement_compiles_without_card_identity() {
    for (oracle_id, name) in [
        ("0e69e6c2-fdc5-4c1a-bd96-c4283b82743a", "Any Martyr"),
        ("00000000-0000-4000-8000-000000000473", "Another Martyr"),
    ] {
        let source = format!(
            r#"{{"oracle_id":"{oracle_id}","name":"{name}","layout":"normal","mana_cost":"{{3}}{{W}}","type_line":"Instant","oracle_text":"Until end of turn, if damage would be dealt to any creature, you may have that damage dealt to you instead."}}"#,
        );
        let compiled = compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
            .expect("optional creature damage redirection");
        let ability = &compiled.abilities[0];

        assert!(matches!(
            &ability.ast,
            AbilityAst::SpellEffects(spell)
                if spell.effects
                    == [EffectSpec::ReplacementEffect(
                        crate::ReplacementEffectSpec::CreatureDamageToController
                    )]
        ));
        assert_eq!(
            ability.spec.duration,
            Some(crate::EffectDuration::UntilEndOfTurn)
        );
        assert_eq!(
            vizier_content_magic::decode_created_replacement(&ability.program),
            Some(vizier_content_magic::CreatedReplacement::CreatureDamageToController)
        );
        assert!(
            ability
                .program
                .operations
                .iter()
                .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
        );
    }
}

#[test]
fn combat_damage_prevention_compiles_without_card_identity() {
    crate::compiler_ice_tests::assert_snowman_combat_blocking_and_prevention_contracts();
    crate::compiler_ice_tests::assert_royal_guard_unblocked_redirection_lowers_to_runtime_replacement();
    creature_damage_redirection_replacement_compiles_without_card_identity();
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000162","name":"Generic Combat Fog","layout":"normal","mana_cost":"{G}","type_line":"Instant","oracle_text":"Prevent all combat damage that would be dealt this turn."}"#,
        &ruleset,
    )
    .expect("combat damage prevention");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::SpellEffects(spell)
            if matches!(spell.effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                amount: crate::DamagePreventionAmount::All,
                subject: crate::DamagePreventionSubject::All,
                source: crate::DamageSourceSpec::Any,
                kind: crate::PreventedDamageKind::Combat,
                rider: crate::DamagePreventionRider::None,
            })])
    ));
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(operation, Operation::ApplyAction {
                    kind: ActionKind::CreateCombatDamagePrevention,
                    inputs,
                    ..
                } if inputs.is_empty())
            })
    );
    flying_creature_prevention_compiles_to_typed_source_filtered_action();
}

fn flying_creature_prevention_compiles_to_typed_source_filtered_action() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000263","name":"Generic Flying Ward","layout":"normal","mana_cost":"{4}","type_line":"Artifact Creature — Scarecrow","oracle_text":"{6}, {T}: Prevent all damage that would be dealt to you this turn by creatures with flying.","power":"2","toughness":"3","keywords":[]}"#,
        &ruleset,
    )
    .expect("flying-creature prevention");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                amount: crate::DamagePreventionAmount::All,
                subject: crate::DamagePreventionSubject::Recipient(
                    crate::EffectRecipient::AbilityController
                ),
                source: crate::DamageSourceSpec::FlyingCreatures,
                kind: crate::PreventedDamageKind::Any,
                rider: crate::DamagePreventionRider::None,
            })])
    ));
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::SpecialDamagePrevention,
                        inputs,
                        continuation_slot: Some(0),
                        ..
                    } if inputs.len() == 1
                )
            })
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
    );
}
