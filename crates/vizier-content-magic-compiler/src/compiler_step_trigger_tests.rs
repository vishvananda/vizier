use crate::{AbilityAst, EffectSpec, NumberExpr, compile_json_line, default_ruleset};

#[test]
fn each_player_draw_step_untapped_draw_compiles_as_an_intervening_condition() {
    crate::compiler_triggers::survival::tests::survival_compiles_renders_and_roundtrips_typed_effects();
    crate::compiler_triggers::survival::tests::second_main_phase_has_a_stable_wire_tag();
    crate::compiler_upkeep_counter::tests::optional_upkeep_counter_compiles_and_roundtrips();
    crate::compiler_source_counter_targets::tests::counter_bounded_destruction_roundtrips_and_renders();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000098","name":"Any Drawing Artifact","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"At the beginning of each player's draw step, if this artifact is untapped, that player draws an additional card."}"#;
    let compiled = compile_json_line(source, &ruleset).expect("draw-step artifact");

    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.step == Some(crate::TriggerStep::Draw)
                && trigger.source_tap_condition == crate::SourceTapCondition::Untapped
                && matches!(effects.as_slice(), [crate::EffectSpec::TriggerPlayerDraw {
            player: crate::TriggerPlayer::ActivePlayer,
            count: 1,
        }])
    ));
    let trigger = compiled.abilities[0]
        .spec
        .trigger
        .as_ref()
        .expect("trigger metadata");
    assert_eq!(trigger.step, Some(crate::TriggerStep::Draw));
    assert_eq!(
        trigger.source_tap_condition,
        crate::SourceTapCondition::Untapped
    );
    assert_eq!(
        compiled.abilities[0].program.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::Draw,
                        ..
                    }
                )
            })
    );

    let pestilence = compile_json_line(
        r#"{"oracle_id":"dafe63ef-f3d6-45e7-877a-573da92ba85e","name":"Pestilence","layout":"normal","mana_cost":"{2}{B}{B}","type_line":"Enchantment","oracle_text":"At the beginning of the end step, if no creatures are on the battlefield, sacrifice this enchantment.\n{B}: This enchantment deals 1 damage to each creature and each player."}"#,
        &ruleset,
    )
    .expect("Pestilence");

    assert_eq!(pestilence.abilities.len(), 2);
    assert!(matches!(
        &pestilence.abilities[0].ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if matches!(
                &trigger.intervening_condition,
                Some(crate::TriggerConditionSpec::NoPermanents { permanent_types })
                    if permanent_types == &[crate::PermanentType::Creature]
            ) && matches!(effects.as_slice(), [crate::EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice])
    ));
    let end_trigger = pestilence.abilities[0]
        .spec
        .trigger
        .as_ref()
        .expect("end-step trigger metadata");
    assert_eq!(end_trigger.step, Some(crate::TriggerStep::End));
    assert!(matches!(
        &end_trigger.intervening_condition,
        Some(crate::TriggerConditionSpec::NoPermanents { permanent_types })
            if permanent_types == &[crate::PermanentType::Creature]
    ));
    assert!(matches!(
        pestilence.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::ValidateTarget {
                target_spec: vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC,
                ..
            },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::SacrificeObject,
                continuation_slot: None,
                item_bound: 1,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));

    let AbilityAst::ActivatedEffects {
        activation,
        effects,
        ..
    } = &pestilence.abilities[1].ast
    else {
        panic!("Pestilence mass-damage activation")
    };
    assert_eq!(
        activation.mana_cost.as_ref().expect("mana cost").symbols,
        [crate::ManaSymbol::Kind(crate::ManaKind::Black)]
    );
    assert!(!activation.taps_source);
    assert!(
        matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {
        amount: NumberExpr::Constant(1),
        permanent_types,
        players: true,
        ..
    })] if permanent_types == &[crate::PermanentType::Creature])
    );
    assert_eq!(
        pestilence.abilities[1]
            .program
            .operations
            .iter()
            .filter_map(|operation| match operation {
                vizier_rules::Operation::Simultaneous {
                    maximum,
                    operations,
                } => {
                    assert_eq!(*maximum, 2 * vizier_rules::MAXIMUM_BOUNDED_ITEMS);
                    Some(operations)
                }
                _ => None,
            })
            .flatten()
            .filter(|operation| matches!(
                operation,
                vizier_rules::Operation::ForEach { operations, .. }
                    if matches!(
                        operations.as_slice(),
                        [vizier_rules::Operation::ProposeEvent {
                            kind: vizier_rules::ProposalKind::Damage,
                            ..
                        }]
                    )
            ))
            .count(),
        2
    );
    assert!(
        pestilence.abilities[1]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    );

    let erg_raiders = compile_json_line(
        r#"{"oracle_id":"00000000-0000-0000-0000-00000000009f","name":"Any Raiders","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Human Warrior","oracle_text":"At the beginning of your end step, if this creature didn't attack this turn, it deals 2 damage to you unless it came under your control this turn.","power":"2","toughness":"3"}"#,
        &ruleset,
    )
    .expect("composed source-history trigger");
    assert!(matches!(
        &erg_raiders.abilities[0].spec.trigger,
        Some(crate::TriggerSpec {
            observation_condition: None,
            intervening_condition: Some(crate::TriggerConditionSpec::All(conditions)),
            ..
        }) if conditions == &[crate::EffectCondition::ObjectDidNotAttackThisTurn]
    ));
    assert_eq!(
        erg_raiders.abilities[0].condition_program.as_ref(),
        Some(&vizier_content_magic::source_did_not_attack_condition()),
    );
    assert_eq!(
        erg_raiders.abilities[0].program,
        vizier_content_magic::source_control_damage_program(2),
    );
    end_step_source_trigger_creates_a_defined_token();
    voodoo_doll_step_counter_and_damage_clauses_compile();
}

