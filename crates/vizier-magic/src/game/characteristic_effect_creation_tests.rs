use vizier_core::{MatchId, PlayerId};

use super::{BEARS, CARDS, object_in};
use crate::state::{
    ContinuousEffect, ContinuousLayer, Duration, EffectId, EffectKind, EffectState, LayerPart,
    MagicEventKind, ObjectReference, PowerToughnessLayer, RulesSource, TurnIdRef, TypedValue,
    ZoneKind,
};
use crate::{CardPack, MagicEngine};

#[test]
fn catalog_rejects_a_group_with_different_recipient_captures() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000967","name":"Patterned Land","layout":"normal","type_line":"Land","oracle_text":"{0}: This land becomes a 3/5 Assembly-Worker artifact creature until end of turn. It's still a land."}"#;
    let pack = CardPack::from_json_lines(source).unwrap();
    let mut catalog = pack.catalog().clone();
    let ability_index = catalog
        .abilities
        .iter()
        .position(|ability| ability.programs.continuous.len() == 2)
        .unwrap();
    assert!(vizier_content_magic::catalog_ability_shapes(&catalog).is_ok());
    let id = catalog.abilities[ability_index].programs.continuous[1];
    let program = &mut catalog.programs[usize::try_from(id.index()).unwrap()];
    let mut recipient = program.captures[0];
    recipient.tag = 9;
    program.captures[0] = recipient;
    assert_eq!(
        vizier_content_magic::decode_static_operation(program)
            .unwrap()
            .characteristic_target_capture(),
        Ok(Some(9))
    );
    let ability = &mut catalog.abilities[ability_index];
    ability.captures.push(recipient);
    let resolution = ability.programs.resolution.unwrap();
    catalog.programs[usize::try_from(resolution.index()).unwrap()]
        .captures
        .push(recipient);
    assert!(vizier_content_magic::catalog_ability_shapes(&catalog).is_err());
}

#[test]
fn scalar_effects_share_lifecycle_without_changing_capture_layout() {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let bear = pack.id_for_oracle(BEARS).expect("bear");
    let engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"scalar-lifecycle"),
        [31; 32],
        pack,
        [(PlayerId(1), vec![bear]), (PlayerId(2), vec![bear])],
        1,
    )
    .expect("engine");
    let source = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BEARS);
    let target = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, BEARS);
    let effect_id = EffectId::from_parts(10, 1);
    let program = vizier_content_magic::ProgramId::from_index(7);
    let events = [
        (
            engine.rules_query().pump_effect(
                effect_id,
                &ObjectReference::Live(source),
                PlayerId(1),
                program,
                target,
                (3, -1),
            ),
            super::super::command::PUMP_EFFECT,
            PowerToughnessLayer::Modify,
            vec![3, -1],
        ),
        (
            engine.rules_query().base_power_toughness_effect(
                effect_id,
                &ObjectReference::Live(source),
                PlayerId(1),
                program,
                target,
                (0, Some(5)),
            ),
            super::super::command::SET_BASE_POWER_TOUGHNESS_EFFECT,
            PowerToughnessLayer::Set,
            vec![0, 5],
        ),
        (
            engine.rules_query().base_power_toughness_effect(
                effect_id,
                &ObjectReference::Live(source),
                PlayerId(1),
                program,
                target,
                (0, None),
            ),
            super::super::command::SET_BASE_POWER_EFFECT,
            PowerToughnessLayer::Set,
            vec![0],
        ),
    ];
    for (event, operation, layer, values) in events {
        let captured: Vec<_> = std::iter::once(TypedValue::Object(ObjectReference::Live(target)))
            .chain(
                values
                    .into_iter()
                    .map(|value| TypedValue::Integer(value.into())),
            )
            .collect();
        engine
            .characteristic_rules
            .effect_operation(operation)
            .unwrap()
            .validate_capture_shape(&captured)
            .unwrap();
        assert_eq!(
            event,
            MagicEventKind::EffectCreated(Box::new(EffectState {
                id: effect_id,
                game: engine.state.active_game_id(),
                flow: Some(engine.active_flow_id()),
                source: RulesSource::Object(ObjectReference::Live(source)),
                controller: Some(PlayerId(1)),
                created_at: engine.state.next_timestamp,
                duration: Duration::UntilEndOfTurn(TurnIdRef {
                    game: engine.state.active_game_id(),
                    flow: engine.active_flow_id(),
                    turn: engine.active_flow().turn.turn,
                }),
                program,
                kind: EffectKind::Continuous(ContinuousEffect {
                    affected: super::super::effect_creation::locked_affected_set(&engine, target),
                    duration_conditions: Vec::new(),
                    parts: vec![LayerPart {
                        layer: ContinuousLayer::PowerToughness(layer),
                        operation,
                        capture_range: 0..u16::try_from(captured.len()).expect("bounded captures"),
                        timestamp: engine.state.next_timestamp,
                        depends_on: Vec::new(),
                        reads: Vec::new(),
                        writes: Vec::new(),
                    }],
                }),
                captured,
            }))
        );
    }
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let bear = pack.id_for_oracle(BEARS).expect("bear");
    let engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"base-toughness-1"),
        [32; 32],
        pack,
        [(PlayerId(1), vec![bear]), (PlayerId(2), vec![bear])],
        1,
    )
    .expect("engine");
    let source = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BEARS);
    let target = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, BEARS);
    let event = engine.rules_query().base_toughness_effect(
        EffectId::from_parts(10, 2),
        &ObjectReference::Live(source),
        PlayerId(1),
        vizier_content_magic::ProgramId::from_index(8),
        target,
        5,
    );
    let MagicEventKind::EffectCreated(effect) = event else {
        panic!("base toughness effect creates a continuous effect");
    };
    assert_eq!(effect.duration, Duration::Permanent);
    assert_eq!(
        effect.captured,
        vec![
            TypedValue::Object(ObjectReference::Live(target)),
            TypedValue::Integer(5.into()),
        ]
    );
    let EffectKind::Continuous(continuous) = effect.kind else {
        panic!("base toughness effect is continuous");
    };
    assert_eq!(
        continuous.parts[0].operation,
        super::super::command::SET_BASE_TOUGHNESS_EFFECT
    );
    engine
        .characteristic_rules
        .effect_operation(continuous.parts[0].operation)
        .expect("base toughness effect operation")
        .validate_capture_shape(&effect.captured)
        .expect("base toughness capture shape");
}

