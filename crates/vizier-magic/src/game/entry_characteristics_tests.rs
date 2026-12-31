use super::*;
use crate::state::ModeId;

const PRIMAL_CLAY: &str = "00000000-0000-4000-8000-000000000174";
const SHAPESHIFTER: &str = "82a6d89d-9215-4540-b7d5-26cdd6afb05b";
const ENTRY_CHARACTERISTICS_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000174","name":"Malleable Test Construct","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Shapeshifter","oracle_text":"As this creature enters, it becomes your choice of a 3/3 artifact creature, a 2/2 artifact creature with flying, or a 1/6 Wall artifact creature with defender in addition to its other types. (A creature with defender can't attack.)","power":"*","toughness":"*"}"#,
    "\n",
    r#"{"oracle_id":"82a6d89d-9215-4540-b7d5-26cdd6afb05b","name":"Shapeshifter","layout":"normal","mana_cost":"{6}","type_line":"Artifact Creature — Shapeshifter","oracle_text":"As this creature enters, choose a number between 0 and 7.\nAt the beginning of your upkeep, you may choose a number between 0 and 7.\nShapeshifter's power is equal to the last chosen number and its toughness is equal to 7 minus that number.","power":"*","toughness":"7-*"}"#,
);

fn engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(ENTRY_CHARACTERISTICS_CARDS)
        .expect("entry-characteristics card pack");
    let construct = pack.id_for_oracle(PRIMAL_CLAY).expect("construct");
    MagicEngine::new_with_opening_hands(
        MatchId(*b"entry-profiles!!"),
        [24; 32],
        pack,
        [
            (PlayerId(1), vec![construct]),
            (PlayerId(2), vec![construct]),
        ],
        1,
    )
    .expect("engine")
}

fn shapeshifter_engine() -> MagicEngine {
    let pack =
        CardPack::from_json_lines(ENTRY_CHARACTERISTICS_CARDS).expect("stored-integer card pack");
    let shapeshifter = pack.id_for_oracle(SHAPESHIFTER).expect("Shapeshifter");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"entry-number----"),
        [25; 32],
        pack,
        [
            (PlayerId(1), vec![shapeshifter; 10]),
            (PlayerId(2), vec![shapeshifter; 10]),
        ],
        1,
    )
    .expect("engine");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("root game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .unlimited_mana = true;
    engine.initial_state = crate::game::share_state(engine.state.clone());
    engine
}

fn stored_designations(
    values: &[(
        crate::state::DesignationKindId,
        u16,
        crate::state::TypedValue,
    )],
) -> crate::state::DesignationSet {
    values
        .iter()
        .enumerate()
        .map(
            |(index, (kind, slot, value))| crate::state::DesignationState {
                id: crate::state::DesignationOccurrenceId(u64::try_from(index).unwrap()),
                kind: *kind,
                slot: *slot,
                value: value.clone(),
                source: RulesSource::Rule(RuleTag(1)),
                created_at: Timestamp(0),
                duration: Duration::Permanent,
            },
        )
        .collect()
}

#[test]
fn stored_integer_queries_and_characteristics_share_last_matching_value() {
    use crate::game::evaluator::RuntimeQueries;
    use crate::state::{CHOSEN_INTEGER_DESIGNATION as INTEGER, DesignationKindId, TypedValue};

    let mut engine = shapeshifter_engine();
    let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SHAPESHIFTER);
    let reference = ObjectReference::Live(object);
    assert_eq!(
        engine.rules_query().object_stored_integer(&reference, 0, 9),
        Some(9)
    );
    assert_eq!(
        engine.current_characteristics(object).unwrap().power,
        Some(0.into())
    );
    for value in [-4, 0, 6] {
        engine
            .state
            .objects_mut()
            .get_mut(object)
            .unwrap()
            .designations = stored_designations(&[
            (INTEGER, 0, TypedValue::Integer(3.into())),
            (INTEGER, 0, TypedValue::Integer(value.into())),
            (INTEGER, u16::MAX, TypedValue::Integer(11.into())),
            (
                DesignationKindId(u32::MAX),
                0,
                TypedValue::Integer(99.into()),
            ),
            (INTEGER, 0, TypedValue::Player(PlayerId(1))),
        ])
        .into();
        assert_eq!(
            engine.rules_query().object_stored_integer(&reference, 0, 9),
            Some(value)
        );
        assert_eq!(
            engine.rules_query().object_stored_integer(&reference, 1, 9),
            Some(9)
        );
        assert_eq!(
            engine
                .rules_query()
                .object_stored_integer(&reference, i64::from(u16::MAX), 9),
            Some(11)
        );
        let characteristics = crate::state::derive_characteristics(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            object,
        )
        .unwrap();
        assert_eq!(characteristics.power, Some(value.into()));
        assert_eq!(characteristics.toughness, Some((7 - value).into()));
    }
    engine
        .state
        .objects_mut()
        .get_mut(object)
        .unwrap()
        .designations = stored_designations(&[
        (INTEGER, 1, TypedValue::Integer(11.into())),
        (
            DesignationKindId(u32::MAX),
            0,
            TypedValue::Integer(99.into()),
        ),
        (INTEGER, 0, TypedValue::Player(PlayerId(1))),
    ])
    .into();
    assert_eq!(
        engine.rules_query().object_stored_integer(&reference, 0, 9),
        Some(9)
    );
    let characteristics = crate::state::derive_characteristics(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        object,
    )
    .unwrap();
    assert_eq!(characteristics.power, Some(0.into()));
    assert_eq!(characteristics.toughness, Some(7.into()));
}