fn voodoo_doll_step_counter_and_damage_clauses_compile() {
    let doll = compile_json_line(
        r#"{"oracle_id":"4d330c40-3d72-4528-a254-d036683958d3","name":"Voodoo Doll","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"At the beginning of your upkeep, put a pin counter on this artifact.\nAt the beginning of your end step, if this artifact is untapped, destroy this artifact and it deals damage to you equal to the number of pin counters on it.\n{X}{X}, {T}: This artifact deals damage equal to the number of pin counters on it to any target. X is the number of pin counters on this artifact."}"#,
        &default_ruleset().expect("Voodoo Doll ruleset"),
    )
    .expect("Voodoo Doll");
    assert_eq!(doll.abilities.len(), 3);
    assert!(matches!(
        doll.abilities[0].spec.trigger.as_ref(),
        Some(trigger)
            if trigger.step == Some(crate::TriggerStep::Upkeep)
                && trigger.controller_scope == crate::TriggerControllerScope::SourceController
    ));
    assert!(matches!(
        doll.abilities[0].spec.effects.as_slice(),
        [EffectSpec::ChangeSourceCounters {
            counter: crate::CounterKind::Pin,
            amount: crate::ResolutionNumberExpression::Constant(1),
            maximum: None,
        }]
    ));
    assert_eq!(
        doll.abilities[0].program.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );
    assert!(
        doll.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::CounterChange,
                        ..
                    }
                )
            })
    );
    assert!(matches!(
        doll.abilities[1].spec.trigger.as_ref(),
        Some(trigger)
            if trigger.step == Some(crate::TriggerStep::End)
                && trigger.source_tap_condition == crate::SourceTapCondition::Untapped
    ));
    assert!(matches!(
        doll.abilities[1].spec.effects.as_slice(),
        [
            EffectSpec::DestroyObject {
                recipient: crate::EffectRecipient::Source,
                regeneration_allowed: true,
            },
            EffectSpec::SetChangeBySourceCounters {
                counter: crate::CounterKind::Pin,
                proposal: crate::ProposalKind::Damage,
                permanent_types,
                players: false,
            },
        ] if permanent_types.is_empty()
    ));
    assert_eq!(
        doll.abilities[2]
            .spec
            .activation
            .as_ref()
            .and_then(|activation| activation.variable_mana_cost_counter),
        Some(crate::CounterKind::Pin)
    );
    assert!(matches!(
        doll.abilities[2].spec.effects.as_slice(),
        [EffectSpec::SourceCounterDamage {
            counter: crate::CounterKind::Pin,
            recipient: crate::EffectRecipient::Target,
        }]
    ));
    assert_eq!(
        doll.abilities[2]
            .program
            .parameters
            .iter()
            .map(|parameter| parameter.index)
            .collect::<Vec<_>>(),
        vec![1, 0],
        "selected targets precede the source fallback in stack bindings"
    );
}