const DEVICE: &str = "00000000-0000-4000-8000-000000009831";
const WITNESS: &str = "00000000-0000-4000-8000-000000009832";
const SKY_PROBE: &str = "00000000-0000-4000-8000-000000009835";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn duration_pack(cost: &str, duration: vizier_content_magic_compiler::EffectDuration) -> CardPack {
    use vizier_content_magic_compiler::EffectDuration;
    let suffix = if duration == EffectDuration::UntilEndOfTurn {
        "until end of turn"
    } else {
        "for as long as this artifact remains tapped"
    };
    let source = duration_source(
        DEVICE,
        "Generic Duration Device",
        "Artifact",
        &format!(
            "{{0}}, {{T}}{cost}: Target creature gets +2/+2 {suffix}.\n{{0}}: Untap this artifact.\n{{T}}: Add {{C}}."
        ),
    );
    let creature = duration_source(WITNESS, "Generic Duration Creature", "Creature — Bear", "");
    if !matches!(duration, EffectDuration::WhileConditions(_)) {
        return CardPack::from_sources(vec![source, creature]).expect("Oracle source compilation");
    }
    // The equivalent condition-list spelling enters through the existing typed
    // source adapter; it does not require expanding the Oracle pump grammar.
    conditional_duration_pack(
        source,
        vec![creature],
        duration,
        vizier_content_magic_compiler::EffectSpec::Pump {
            power: vizier_content_magic_compiler::NumberExpr::Constant(2),
            toughness: vizier_content_magic_compiler::NumberExpr::Constant(2),
            recipient: vizier_content_magic_compiler::EffectRecipient::Target,
        },
        vec![
            (
                1,
                vizier_content_magic_compiler::EffectSpec::SetTapped {
                    tapped: false,
                    recipient: vizier_content_magic_compiler::EffectRecipient::Source,
                },
            ),
            (
                2,
                vizier_content_magic_compiler::EffectSpec::Primitive(
                    vizier_content_magic_compiler::EffectPrimitive::ProduceResources {
                        choices: vec![vec![vizier_content_magic_compiler::ManaColor::Colorless]],
                        recipient:
                            vizier_content_magic_compiler::ResourceRecipient::ActivatingPlayer,
                        stored_kind: None,
                        dynamic_count: None,
                        validation: false,
                    },
                ),
            ),
        ],
    )
}

fn conditional_duration_pack(
    mut source: vizier_content_magic_compiler::CardSource,
    companions: Vec<vizier_content_magic_compiler::CardSource>,
    duration: vizier_content_magic_compiler::EffectDuration,
    effect: vizier_content_magic_compiler::EffectSpec,
    extra_effects: Vec<(usize, vizier_content_magic_compiler::EffectSpec)>,
) -> CardPack {
    use vizier_content_magic_compiler::{
        AbilityAst, CardCompilerInput, CatalogRulesTextPolicy, StructuredAbility, compile_catalog,
        default_ruleset,
    };
    let ruleset = default_ruleset().unwrap();
    // Preserve the parsed activation and targets, then supply the typed
    // effect and condition for this engine-only duration fixture.
    let compiled = CardCompilerInput::Oracle(source.clone())
        .compile(&ruleset)
        .unwrap();
    let mut abilities: Vec<_> = compiled
        .abilities
        .into_iter()
        .map(|ability| StructuredAbility {
            face_index: ability.face_index,
            ordinal: ability.ordinal,
            ast: ability.ast,
        })
        .collect();
    let AbilityAst::ActivatedEffects {
        duration: slot,
        effects,
        ..
    } = &mut abilities[0].ast
    else {
        panic!("activated effect")
    };
    *slot = Some(duration);
    *effects = vec![effect];
    for (index, effect) in extra_effects {
        let AbilityAst::ActivatedEffects { effects, .. } = &mut abilities[index].ast else {
            panic!("activated effect")
        };
        *effects = vec![effect];
    }
    source.oracle_text = None;
    let cards = std::iter::once(CardCompilerInput::Structured { source, abilities })
        .chain(companions.into_iter().map(CardCompilerInput::Oracle))
        .map(|input| input.compile(&ruleset).unwrap())
        .collect();
    let compiled = compile_catalog(
        &ruleset,
        cards,
        None,
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    )
    .unwrap();
    CardPack::from_compiled_catalog(compiled.catalog, compiled.ruleset, compiled.canonical_hash)
        .unwrap()
}

fn duration_source(
    oracle: &str,
    name: &str,
    types: &str,
    text: &str,
) -> vizier_content_magic_compiler::CardSource {
    vizier_content_magic_compiler::CardSource {
        id: None,
        local_id: None,
        oracle_id: oracle.into(),
        name: name.into(),
        original_set_codes: Vec::new(),
        layout: "normal".into(),
        mana_cost: Some("{0}".into()),
        type_line: Some(types.into()),
        oracle_text: Some(text.into()),
        power: types.contains("Creature").then(|| "2".into()),
        toughness: types.contains("Creature").then(|| "2".into()),
        loyalty: None,
        defense: None,
        keywords: Vec::new(),
        produced_mana: None,
        colors: None,
        color_identity: None,
        color_indicator: None,
        games: Vec::new(),
        set: None,
        collector_number: None,
        scryfall_uri: None,
        all_parts: Vec::new(),
        card_faces: Vec::new(),
        attraction_light_sets: Vec::new(),
        audit_sidecar: std::collections::BTreeMap::new(),
    }
}

struct DurationFixture {
    engine: MagicEngine,
    source: vizier_core::ObjectId,
    target: vizier_core::ObjectId,
    other: vizier_core::ObjectId,
}

fn duration_fixture(
    cost: &str,
    duration: vizier_content_magic_compiler::EffectDuration,
) -> DurationFixture {
    let pack = duration_pack(cost, duration);
    let device = pack.id_for_oracle(DEVICE).unwrap();
    let creature = pack.id_for_oracle(WITNESS).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"source-duration!"),
        [53; 32],
        pack,
        [
            (A, vec![device, creature, creature]),
            (B, vec![creature; 3]),
        ],
        3,
    )
    .unwrap();
    engine.set_execution_mode(super::ExecutionMode::Production);
    let before = engine.state.clone();
    let batch = engine.batches().len();
    let mut deployed = Vec::new();
    for oracle in [DEVICE, WITNESS, WITNESS] {
        let object = object_in(&engine, Some(A), ZoneKind::Hand, oracle);
        send_duration_command(&mut engine, crate::MagicCommand::CastSpell { object });
        send_duration_command(&mut engine, crate::MagicCommand::PassPriority);
        send_duration_command(&mut engine, crate::MagicCommand::PassPriority);
        deployed.push(
            *engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .last()
                .unwrap(),
        );
    }
    assert_duration_boundary(&engine, before, batch);
    DurationFixture {
        engine,
        source: deployed[0],
        target: deployed[1],
        other: deployed[2],
    }
}