#[test]
fn stored_integer_queries_preserve_snapshot_and_invalid_reference_contracts() {
    use crate::game::evaluator::RuntimeQueries;
    use crate::state::{CHOSEN_INTEGER_DESIGNATION, LastKnownId, TypedValue};

    let mut engine = shapeshifter_engine();
    let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SHAPESHIFTER);
    engine
        .state
        .objects_mut()
        .get_mut(object)
        .unwrap()
        .designations =
        stored_designations(&[(CHOSEN_INTEGER_DESIGNATION, 0, TypedValue::Integer(6.into()))])
            .into();
    let mut snapshot = crate::state::capture_object_information(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        engine.state.objects().get(object).unwrap(),
        EventSeq(0),
        LastKnownId::from_index(0),
    )
    .unwrap();
    snapshot.id = LastKnownId::from_index(u32::try_from(engine.state.last_known.len()).unwrap());
    let snapshot_id = std::sync::Arc::make_mut(&mut engine.state.last_known)
        .insert(snapshot)
        .unwrap();
    engine
        .state
        .objects_mut()
        .get_mut(object)
        .unwrap()
        .designations
        .clear();
    let snapshot = ObjectReference::LastKnown(snapshot_id);
    assert_eq!(
        engine.rules_query().object_stored_integer(&snapshot, 0, 9),
        Some(6)
    );
    assert_eq!(
        engine.rules_query().object_stored_integer(&snapshot, 1, 9),
        Some(9)
    );
    assert_eq!(
        engine
            .rules_query()
            .object_stored_integer(&ObjectReference::Live(object), 0, 9),
        Some(9)
    );
    for reference in [ObjectReference::Live(object), snapshot] {
        for slot in [i64::MIN, -1, i64::from(u16::MAX) + 1, i64::MAX] {
            assert_eq!(
                engine
                    .rules_query()
                    .object_stored_integer(&reference, slot, 9),
                None
            );
        }
    }
    for reference in [
        ObjectReference::Live(ObjectId::from_parts(u32::MAX, 1)),
        ObjectReference::LastKnown(LastKnownId::from_index(u32::MAX)),
    ] {
        assert_eq!(
            engine.rules_query().object_stored_integer(&reference, 0, 9),
            None
        );
    }
}

fn advance_to_stored_integer_upkeep(engine: &mut MagicEngine, command: &mut u64, player: PlayerId) {
    loop {
        if engine.active_player() == Some(player)
            && engine.active_flow().turn.step == Some(StepKind::Upkeep)
            && !engine.stack_objects().is_empty()
            && matches!(engine.active_flow().priority, PriorityState::Window { .. })
        {
            return;
        }
        let active = engine.active_player().expect("active player");
        match engine.active_flow().priority {
            PriorityState::Window { holder, .. } => pass(engine, holder, command),
            PriorityState::TriggerPlacement { .. } => panic!("unexpected trigger placement"),
            PriorityState::Unavailable => match engine.active_flow().turn.step {
                Some(StepKind::DeclareAttackers) => submit(
                    engine,
                    active,
                    command,
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender: engine.next_player(active),
                        bands: Vec::new(),
                    },
                ),
                Some(StepKind::DeclareBlockers) => submit(
                    engine,
                    engine.next_player(active),
                    command,
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                step => panic!("unexpected unavailable priority at {step:?}"),
            },
        }
    }
}

fn pending_stored_integer_upkeep(
    engine: &mut MagicEngine,
    command: &mut u64,
) -> crate::PendingVariableDecision {
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("upkeep priority");
    };
    pass(engine, holder, command);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second upkeep priority");
    };
    let outcome = engine.submit(meta(engine, holder, *command), MagicCommand::PassPriority);
    let MagicOutcome::SuspendedVariables(decision) = outcome else {
        panic!("stored integer upkeep choice: {outcome:?}");
    };
    decision
}