fn end_step_source_trigger_creates_a_defined_token() {
    let source = r#"{"oracle_id":"ddc83b35-cf7c-495b-bd30-e409b622e299","name":"Breeding Pit","layout":"normal","mana_cost":"{3}{B}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, sacrifice this enchantment unless you pay {B}{B}.\nAt the beginning of your end step, create a 0/1 black Thrull creature token."}"#;
    let compiled = crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
        .expect("Breeding Pit");
    assert_eq!(compiled.abilities.len(), 2);
    assert!(compiled.abilities.iter().all(|ability| {
        ability
            .spec
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.event == crate::TriggerEventKind::StepOrPhase)
    }));
    assert_eq!(
        compiled.abilities[0]
            .spec
            .trigger
            .as_ref()
            .expect("upkeep trigger")
            .step,
        Some(crate::TriggerStep::Upkeep)
    );
    let end_step = compiled
        .abilities
        .iter()
        .find(|ability| {
            ability
                .spec
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.step == Some(crate::TriggerStep::End))
        })
        .expect("end-step trigger");
    assert!(matches!(
        end_step.spec.effects.as_slice(),
        [crate::EffectSpec::CreateToken {
            count: crate::ResolutionNumberExpression::Constant(1),
            token,
        }] if token.colors == [crate::ManaColor::Black]
            && token.subtypes == ["Thrull"]
            && token.power == 0
            && token.toughness == 1
    ));
}

#[test]
fn printed_oteclan_attack_grant_locks_the_legal_target_and_renders() {
    let source = r#"{"oracle_id":"2420828e-b886-42d3-81ba-8ee81b6e1eb8","name":"Oteclan Landmark // Oteclan Levitator","layout":"transform","type_line":"Artifact // Artifact Creature — Golem","keywords":["Scry","Flying","Craft","Transform"],"color_identity":["W"],"card_faces":[{"name":"Oteclan Landmark","mana_cost":"{W}","type_line":"Artifact","oracle_text":"When this artifact enters, scry 2.\nCraft with artifact {2}{W} ({2}{W}, Exile this artifact, Exile another artifact you control or an artifact card from your graveyard: Return this card transformed under its owner's control. Craft only as a sorcery.)","colors":["W"]},{"name":"Oteclan Levitator","mana_cost":"","type_line":"Artifact Creature — Golem","oracle_text":"Flying\nWhenever this creature attacks, target attacking creature without flying gains flying until end of turn.","power":"1","toughness":"4","colors":["W"],"color_indicator":["W"]}]}"#;
    let compiled = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
        .expect("printed Oteclan");
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| {
            matches!(ability.spec.trigger.as_ref(), Some(trigger)
            if trigger.event == crate::TriggerEventKind::AttackersDeclared
                && trigger.subject == crate::TriggerSubject::Source)
        })
        .expect("attack trigger");
    assert!(matches!(&ability.spec.targets[0].predicate,
        crate::TargetSpecPredicate::PermanentCharacteristics { attacking: Some(true), excluded_keywords, .. }
            if excluded_keywords == &[crate::GrantedKeyword::Flying]));
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [crate::EffectSpec::GrantKeyword {
            keyword: crate::GrantedKeyword::Flying,
            recipient: crate::EffectRecipient::Target
        }]
    ));
    assert_eq!(
        ability.spec.duration,
        Some(crate::EffectDuration::UntilEndOfTurn)
    );
    assert_eq!(
        ability.program.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ValidateTarget { target_spec: 1, .. }
    )));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::Capture { capture_tag: 0, .. }
    )));
    let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("pack");
    let card = &pack.catalog.cards[0];
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_face(card.id, card.faces[1]);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&pack.catalog).unwrap(),
        "Flying\nWhenever this creature attacks, target attacking creature without flying gains flying until end of turn."
    );
}