fn assert_duration_replay(engine: &MagicEngine) {
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state,
        "full setup and command replay"
    );
}

fn assert_duration_boundary(engine: &MagicEngine, before: crate::state::MagicState, batch: usize) {
    assert_duration_replay(engine);
    assert_eq!(
        MagicEngine::production_replay(before, &engine.batches()[batch..]).unwrap(),
        engine.state,
        "snapshot and boundary suffix replay"
    );
}

fn send_duration_command(engine: &mut MagicEngine, command: crate::MagicCommand) {
    let player = engine.priority_holder().unwrap_or({
        if matches!(command, crate::MagicCommand::DeclareBlockers { .. }) {
            B
        } else {
            A
        }
    });
    let id = engine.state.revision.0 + 1;
    super::committed(&engine.submit(super::meta(engine, player, id), command));
}

fn resolve_duration_stack(engine: &mut MagicEngine) {
    let before = engine.state.clone();
    let batch = engine.batches().len();
    send_duration_command(engine, crate::MagicCommand::PassPriority);
    send_duration_command(engine, crate::MagicCommand::PassPriority);
    assert_duration_boundary(engine, before, batch);
}

fn activate_duration(fixture: &mut DurationFixture) {
    let engine = &mut fixture.engine;
    let before = engine.state.clone();
    let batch = engine.batches().len();
    let id = engine.state.revision.0 + 1;
    let outcome = engine.submit(
        super::meta(engine, A, id),
        crate::MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: fixture.source,
                ability_ordinal: 0,
            },
        },
    );
    let crate::MagicOutcome::Suspended(decision) = outcome else {
        panic!("target choice: {outcome:?}")
    };
    let outcome = engine.submit(
        super::meta(engine, A, id),
        decision
            .choose_single(crate::Target::Object(fixture.target))
            .unwrap(),
    );
    super::committed(&crate::game::test_support::paid(engine, outcome));
    assert_duration_boundary(engine, before, batch);
    assert_duration_creatures(fixture, 2);
}

fn assert_duration_creatures(fixture: &DurationFixture, expected: i64) {
    for (object, value) in [(fixture.target, expected), (fixture.other, 2)] {
        let current = fixture.engine.current_characteristics(object).unwrap();
        assert_eq!(
            (current.power, current.toughness),
            (Some(value.into()), Some(value.into()))
        );
    }
}

fn source_costs() -> [(&'static str, ZoneKind); 2] {
    [
        (", Sacrifice this artifact", ZoneKind::Graveyard),
        (", Exile this artifact", ZoneKind::Exile),
    ]
}

fn tapped_durations() -> [vizier_content_magic_compiler::EffectDuration; 2] {
    use vizier_content_magic_compiler::EffectDuration;
    [
        EffectDuration::WhileSourceRemainsTapped,
        EffectDuration::WhileConditions(vec![vizier_rules::DurationCondition::ObjectIsTapped {
            object: vizier_rules::DurationObject::Source,
        }]),
    ]
}

fn assert_departed(fixture: &DurationFixture, zone: ZoneKind) {
    assert_departed_tap_state(fixture, zone, true);
}

fn assert_departed_tap_state(fixture: &DurationFixture, zone: ZoneKind, tapped: bool) {
    use crate::state::ObjectRole;
    let engine = &fixture.engine;
    assert!(
        engine.rules_query().object(fixture.source).is_none(),
        "old incarnation is stale"
    );
    let successor = object_in(
        engine,
        (zone == ZoneKind::Graveyard).then_some(A),
        zone,
        DEVICE,
    );
    assert_ne!(successor, fixture.source);
    let stack = *engine.stack_objects().last().unwrap();
    let ObjectRole::StackAbility(ability) = &engine.rules_query().object(stack).unwrap().role
    else {
        panic!("stack ability")
    };
    assert!(
        matches!(ability.source, ObjectReference::LastKnown(_)),
        "source cost preserves LKI"
    );
    let source = engine
        .rules_query()
        .reference_object(&ability.source)
        .unwrap();
    assert!(
        matches!(&source.role, ObjectRole::Permanent(permanent) if permanent.tapped == tapped),
        "LKI preserves exactly the paid tap cost"
    );
}

fn created_since(engine: &MagicEngine, batch: usize) -> Vec<&EffectState> {
    engine.batches()[batch..]
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| {
            if let MagicEventKind::EffectCreated(effect) = &event.kind {
                Some(effect.as_ref())
            } else {
                None
            }
        })
        .collect()
}

fn created_without_damage_history(engine: &MagicEngine, batch: usize) -> Vec<&EffectState> {
    // Damage is recorded in the rules history, not as effects.
    created_since(engine, batch)
}

fn resolve_absent_duration(fixture: &mut DurationFixture) {
    let before = fixture.engine.state.effects().snapshot();
    let batch = fixture.engine.batches().len();
    resolve_duration_stack(&mut fixture.engine);
    assert_duration_creatures(fixture, 2);
    assert!(fixture.engine.stack_objects().is_empty());
    assert!(
        created_since(&fixture.engine, batch).is_empty(),
        "no creation event, even transiently"
    );
    assert_eq!(
        fixture.engine.state.effects().snapshot(),
        before,
        "no arena allocation or consumed generation"
    );
}

fn advance_duration_cleanup(fixture: &mut DurationFixture, expected: i64) {
    let turn = fixture.engine.active_flow().turn.turn;
    let before = fixture.engine.state.clone();
    let batch = fixture.engine.batches().len();
    for _ in 0..30 {
        if fixture.engine.active_flow().turn.step == Some(crate::state::StepKind::End) {
            assert_duration_creatures(fixture, expected);
        }
        let engine = &mut fixture.engine;
        if engine.active_flow().turn.turn > turn
            && engine.active_flow().turn.step == Some(crate::state::StepKind::Upkeep)
        {
            assert_duration_boundary(engine, before, batch);
            return;
        }
        let command = if engine.priority_holder().is_some() {
            crate::MagicCommand::PassPriority
        } else {
            match engine.active_flow().turn.step {
                Some(crate::state::StepKind::DeclareAttackers) => {
                    crate::MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender: B,
                        bands: Vec::new(),
                    }
                }
                Some(crate::state::StepKind::DeclareBlockers) => {
                    crate::MagicCommand::DeclareBlockers { blocks: Vec::new() }
                }
                other => panic!("unexpected turn decision: {other:?}"),
            }
        };
        send_duration_command(engine, command);
    }
    panic!("cleanup not reached");
}