#[test]
fn entry_profile_choice_establishes_copiable_power_toughness_and_keyword() {
    let mut engine = engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, PRIMAL_CLAY);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: spell },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    let outcome = engine.submit(
        meta(&engine, PlayerId(2), command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedModes(decision) = outcome else {
        panic!("entry profile choice: {outcome:?}");
    };
    assert_eq!(decision.modes, [ModeId(1), ModeId(2), ModeId(3)]);

    committed(&engine.submit(
        meta(&engine, PlayerId(1), command),
        decision.choose_one(ModeId(2)).expect("flying profile"),
    ));
    let permanent = object_in(&engine, None, ZoneKind::Battlefield, PRIMAL_CLAY);
    let values = engine
        .current_characteristics(permanent)
        .expect("construct characteristics");
    assert_eq!(values.power.map(vizier_core::CheckedI64::get), Some(2));
    assert_eq!(values.toughness.map(vizier_core::CheckedI64::get), Some(2));
    let flying = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .expect("flying keyword");
    assert!(values.keywords.contains(&flying));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn entry_integer_choice_establishes_independent_power_and_toughness_axes() {
    crate::game::tribute::tests::opponent_settles_tribute_before_spell_and_effect_entry();
    crate::game::riot::tests::choices_and_repeated_instances_apply_before_spell_and_effect_entry();
    let mut engine = shapeshifter_engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SHAPESHIFTER);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: spell },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    let outcome = engine.submit(
        meta(&engine, PlayerId(2), command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedVariables(decision) = outcome else {
        panic!("entry integer choice: {outcome:?}");
    };
    assert_eq!(decision.variables.len(), 1);
    assert_eq!(decision.variables[0].minimum, vizier_core::CheckedI64::ZERO);
    assert_eq!(
        decision.variables[0].maximum,
        vizier_core::CheckedI64::new(7)
    );

    assert!(matches!(
        engine.submit(meta(&engine, PlayerId(1), command), decision.cancel(),),
        MagicOutcome::Rejected(CommandRejection::IllegalVariableDecision)
    ));
    committed(
        &engine.submit(
            meta(&engine, PlayerId(1), command),
            decision
                .choose_x(vizier_core::CheckedI64::new(2))
                .expect("number in range"),
        ),
    );

    let permanent = object_in(&engine, None, ZoneKind::Battlefield, SHAPESHIFTER);
    let values = engine
        .current_characteristics(permanent)
        .expect("Shapeshifter characteristics");
    assert_eq!(values.power.map(vizier_core::CheckedI64::get), Some(2));
    assert_eq!(values.toughness.map(vizier_core::CheckedI64::get), Some(5));
    assert_eq!(
        engine
            .state
            .objects()
            .get(permanent)
            .expect("permanent")
            .designations[0]
            .slot,
        0
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn upkeep_integer_choice_updates_both_axes_and_can_be_declined() {
    let mut engine = shapeshifter_engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SHAPESHIFTER);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: spell },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    let MagicOutcome::SuspendedVariables(entry) = engine.submit(
        meta(&engine, PlayerId(2), command),
        MagicCommand::PassPriority,
    ) else {
        panic!("entry integer choice");
    };
    committed(
        &engine.submit(
            meta(&engine, PlayerId(1), command),
            entry
                .choose_x(vizier_core::CheckedI64::new(2))
                .expect("entry number"),
        ),
    );
    command += 1;
    let permanent = object_in(&engine, None, ZoneKind::Battlefield, SHAPESHIFTER);

    advance_to_stored_integer_upkeep(&mut engine, &mut command, PlayerId(1));
    let choice = pending_stored_integer_upkeep(&mut engine, &mut command);
    committed(
        &engine.submit(
            meta(&engine, PlayerId(1), command),
            choice
                .choose_x(vizier_core::CheckedI64::new(6))
                .expect("upkeep number"),
        ),
    );
    command += 1;
    let values = engine
        .current_characteristics(permanent)
        .expect("updated Shapeshifter");
    assert_eq!(values.power.map(vizier_core::CheckedI64::get), Some(6));
    assert_eq!(values.toughness.map(vizier_core::CheckedI64::get), Some(1));
    assert_eq!(
        engine
            .state
            .objects()
            .get(permanent)
            .expect("permanent")
            .designations
            .len(),
        1,
        "updating a slot replaces its prior value"
    );

    advance_to_stored_integer_upkeep(&mut engine, &mut command, PlayerId(1));
    let choice = pending_stored_integer_upkeep(&mut engine, &mut command);
    committed(&engine.submit(meta(&engine, PlayerId(1), command), choice.cancel()));
    let values = engine
        .current_characteristics(permanent)
        .expect("unchanged Shapeshifter");
    assert_eq!(values.power.map(vizier_core::CheckedI64::get), Some(6));
    assert_eq!(values.toughness.map(vizier_core::CheckedI64::get), Some(1));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}