#[test]
fn departed_source_tapped_durations_create_no_effect_and_replay() {
    for duration in tapped_durations() {
        for (cost, zone) in source_costs() {
            let mut fixture = duration_fixture(cost, duration.clone());
            activate_duration(&mut fixture);
            assert_departed(&fixture, zone);
            assert_stale_duration_reference(&fixture);
            resolve_absent_duration(&mut fixture);
        }
        for untap_before_resolution in [false, true] {
            let mut fixture = duration_fixture("", duration.clone());
            activate_duration(&mut fixture);
            if untap_before_resolution {
                send_duration_command(
                    &mut fixture.engine,
                    crate::MagicCommand::ActivateAbility {
                        activation: crate::AbilityActivation {
                            source: fixture.source,
                            ability_ordinal: 1,
                        },
                    },
                );
                resolve_duration_stack(&mut fixture.engine);
                resolve_absent_duration(&mut fixture);
            } else {
                let batch = fixture.engine.batches().len();
                resolve_duration_stack(&mut fixture.engine);
                assert_duration_creatures(&fixture, 4);
                assert_eq!(created_since(&fixture.engine, batch).len(), 1);
                send_duration_command(
                    &mut fixture.engine,
                    crate::MagicCommand::ActivateAbility {
                        activation: crate::AbilityActivation {
                            source: fixture.source,
                            ability_ordinal: 1,
                        },
                    },
                );
                resolve_duration_stack(&mut fixture.engine);
                assert_duration_creatures(&fixture, 2);
                send_duration_command(
                    &mut fixture.engine,
                    crate::MagicCommand::ActivateManaAbility {
                        activation: crate::ManaAbilityActivation {
                            source: fixture.source,
                            ability_ordinal: 2,
                            mana_kind: None,
                            sacrifice: None,
                            counters_removed: None,
                        },
                    },
                );
                assert_duration_replay(&fixture.engine);
                assert_duration_creatures(&fixture, 2);
            }
        }
    }
}

#[test]
fn departed_source_tapped_durations_remain_absent_at_cleanup() {
    for duration in tapped_durations() {
        for (cost, zone) in source_costs() {
            let mut fixture = duration_fixture(cost, duration.clone());
            activate_duration(&mut fixture);
            assert_departed(&fixture, zone);
            let before = fixture.engine.state.effects().snapshot();
            let batch = fixture.engine.batches().len();
            resolve_absent_duration(&mut fixture);
            advance_duration_cleanup(&mut fixture, 2);
            assert_duration_creatures(&fixture, 2);
            assert_eq!(fixture.engine.state.effects().snapshot(), before);
            assert!(created_since(&fixture.engine, batch).is_empty());
        }
    }
}

fn evaluated_duration_effect(
    fixture: &DurationFixture,
) -> (
    crate::state::StackAbilityState,
    super::super::evaluator::ProgramEffect,
) {
    let engine = &fixture.engine;
    let object = *engine.stack_objects().last().unwrap();
    let crate::state::ObjectRole::StackAbility(ability) =
        &engine.rules_query().object(object).unwrap().role
    else {
        panic!("stack ability")
    };
    let definition = engine.pack.catalog().ability(ability.definition).unwrap();
    let effects = super::super::triggers::conditional_stack_effects(
        engine,
        ability,
        definition,
        true,
        None,
        &crate::state::StackChoices::default(),
    )
    .unwrap();
    let [effect] = effects.as_slice() else {
        panic!("one compiled creation")
    };
    assert!(matches!(
        effect,
        super::super::evaluator::ProgramEffect::CreateContinuousEffect { .. }
    ));
    (ability.as_ref().clone(), effect.clone())
}

fn assert_stale_duration_reference(fixture: &DurationFixture) {
    let (mut ability, effect) = evaluated_duration_effect(fixture);
    ability.source = ObjectReference::Live(fixture.source);
    let engine = &fixture.engine;
    let before = engine.state.clone();
    let predicted = engine.state.effects().next_ids(1).unwrap();
    let mut ids = predicted.clone().into_iter();
    let mut events = Vec::new();
    super::super::effect_creation::push_created_effect(
        engine,
        &mut ids,
        &ability.source,
        &ability,
        effect,
        &mut events,
    )
    .unwrap();
    assert!(
        events.is_empty(),
        "a stale Live reference must not become permanent"
    );
    assert_eq!(ids.collect::<Vec<_>>(), predicted);
    assert_eq!(engine.state, before);
}

#[test]
fn ended_duration_noop_preserves_identity_for_following_creation() {
    for duration in tapped_durations() {
        for (cost, zone) in source_costs() {
            let mut fixture = duration_fixture(cost, duration.clone());
            activate_duration(&mut fixture);
            assert_departed(&fixture, zone);
            commit_following_duration_effect(&mut fixture);
            assert_duration_creatures(&fixture, 4);
            // Normal resolution of the still-pending source-dependent ability is a no-op.
            resolve_duration_stack(&mut fixture.engine);
            assert_duration_creatures(&fixture, 4);
            advance_duration_cleanup(&mut fixture, 4);
            assert_duration_creatures(&fixture, 2);
        }
    }
}

#[test]
fn departed_source_until_end_of_turn_effects_survive_resolution_and_expire_on_cleanup() {
    for (cost, zone) in source_costs() {
        let mut fixture = duration_fixture(
            cost,
            vizier_content_magic_compiler::EffectDuration::UntilEndOfTurn,
        );
        activate_duration(&mut fixture);
        assert_departed(&fixture, zone);
        let batch = fixture.engine.batches().len();
        resolve_duration_stack(&mut fixture.engine);
        assert_duration_creatures(&fixture, 4);
        let effects = created_since(&fixture.engine, batch);
        assert_eq!(effects.len(), 1);
        let id = effects[0].id;
        assert!(matches!(effects[0].duration, Duration::UntilEndOfTurn(_)));
        let before_cleanup = fixture.engine.batches().len();
        advance_duration_cleanup(&mut fixture, 4);
        assert_duration_creatures(&fixture, 2);
        assert!(fixture.engine.rules_query().effect(id).is_none());
        assert!(fixture.engine.batches()[before_cleanup..].iter().flat_map(|batch| &batch.events)
            .any(|event| matches!(&event.kind, MagicEventKind::EffectRemoved { effect, .. } if *effect == id)));
    }
}

fn commit_following_duration_effect(fixture: &mut DurationFixture) {
    use super::super::{effect_creation, evaluator::ProgramEffect};
    let (ability, ended) = evaluated_duration_effect(fixture);
    let mut continuing = ended.clone();
    let ProgramEffect::CreateContinuousEffect { duration, .. } = &mut continuing else {
        unreachable!()
    };
    *duration = vizier_rules::DurationKind::UntilEndOfTurn;
    let engine = &mut fixture.engine;
    let before = engine.state.clone();
    let expected = engine.state.effects().next_ids(1).unwrap()[0];
    let count =
        effect_creation::created_effect_count(&*engine, &[ended.clone(), continuing.clone()])
            .unwrap();
    let mut ids = engine.state.effects().next_ids(count).unwrap().into_iter();
    let mut mutations = Vec::new();
    for (index, effect) in [ended, continuing].into_iter().enumerate() {
        effect_creation::push_created_effect(
            &*engine,
            &mut ids,
            &ability.source,
            &ability,
            effect,
            &mut mutations,
        )
        .unwrap();
        if index == 0 {
            assert!(
                mutations.is_empty(),
                "ended request emits no creation event"
            );
            assert_eq!(
                ids.as_slice()[0],
                expected,
                "first identity remains available"
            );
            assert_eq!(
                engine.state, before,
                "ended request cannot mutate the arena"
            );
        }
    }
    let [MagicEventKind::EffectCreated(effect)] = mutations.as_slice() else {
        panic!("exactly one committed creation")
    };
    assert_eq!(effect.id, expected);
    assert!(matches!(effect.duration, Duration::UntilEndOfTurn(_)));
    let batch = engine.batches().len();
    super::committed(&engine.commit(
        super::meta(engine, A, engine.state.revision.0 + 1),
        RulesSource::Object(ability.source),
        mutations,
    ));
    assert_eq!(created_since(engine, batch).len(), 1);
    assert_duration_boundary(engine, before, batch);
}

fn condition_durations() -> [vizier_content_magic_compiler::EffectDuration; 3] {
    use vizier_rules::{
        DurationCharacteristic::Power,
        DurationComparison::LessThanOrEqual,
        DurationCondition,
        DurationObject::{Affected, Source},
        DurationPlayer::EffectController,
    };
    [
        DurationCondition::ObjectControlledBy {
            object: Source,
            player: EffectController,
        },
        DurationCondition::CompareCharacteristics {
            left_object: Affected,
            left: Power,
            comparison: LessThanOrEqual,
            right_object: Source,
            right: Power,
        },
        DurationCondition::ObjectControlledBy {
            object: Affected,
            player: EffectController,
        },
    ]
    .map(|condition| {
        vizier_content_magic_compiler::EffectDuration::WhileConditions(vec![condition])
    })
}

fn control_duration_fixture(
    cost: &str,
    duration: vizier_content_magic_compiler::EffectDuration,
) -> DurationFixture {
    const SUPPLY: &str = "00000000-0000-4000-8000-000000009833";
    let source = duration_source(
        DEVICE,
        "Generic Conditional Keeper",
        "Artifact Creature — Bear",
        &format!(
            "{{1}}{cost}: Gain control of target artifact for as long as you control this artifact."
        ),
    );
    let witness = duration_source(
        WITNESS,
        "Generic Conditional Relic",
        "Artifact Creature — Bear",
        "",
    );
    let mut supply = duration_source(SUPPLY, "Generic Mana Supply", "Land", "{T}: Add {C}.");
    supply.mana_cost = None;
    let pack = if duration == condition_durations()[0] {
        CardPack::from_sources(vec![source, witness, supply])
            .expect("source-control Oracle compilation")
    } else {
        // Comparison-only and affected-only variants share the typed compiler;
        // no additional Oracle grammar is needed to exercise their duration.
        conditional_duration_pack(
            source,
            vec![witness, supply],
            duration,
            vizier_content_magic_compiler::EffectSpec::SetController {
                recipient: vizier_content_magic_compiler::EffectRecipient::Target,
                controller: vizier_content_magic_compiler::EffectPlayer::AbilityController,
            },
            Vec::new(),
        )
    };
    let device = pack.id_for_oracle(DEVICE).unwrap();
    let witness = pack.id_for_oracle(WITNESS).unwrap();
    let supply = pack.id_for_oracle(SUPPLY).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"control-duration"),
        [59; 32],
        pack,
        [(A, vec![device, device, supply]), (B, vec![witness; 5])],
        3,
    )
    .unwrap();
    engine.set_execution_mode(super::ExecutionMode::Production);
    let before = engine.state.clone();
    let batch = engine.batches().len();
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(B)));
    let setup = [
        (object_in(&engine, Some(A), ZoneKind::Hand, DEVICE), A),
        (hand[0], B),
        (hand[1], B),
        (object_in(&engine, Some(A), ZoneKind::Hand, SUPPLY), A),
    ];
    // Setup uses the production zone planner and reducer. Activation and
    // resolution below use normal commands with the compiled source ability.
    let requests = setup
        .into_iter()
        .map(|(object, controller)| {
            super::super::zone_move::plan(
                &engine,
                &crate::state::TargetRef::Object(object),
                engine.location(ZoneKind::Battlefield, None),
                controller,
            )
            .unwrap()
            .unwrap()
        })
        .collect::<Vec<_>>();
    let zone_batch = engine.zone_batch(&requests).unwrap();
    let deployed = zone_batch
        .transitions
        .iter()
        .map(|transition| transition.successors[0].object.id)
        .collect::<Vec<_>>();
    let mut meta = super::meta(&engine, A, engine.state.revision.0 + 1);
    meta.origin = crate::CommandOrigin::System;
    super::committed(&engine.commit(
        meta,
        RulesSource::Rule(crate::state::RuleTag(997)),
        vec![MagicEventKind::ZoneChanged(zone_batch)],
    ));
    send_duration_command(
        &mut engine,
        crate::MagicCommand::ActivateManaAbility {
            activation: crate::ManaAbilityActivation {
                source: deployed[3],
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    assert_duration_boundary(&engine, before, batch);
    let fixture = DurationFixture {
        engine,
        source: deployed[0],
        target: deployed[1],
        other: deployed[2],
    };
    assert_control_duration(&fixture, B);
    fixture
}

fn assert_control_duration(fixture: &DurationFixture, controller: PlayerId) {
    for (object, expected) in [(fixture.target, controller), (fixture.other, B)] {
        assert_eq!(
            fixture.engine.rules_query().controller(object),
            Some(expected)
        );
    }
    assert_duration_creatures(fixture, 2);
}

#[test]
fn departed_source_condition_durations_create_no_effect_and_replay() {
    for duration in condition_durations() {
        for (cost, zone) in source_costs() {
            let mut fixture = control_duration_fixture(cost, duration.clone());
            activate_duration(&mut fixture);
            assert_departed_tap_state(&fixture, zone, false);
            assert_control_duration(&fixture, B);
            assert_stale_duration_reference(&fixture);
            let before = fixture.engine.state.effects().snapshot();
            let batch = fixture.engine.batches().len();
            resolve_absent_duration(&mut fixture);
            assert_control_duration(&fixture, B);
            advance_duration_cleanup(&mut fixture, 2);
            assert_control_duration(&fixture, B);
            assert!(created_since(&fixture.engine, batch).is_empty());
            assert_eq!(fixture.engine.state.effects().snapshot(), before);
        }
    }
    let mut fixture = control_duration_fixture("", condition_durations()[0].clone());
    activate_duration(&mut fixture);
    assert!(matches!(
        &fixture.engine.rules_query().object(fixture.source).unwrap().role,
        crate::state::ObjectRole::Permanent(permanent) if !permanent.tapped
    ));
    let expected = fixture.engine.state.effects().next_ids(1).unwrap()[0];
    let batch = fixture.engine.batches().len();
    resolve_duration_stack(&mut fixture.engine);
    assert_control_duration(&fixture, A);
    let effects = created_since(&fixture.engine, batch);
    assert_eq!(effects.len(), 1);
    assert_eq!(effects[0].id, expected);
    assert_eq!(
        effects[0].duration,
        Duration::WhileSource(ObjectReference::Live(fixture.source))
    );
    assert!(fixture.engine.stack_objects().is_empty());
    advance_duration_cleanup(&mut fixture, 2);
    assert_control_duration(&fixture, A);
}

#[test]
fn ended_condition_duration_noop_preserves_identity_for_following_creation() {
    for duration in condition_durations() {
        for (cost, zone) in source_costs() {
            let mut fixture = control_duration_fixture(cost, duration.clone());
            activate_duration(&mut fixture);
            assert_departed_tap_state(&fixture, zone, false);
            commit_following_duration_effect(&mut fixture);
            assert_control_duration(&fixture, A);
            let before = fixture.engine.state.effects().snapshot();
            let batch = fixture.engine.batches().len();
            resolve_absent_duration(&mut fixture);
            assert_control_duration(&fixture, A);
            assert_eq!(fixture.engine.state.effects().snapshot(), before);
            advance_duration_cleanup(&mut fixture, 2);
            assert_control_duration(&fixture, B);
            assert!(fixture.engine.stack_objects().is_empty());
            assert!(created_since(&fixture.engine, batch).is_empty());
        }
    }
}

fn precombat_flying_fixture(cost: &str) -> (DurationFixture, vizier_core::ObjectId) {
    const BLOCKER: &str = "00000000-0000-4000-8000-000000009834";
    let device = duration_source(
        DEVICE,
        "Generic Combat Wings",
        "Artifact",
        &format!("{{0}}, {{T}}{cost}: Target creature gains flying until end of combat."),
    );
    // Haste makes both attackers eligible on the setup turn without turn padding.
    let mut attacker = duration_source(
        WITNESS,
        "Generic Swift Creature",
        "Creature — Bear",
        "Haste",
    );
    attacker.keywords = vec!["Haste".into()];
    let mut blocker = duration_source(BLOCKER, "Generic Ground Guard", "Creature — Bear", "");
    blocker.power = Some("0".into());
    blocker.toughness = Some("4".into());
    let probe = duration_source(
        SKY_PROBE,
        "Generic Sky Probe",
        "Artifact",
        "{0}: This artifact deals 1 damage to target creature with flying.",
    );
    let pack = CardPack::from_sources(vec![device, attacker, blocker, probe])
        .expect("Oracle compilation and full catalog admission");
    let [device, creature, blocker, probe] =
        [DEVICE, WITNESS, BLOCKER, SKY_PROBE].map(|oracle| pack.id_for_oracle(oracle).unwrap());
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"precombat-wings!"),
        [61; 32],
        pack,
        [
            (A, vec![device, creature, creature, probe]),
            (B, vec![blocker; 4]),
        ],
        4,
    )
    .unwrap();
    engine.set_execution_mode(super::ExecutionMode::Production);
    let before = engine.state.clone();
    let batch = engine.batches().len();
    let requests = [A, B]
        .into_iter()
        .flat_map(|player| {
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(player)))
                .iter()
                .copied()
                .map(move |object| (object, player))
        })
        .map(|(object, player)| {
            super::super::zone_move::plan(
                &engine,
                &crate::state::TargetRef::Object(object),
                engine.location(ZoneKind::Battlefield, None),
                player,
            )
            .unwrap()
            .unwrap()
        })
        .collect::<Vec<_>>();
    let setup = engine.zone_batch(&requests).unwrap();
    let mut meta = super::meta(&engine, A, engine.state.revision.0 + 1);
    meta.origin = crate::CommandOrigin::System;
    super::committed(&engine.commit(
        meta,
        RulesSource::Rule(crate::state::RuleTag(997)),
        vec![MagicEventKind::ZoneChanged(setup)],
    ));
    assert_duration_boundary(&engine, before, batch);
    assert_precombat(&engine);
    let creatures = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let source = creatures
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(device))
        .unwrap();
    let attackers = creatures
        .iter()
        .copied()
        .filter(|object| engine.card_definition(*object) == Some(creature))
        .collect::<Vec<_>>();
    let blocker = creatures
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(blocker))
        .unwrap();
    let fixture = DurationFixture {
        engine,
        source,
        target: attackers[0],
        other: attackers[1],
    };
    assert_flying(&fixture, false);
    (fixture, blocker)
}

fn assert_precombat(engine: &MagicEngine) {
    assert_eq!(
        engine.active_flow().turn.phase,
        crate::state::PhaseKind::PrecombatMain
    );
    assert_eq!(engine.active_flow().turn.step, None);
    assert!(engine.active_flow().combat.is_none());
}

fn assert_flying(fixture: &DurationFixture, target_has_flying: bool) {
    let engine = &fixture.engine;
    let flying = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .unwrap();
    for (object, expected) in [(fixture.target, target_has_flying), (fixture.other, false)] {
        assert_eq!(
            engine
                .current_characteristics(object)
                .unwrap()
                .keywords
                .contains(&flying),
            expected
        );
    }
    assert_duration_creatures(fixture, 2);
}

fn assert_no_combat_removal(engine: &MagicEngine, batch: usize, id: EffectId) {
    assert!(
        engine.rules_query().effect(id).is_some(),
        "effect remains allocated"
    );
    assert!(!engine.batches()[batch..].iter().flat_map(|batch| &batch.events)
        .any(|event| matches!(&event.kind, MagicEventKind::EffectRemoved { effect, .. } if *effect == id)));
}

fn resolve_precombat_flying(fixture: &mut DurationFixture, sacrificed: bool) -> EffectId {
    use crate::state::{AffectedSetPolicy, ObjectRole};
    assert_precombat(&fixture.engine);
    let batch = fixture.engine.batches().len();
    activate_duration(fixture);
    assert_precombat(&fixture.engine);
    if sacrificed {
        assert_departed(fixture, ZoneKind::Graveyard);
    } else {
        assert!(
            matches!(&fixture.engine.rules_query().object(fixture.source).unwrap().role,
            ObjectRole::Permanent(permanent) if permanent.tapped)
        );
    }
    let stack = *fixture.engine.stack_objects().last().unwrap();
    let ObjectRole::StackAbility(ability) =
        &fixture.engine.rules_query().object(stack).unwrap().role
    else {
        panic!("activated stack ability")
    };
    let ability = ability.clone();
    assert_eq!(ability.controller, A);
    if !sacrificed {
        assert_eq!(ability.source, ObjectReference::Live(fixture.source));
    }
    let turn = TurnIdRef {
        game: fixture.engine.state.active_game_id(),
        flow: fixture.engine.active_flow_id(),
        turn: fixture.engine.active_flow().turn.turn,
    };
    let expected_id = fixture.engine.state.effects().next_ids(1).unwrap()[0];
    assert!(created_since(&fixture.engine, batch).is_empty());
    resolve_duration_stack(&mut fixture.engine);
    let engine = &fixture.engine;
    assert_precombat(engine);
    assert_flying(fixture, true);
    assert!(engine.stack_objects().is_empty());
    let effects = created_since(engine, batch);
    assert_eq!(
        effects.len(),
        1,
        "exactly one creation across activation and resolution"
    );
    let effect = effects[0];
    assert_eq!(effect.id, expected_id);
    assert_eq!(effect.duration, Duration::UntilEndOfCombat(turn));
    assert_eq!(effect.controller, Some(A));
    assert_eq!(effect.program, ability.program);
    let EffectKind::Continuous(continuous) = &effect.kind else {
        panic!("continuous keyword grant")
    };
    assert_eq!(
        continuous.affected,
        AffectedSetPolicy::Locked(vec![ObjectReference::Live(fixture.target)])
    );
    assert_eq!(continuous.parts.len(), 1);
    assert_eq!(continuous.parts[0].layer, ContinuousLayer::Ability);
    assert!(continuous.duration_conditions.is_empty());
    // The effect belongs to the resolving ability; its LKI retains the printed
    // source incarnation, including the real sacrifice and tap costs.
    let stored = engine.rules_query().effect(effect.id).unwrap();
    let RulesSource::Object(reference) = &stored.source else {
        panic!("ability provenance")
    };
    let object = engine.rules_query().reference_object(reference).unwrap();
    assert_eq!(object.id, stack);
    let ObjectRole::StackAbility(retained) = &object.role else {
        panic!("retained resolving ability")
    };
    assert_eq!(retained.source, ability.source);
    assert_eq!(retained.definition, ability.definition);
    let source = engine
        .rules_query()
        .reference_object(&retained.source)
        .unwrap();
    assert_eq!(source.id, fixture.source);
    assert!(matches!(&source.role, ObjectRole::Permanent(permanent) if permanent.tapped));
    assert_no_combat_removal(engine, batch, effect.id);
    let id = effect.id;
    assert_precombat_targeting(fixture);
    assert_no_combat_removal(&fixture.engine, batch, id);
    assert_eq!(
        created_without_damage_history(&fixture.engine, batch).len(),
        1
    );
    id
}

fn assert_precombat_targeting(fixture: &mut DurationFixture) {
    use crate::{MagicCommand, MagicOutcome, Target, TargetSelection};
    let engine = &mut fixture.engine;
    let before = engine.state.clone();
    let batch = engine.batches().len();
    let source = object_in(engine, None, ZoneKind::Battlefield, SKY_PROBE);
    let id = engine.state.revision.0 + 1;
    let outcome = engine.submit(
        super::meta(engine, A, id),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("flying-filtered target choice: {outcome:?}")
    };
    assert_eq!(decision.groups.len(), 1);
    assert_eq!(
        decision.groups[0].legal_targets,
        vec![Target::Object(fixture.target)]
    );
    assert!(
        decision
            .choose_single(Target::Object(fixture.other))
            .is_none()
    );
    let rejected = engine.submit(
        super::meta(engine, A, id),
        MagicCommand::ChooseTargets {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            groups: vec![TargetSelection {
                group_id: decision.groups[0].id,
                targets: vec![Target::Object(fixture.other)],
                divisions: Vec::new(),
            }],
        },
    );
    assert_eq!(
        rejected,
        MagicOutcome::Rejected(crate::CommandRejection::IllegalTargetDecision)
    );
    assert_eq!(engine.state, before);
    assert_eq!(engine.batches().len(), batch);
    super::committed(
        &engine.submit(
            super::meta(engine, A, id),
            decision
                .choose_single(Target::Object(fixture.target))
                .unwrap(),
        ),
    );
    assert_duration_boundary(engine, before, batch);
    resolve_duration_stack(engine);
    for (object, expected) in [(fixture.target, 1), (fixture.other, 0)] {
        let crate::state::ObjectRole::Permanent(permanent) =
            &engine.rules_query().object(object).unwrap().role
        else {
            panic!("creature")
        };
        assert_eq!(permanent.damage.marked.get(), expected);
    }
    assert_precombat(engine);
    assert_flying(fixture, true);
}

fn pass_to_combat_boundary(
    engine: &mut MagicEngine,
    phase: crate::state::PhaseKind,
    step: Option<crate::state::StepKind>,
) {
    let before = engine.state.clone();
    let batch = engine.batches().len();
    for _ in 0..12 {
        if engine.active_flow().turn.phase == phase && engine.active_flow().turn.step == step {
            assert_duration_boundary(engine, before, batch);
            return;
        }
        assert!(
            engine.priority_holder().is_some(),
            "unexpected combat decision"
        );
        send_duration_command(engine, crate::MagicCommand::PassPriority);
    }
    panic!("combat boundary not reached");
}

fn precombat_flying_lifecycle(sacrificed: bool) {
    use crate::state::{PhaseKind, StepKind};
    let cost = if sacrificed {
        ", Sacrifice this artifact"
    } else {
        ""
    };
    let (mut fixture, blocker) = precombat_flying_fixture(cost);
    let id = resolve_precombat_flying(&mut fixture, sacrificed);
    let resolution_batch = fixture.engine.batches().len();
    pass_to_combat_boundary(
        &mut fixture.engine,
        PhaseKind::Combat,
        Some(StepKind::DeclareAttackers),
    );
    assert_flying(&fixture, true);
    send_duration_command(
        &mut fixture.engine,
        crate::MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![fixture.target, fixture.other],
            defender: B,
            bands: Vec::new(),
        },
    );
    pass_to_combat_boundary(
        &mut fixture.engine,
        PhaseKind::Combat,
        Some(StepKind::DeclareBlockers),
    );
    assert_flying(&fixture, true);
    assert_no_combat_removal(&fixture.engine, resolution_batch, id);
    let engine = &mut fixture.engine;
    let before = engine.state.clone();
    let batch = engine.batches().len();
    let command_id = engine.state.revision.0 + 1;
    let rejected = engine.submit(
        super::meta(engine, B, command_id),
        crate::MagicCommand::DeclareBlockers {
            blocks: vec![crate::BlockAssignment {
                blocker,
                attacker: fixture.target,
            }],
        },
    );
    assert_eq!(
        rejected,
        crate::MagicOutcome::Rejected(crate::CommandRejection::IllegalBlocker)
    );
    assert_eq!(engine.state, before);
    assert_eq!(engine.batches().len(), batch);
    // Use a fresh command identity after the rejected declaration.
    super::committed(&engine.submit(
        super::meta(engine, B, command_id + 1),
        crate::MagicCommand::DeclareBlockers {
            blocks: vec![crate::BlockAssignment {
                blocker,
                attacker: fixture.other,
            }],
        },
    ));
    assert_duration_boundary(engine, before, batch);
    assert_flying(&fixture, true);
    pass_to_combat_boundary(
        &mut fixture.engine,
        PhaseKind::Combat,
        Some(StepKind::EndOfCombat),
    );
    assert_flying(&fixture, true);
    assert_no_combat_removal(&fixture.engine, resolution_batch, id);
    let expiry_batch = fixture.engine.batches().len();
    pass_to_combat_boundary(&mut fixture.engine, PhaseKind::PostcombatMain, None);
    assert_flying(&fixture, false);
    assert!(fixture.engine.active_flow().combat.is_none());
    assert!(fixture.engine.rules_query().effect(id).is_none());
    assert_eq!(fixture.engine.batches()[expiry_batch..].iter().flat_map(|batch| &batch.events)
        .filter(|event| matches!(&event.kind, MagicEventKind::EffectRemoved { effect, .. } if *effect == id)).count(), 1);
    assert!(created_without_damage_history(&fixture.engine, resolution_batch).is_empty());
}

#[test]
fn precombat_end_of_combat_live_source_creates_effect_and_replays() {
    let (mut fixture, _) = precombat_flying_fixture("");
    resolve_precombat_flying(&mut fixture, false);
    super::controller_change_trigger::assert_controller_change_trigger_lifecycle();
}

#[test]
fn precombat_end_of_combat_sacrificed_source_creates_effect_and_replays() {
    super::sacrificed_source_set_keyword::sacrificed_activated_source_grants_flying_to_its_controllers_creatures();
    let (mut fixture, _) = precombat_flying_fixture(", Sacrifice this artifact");
    resolve_precombat_flying(&mut fixture, true);
}

#[test]
fn precombat_end_of_combat_live_source_controls_blocking_and_expires() {
    precombat_flying_lifecycle(false);
}

#[test]
fn precombat_end_of_combat_sacrificed_source_controls_blocking_and_expires() {
    precombat_flying_lifecycle(true);
}

#[test]
fn end_of_combat_duration_uses_referenced_game_flow_and_turn() {
    use crate::state::{FlowId, GameInstanceId, TurnId};
    let (mut fixture, _) = precombat_flying_fixture("");
    let id = resolve_precombat_flying(&mut fixture, false);
    let Duration::UntilEndOfCombat(reference) =
        fixture.engine.rules_query().effect(id).unwrap().duration
    else {
        panic!("scoped combat deadline")
    };
    for (candidate, expected) in [
        (reference, true),
        (
            TurnIdRef {
                game: GameInstanceId::from_index(u32::MAX),
                ..reference
            },
            false,
        ),
        (
            TurnIdRef {
                flow: FlowId::from_parts(u32::MAX, 1),
                ..reference
            },
            false,
        ),
        (
            TurnIdRef {
                flow: FlowId::from_parts(reference.flow.slot, reference.flow.generation + 1),
                ..reference
            },
            false,
        ),
        (
            TurnIdRef {
                turn: TurnId(reference.turn.0 + 1),
                ..reference
            },
            false,
        ),
        (
            TurnIdRef {
                turn: TurnId(reference.turn.0 - 1),
                ..reference
            },
            false,
        ),
    ] {
        let duration = Duration::UntilEndOfCombat(candidate);
        assert_eq!(
            crate::state::duration_active(&fixture.engine.state, &duration),
            expected
        );
        assert_eq!(
            fixture.engine.rules_query().duration_active(&duration),
            expected
        );
    }
    advance_duration_cleanup(&mut fixture, 2);
    assert!(!crate::state::duration_active(
        &fixture.engine.state,
        &Duration::UntilEndOfCombat(reference)
    ));
    assert_flying(&fixture, false);
    assert!(fixture.engine.rules_query().effect(id).is_none());
}
