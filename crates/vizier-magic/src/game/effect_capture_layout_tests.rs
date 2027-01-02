use super::*;
#[path = "effect_capture_layout_protection_tests.rs"]
mod protection;

#[test]
fn scheduled_public_choices_and_colliding_tags_require_pinned_producers() {
    use vizier_rules::Operation;
    let pack = crate::game::test_support::supported_playtest_pack();
    let ability = pack.abilities(pack.id_for_name("Barbarian Guides").unwrap())[0];
    let program = pack
        .catalog()
        .program(ability.programs.resolution.unwrap())
        .unwrap();
    let values: Vec<TypedValue<(), ()>> = vec![
        TypedValue::Integer(i64::from(vizier_content_magic::LandType::Mountain.tag()).into()),
        TypedValue::Object(()),
    ];
    let boundary = scheduled::boundary(program, &values).unwrap();
    assert_eq!(
        boundary,
        vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End)
    );
    for land_type in vizier_content_magic::LandType::ALL {
        let values = [
            TypedValue::<(), ()>::Integer(i64::from(land_type.tag()).into()),
            TypedValue::Object(()),
        ];
        assert_eq!(scheduled::boundary(program, &values), Some(boundary));
    }
    for index in 0..program.operations.len() {
        let mut forged = program.clone();
        forged.operations.remove(index);
        assert!(scheduled::boundary(&forged, &values).is_none());
    }
    let mut forged = program.clone();
    if let Some(Operation::Select { maximum, .. }) = forged
        .operations
        .iter_mut()
        .find(|operation| matches!(operation, Operation::Select { .. }))
    {
        *maximum = 6;
    } else {
        panic!("producer");
    }
    assert!(scheduled::boundary(&forged, &values).is_none());
    let mut wrong = values.clone();
    wrong[0] = TypedValue::Integer(i64::MAX.into());
    assert!(scheduled::boundary(program, &wrong).is_none());
    let titan = pack.abilities(pack.id_for_name("Mountain Titan").unwrap())[0];
    let tag = super::super::schedule::CATALOG_SPELL_CAST_SCHEDULE;
    assert_eq!(tag, super::super::prevention::COUNTER_RIDER_SCHEDULE);
    assert!(delayed_trigger_captures_disclosable(
        pack.catalog(),
        titan.programs.resolution.unwrap(),
        tag,
        &[] as &[TypedValue]
    ));
    assert!(!delayed_trigger_captures_disclosable(
        pack.catalog(),
        ability.programs.resolution.unwrap(),
        tag,
        &[] as &[TypedValue]
    ));
    assert!(!delayed_trigger_captures_disclosable(
        pack.catalog(),
        titan.programs.resolution.unwrap(),
        tag,
        &[
            TypedValue::<(), ()>::Object(()),
            TypedValue::Integer(1.into())
        ]
    ));
}

#[test]
fn exile_query_layouts_require_exact_card_flags_and_typed_paid_mana() {
    use crate::state::{ObjectReference, PredicateId, RuleQueryKind};
    let card: TypedValue = TypedValue::Object(ObjectReference::Live(
        vizier_core::ObjectId::from_parts(13, 1),
    ));
    let mut query = RuleQueryEffect {
        kind: RuleQueryKind::Permission,
        query: super::super::library_top_exile::PLAY_EXILED_CARD,
        predicate: None,
        priority: 0,
    };
    assert!(query_captures_match(&query, std::slice::from_ref(&card)));
    assert!(!query_captures_match(&query, &[] as &[TypedValue]));
    assert!(!query_captures_match(&query, &[card.clone(), card.clone()]));
    query.query = super::super::linked_exile_mana::CAST_PERMISSION;
    assert!(query_captures_match(
        &query,
        &[TypedValue::Bool(true), card.clone()]
    ));
    assert!(!query_captures_match(
        &query,
        &[TypedValue::Bool(false), card.clone()]
    ));
    assert!(!query_captures_match(&query, std::slice::from_ref(&card)));
    query.query = super::super::linked_exile_mana::PAYMENT_NOTE;
    for mut head in [
        vec![TypedValue::Bool(false)],
        vec![TypedValue::Bool(true), card.clone()],
    ] {
        assert!(query_captures_match(&query, &head));
        for kind in 1..=6 {
            head.extend([
                TypedValue::Integer(kind.into()),
                TypedValue::Integer(2.into()),
            ]);
            assert!(query_captures_match(&query, &head));
        }
    }
    for denied in [
        vec![],
        vec![TypedValue::Bool(true)],
        vec![TypedValue::Bool(false), card],
        vec![TypedValue::Bool(false), TypedValue::Integer(1.into())],
        vec![
            TypedValue::Bool(false),
            TypedValue::Integer(7.into()),
            TypedValue::Integer(2.into()),
        ],
        vec![
            TypedValue::Bool(false),
            TypedValue::Integer(1.into()),
            TypedValue::Integer((-1).into()),
        ],
        vec![
            TypedValue::Bool(false),
            TypedValue::Player(vizier_core::PlayerId(1)),
            TypedValue::Integer(2.into()),
        ],
    ] {
        assert!(!query_captures_match(&query, &denied), "{denied:?}");
    }
    query.kind = RuleQueryKind::Restriction;
    assert!(query_layouts(&query).is_none());
    query.kind = RuleQueryKind::Permission;
    query.predicate = Some(PredicateId(1));
    assert!(query_layouts(&query).is_none());
    query.predicate = None;
    query.priority = 1;
    assert!(query_layouts(&query).is_none());
}

#[test]
fn scheduled_literals_require_their_complete_pinned_producer() {
    use vizier_rules::{Operation, QueryKind};
    let pack = crate::game::test_support::supported_playtest_pack();
    let ability = pack.abilities(pack.id_for_name("Updraft").unwrap())[0];
    let program = pack
        .catalog()
        .program(ability.programs.resolution.unwrap())
        .unwrap();
    // Updraft currently retains only its target. A reference alone does
    // not authorize disclosure of a scalar.
    let target = [TypedValue::<(), ()>::Object(())];
    assert!(scheduled::retained_boundary(program, &target).is_some());
    assert!(scheduled::boundary(program, &target).is_none());
    let followup = pack
        .catalog()
        .linked_ability_pair(ability.id)
        .and_then(|id| pack.catalog().ability(id))
        .unwrap();
    let native_captures = vec![TypedValue::Object(crate::state::ObjectReference::Live(
        vizier_core::ObjectId::from_parts(13, 1),
    ))];
    assert!(super::super::trigger_capture_schema::valid(
        followup,
        pack.catalog(),
        &native_captures
    ));
    let mut wrong_step = followup.clone();
    wrong_step.trigger.as_mut().unwrap().step = Some(vizier_content_magic::TriggerStep::End);
    assert!(!super::super::trigger_capture_schema::valid(
        &wrong_step,
        pack.catalog(),
        &native_captures
    ));
    let mut foreign = followup.clone();
    foreign.link.as_mut().unwrap().group += 1;
    assert!(!super::super::trigger_capture_schema::valid(
        &foreign,
        pack.catalog(),
        &native_captures
    ));
    // Exercise scalar disclosure with an explicit literal producer, so
    // the test does not depend on incidental constants of a printed card.
    let mut catalog = pack.catalog().clone();
    let id = ability.programs.resolution.unwrap();
    let producer = &mut catalog.programs[usize::try_from(id.index()).unwrap()];
    let literal = vizier_rules::Register::new(4, vizier_rules::ValueType::Int);
    producer.captures.push(vizier_rules::CaptureSpec {
        tag: 1,
        kind: vizier_rules::CaptureKind::ChosenValue,
        value_type: literal.value_type,
    });
    producer.operations.splice(
        2..2,
        [
            Operation::ConstInt {
                out: literal,
                value: 1,
            },
            Operation::Capture {
                capture_tag: 1,
                value: literal,
            },
        ],
    );
    let program = catalog.program(id).unwrap();
    let captures: Vec<TypedValue<(), ()>> =
        vec![TypedValue::Object(()), TypedValue::Integer(1.into())];
    let boundary = scheduled::boundary(program, &captures).unwrap();
    let kind = crate::game::schedule::schedule_event_kind(boundary);
    assert!(delayed_trigger_captures_disclosable(
        &catalog, id, kind, &captures,
    ));
    assert!(!delayed_trigger_captures_disclosable(
        &catalog,
        id,
        crate::state::RuleTag(0),
        &captures,
    ));
    for denied in [
        vec![],
        vec![captures[0].clone()],
        vec![captures[0].clone(), TypedValue::Integer(2.into())],
        vec![
            captures[0].clone(),
            TypedValue::Integer(1.into()),
            captures[0].clone(),
        ],
        vec![TypedValue::Integer(1.into()), TypedValue::Integer(1.into())],
    ] {
        assert!(scheduled::boundary(program, &denied).is_none());
    }
    let mut queried = program.clone();
    let constant = queried
        .operations
        .iter_mut()
        .find(|operation| matches!(operation, Operation::ConstInt { .. }))
        .unwrap();
    let Operation::ConstInt { out, .. } = constant else {
        unreachable!()
    };
    *constant = Operation::Query {
        out: *out,
        kind: QueryKind::TargetPower,
        inputs: vec![program.parameters[0]],
    };
    assert!(scheduled::boundary(&queried, &captures).is_none());
    let mut overwritten = program.clone();
    let capture_index = overwritten
        .operations
        .iter()
        .position(|operation| {
            matches!(operation, Operation::Capture { value, .. }
            if value.value_type == vizier_rules::ValueType::Int)
        })
        .unwrap();
    let Operation::Capture { value, .. } = overwritten.operations[capture_index] else {
        unreachable!()
    };
    overwritten.operations.insert(
        capture_index,
        Operation::ConstDuration {
            out: vizier_rules::Register::new(value.index, vizier_rules::ValueType::Duration),
            value: vizier_rules::DurationKind::UntilEndOfTurn,
        },
    );
    assert!(scheduled::boundary(&overwritten, &captures).is_none());
    let mut nested = program.clone();
    let constant = nested
        .operations
        .iter_mut()
        .find(|operation| matches!(operation, Operation::ConstInt { .. }))
        .unwrap();
    *constant = Operation::If {
        condition: vizier_rules::Register::new(99, vizier_rules::ValueType::Bool),
        then_operations: vec![constant.clone()],
        else_operations: vec![],
    };
    assert!(scheduled::boundary(&nested, &captures).is_none());
    let mut extra_tail = program.clone();
    extra_tail.operations.insert(
        extra_tail.operations.len() - 1,
        Operation::ConstInt {
            out: vizier_rules::Register::new(99, vizier_rules::ValueType::Int),
            value: 1,
        },
    );
    assert!(scheduled::boundary(&extra_tail, &captures).is_none());
    let mut undeclared = program.clone();
    undeclared.captures.pop();
    assert!(scheduled::boundary(&undeclared, &captures).is_none());
    let mut no_literal_capture = program.clone();
    no_literal_capture
        .captures
        .retain(|capture| capture.value_type != vizier_rules::ValueType::Int);
    no_literal_capture.operations.retain(|operation| {
        !matches!(operation, Operation::Capture { value, .. }
            if value.value_type == vizier_rules::ValueType::Int)
    });
    assert!(scheduled::boundary(&no_literal_capture, &captures[..1]).is_none());
    let mut wrong_ability = program.clone();
    wrong_ability
        .parameters
        .retain(|register| register.value_type != vizier_rules::ValueType::Ability);
    assert!(scheduled::boundary(&wrong_ability, &captures).is_none());
    let mut unscheduled = program.clone();
    unscheduled.operations.retain(|operation| {
        !matches!(
            operation,
            Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ScheduleProgram,
                ..
            }
        )
    });
    assert!(scheduled::boundary(&unscheduled, &captures).is_none());
}

#[test]
fn blocking_query_layouts_grant_only_the_registered_object_slot() {
    use crate::state::{RuleQueryKind, RuleTag};
    protection::assert_protection_layout();
    for tag in [
        super::super::unblockable::CANT_BE_BLOCKED_BY_WALLS,
        super::super::unblockable::CAN_ATTACK_AS_THOUGH_NO_DEFENDER,
    ] {
        let mut query = RuleQueryEffect {
            kind: RuleQueryKind::Restriction,
            query: tag,
            predicate: None,
            priority: 0,
        };
        let captures: Vec<TypedValue> = vec![TypedValue::Object(
            crate::state::ObjectReference::Live(vizier_core::ObjectId::from_parts(13, 1)),
        )];
        assert!(query_captures_match(&query, &captures));
        assert!(!query_captures_match(&query, &[] as &[TypedValue]));
        assert!(!query_captures_match(
            &query,
            &[TypedValue::<crate::state::ObjectReference>::Player(
                vizier_core::PlayerId(1)
            )]
        ));
        assert!(!query_captures_match(
            &query,
            &[captures[0].clone(), captures[0].clone()]
        ));
        query.kind = RuleQueryKind::Permission;
        assert!(query_layouts(&query).is_none());
        query.kind = RuleQueryKind::Restriction;
        query.query = RuleTag(u32::MAX);
        assert!(query_layouts(&query).is_none());
    }
}

#[test]
fn public_power_schedule_refuses_unexplained_integer_captures() {
    let pack = crate::CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/unlimited-playtest.vzc"
    )))
    .unwrap();
    let card = pack.id_for_name("Berserk").unwrap();
    let program = pack
        .abilities(card)
        .iter()
        .find(|ability| ability.kind == vizier_content_magic::AbilityKind::Spell)
        .and_then(|ability| ability.programs.resolution)
        .unwrap();
    let captures: Vec<TypedValue<(), ()>> = vec![
        TypedValue::Object(()),
        TypedValue::Integer(5.into()),
        TypedValue::Integer(0.into()),
    ];
    let admits = |program, kind, captures: &[TypedValue<(), ()>]| {
        delayed_trigger_captures_disclosable(pack.catalog(), program, kind, captures)
    };
    let end = super::super::schedule::NEXT_END_STEP_SCHEDULE;
    assert!(admits(program, end, &captures));
    assert!(!admits(
        vizier_content_magic::ProgramId::from_index(u32::MAX),
        end,
        &captures
    ));
    assert!(!admits(program, crate::state::RuleTag(0), &captures));
    let mut negative = captures.clone();
    negative[1] = TypedValue::Integer((-1).into());
    assert!(!admits(program, end, &negative));
    let mut nonzero = captures.clone();
    nonzero[2] = TypedValue::Integer(1.into());
    assert!(!admits(program, end, &nonzero));
    let mut unexplained = captures.clone();
    unexplained.push(TypedValue::Integer(1.into()));
    assert!(!admits(program, end, &unexplained));
    let mut producer = pack.catalog().program(program).unwrap().clone();
    let query = producer
        .operations
        .iter_mut()
        .find(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::Query {
                    kind: vizier_rules::QueryKind::TargetPower,
                    ..
                }
            )
        })
        .unwrap();
    let vizier_rules::Operation::Query { kind, .. } = query else {
        unreachable!()
    };
    *kind = vizier_rules::QueryKind::TargetToughness;
    assert!(vizier_content_magic::scheduled_target_power_boundary(&producer).is_none());
}

#[test]
fn announced_x_schedule_refuses_unbound_or_private_scalar_producers() {
    use vizier_rules::{Operation, ScheduleBoundaryKind, ScheduleStep, ValueType};
    let pack = crate::CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-00000000c107","name":"Generic Announced X Schedule","layout":"normal","mana_cost":"{X}{R}","type_line":"Instant","oracle_text":"Target attacking creature gets +X/+0 until end of turn.\nDraw a card at the beginning of the next turn's upkeep."}"#).unwrap();
    let ability = pack.abilities(pack.id_for_name("Generic Announced X Schedule").unwrap())[0];
    let program = pack
        .catalog()
        .program(ability.programs.resolution.unwrap())
        .unwrap();
    let values = |x: i64| {
        vec![
            TypedValue::<(), ()>::Object(()),
            TypedValue::Integer(x.into()),
            TypedValue::Integer(0.into()),
        ]
    };
    let boundary = ScheduleBoundaryKind::any(ScheduleStep::Upkeep);
    for x in [0_i64, 3, 9] {
        assert_eq!(chosen_pump::boundary(program, &values(x)), Some(boundary));
        assert!(delayed_trigger_captures_disclosable(
            pack.catalog(),
            ability.programs.resolution.unwrap(),
            crate::game::schedule::schedule_event_kind(boundary),
            &values(x)
        ));
    }
    assert!(chosen_pump::boundary(program, &values(-1_i64)).is_none());
    let mut wrong_zero = values(3_i64);
    wrong_zero[2] = TypedValue::Integer(1.into());
    assert!(chosen_pump::boundary(program, &wrong_zero).is_none());
    for mutation in 0..4 {
        let mut changed = program.clone();
        match mutation {
            0 => changed.parameters[2].value_type = ValueType::Player,
            1 => changed.captures[1].kind = vizier_rules::CaptureKind::LockedTarget,
            2 => {
                let Operation::Capture { value, .. } = &mut changed.operations[3] else {
                    panic!("chosen X capture");
                };
                *value = program.parameters[0];
            }
            3 => changed.operations.insert(
                0,
                Operation::Query {
                    out: program.parameters[2],
                    kind: vizier_rules::QueryKind::ObjectCounterCount,
                    inputs: vec![program.parameters[0]],
                },
            ),
            _ => unreachable!(),
        }
        assert!(
            chosen_pump::boundary(&changed, &values(3_i64)).is_none(),
            "mutation {mutation}"
        );
    }
}

#[test]
fn rebound_registration_requires_exact_successor_and_upkeep() {
    use crate::state::{DelayedTriggerEffect, SourceSnapshotPolicy};
    let pack = crate::CardPack::from_json_lines(super::super::rebound_tests::SOURCE).unwrap();
    let card = pack.id_for_name("Generic Rebound Renewal").unwrap();
    let ability = pack
        .abilities(card)
        .into_iter()
        .find(|ability| super::super::rebound::is_ability_for_catalog(pack.catalog(), ability))
        .expect("rebound ability");
    let program = ability.programs.resolution.unwrap();
    let event = super::super::schedule::schedule_event_kind(
        vizier_rules::ScheduleBoundaryKind::controller(vizier_rules::ScheduleStep::Upkeep),
    );
    let mut trigger = DelayedTriggerEffect {
        event_kind: event,
        ability: ability.id,
        predicate: None,
        source_policy: SourceSnapshotPolicy::LastKnownAtTrigger,
        cancellation_cost: None,
    };
    let captures = [TypedValue::<u32, ()>::Object(3)];
    assert!(delayed_registration_disclosable(
        pack.catalog(),
        program,
        &trigger,
        &captures
    ));
    assert!(registration_source_matches(
        pack.catalog(),
        program,
        &trigger,
        Some(&3),
        &captures
    ));
    assert!(!registration_source_matches(
        pack.catalog(),
        program,
        &trigger,
        Some(&4),
        &captures
    ));
    assert!(!delayed_registration_disclosable(
        pack.catalog(),
        program,
        &trigger,
        &[] as &[TypedValue<u32, ()>]
    ));
    trigger.event_kind = crate::state::RuleTag(1);
    assert!(!delayed_registration_disclosable(
        pack.catalog(),
        program,
        &trigger,
        &captures
    ));
}

/// A producer that keeps a card, and the owner of it as the player whose step
/// the registration waits for.
#[test]
fn the_player_who_gates_a_registration_is_no_value_of_the_fired_ability() {
    use vizier_rules::{
        ActionKind, CaptureKind, CaptureSpec, Operation, Program, ProgramKind, QueryKind, Register,
        SCHEDULED_TURN_PLAYER_CAPTURE, ScheduleBoundaryKind, ScheduleStep, ValueType,
    };
    let register = Register::new;
    let card = register(0, ValueType::Object);
    let ability = register(1, ValueType::Ability);
    let owner = register(2, ValueType::Player);
    let kept = register(3, ValueType::Target);
    let boundary = register(4, ValueType::ScheduleBoundary);
    let capture = |tag, value: Register| {
        let spec = CaptureSpec {
            tag,
            kind: CaptureKind::ChosenValue,
            value_type: value.value_type,
        };
        let write = Operation::Capture {
            capture_tag: tag,
            value,
        };
        (spec, write)
    };
    let (card_spec, card_write) = capture(0, card);
    let (gate_spec, gate_write) = capture(SCHEDULED_TURN_PLAYER_CAPTURE, kept);
    let step = ScheduleBoundaryKind::captured_player(ScheduleStep::Upkeep);
    let program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![card, ability],
        captures: vec![card_spec, gate_spec],
        required_capabilities: std::collections::BTreeSet::new(),
        operations: vec![
            card_write,
            Operation::Query {
                out: owner,
                kind: QueryKind::ObjectOwner,
                inputs: vec![card],
            },
            Operation::AsTarget {
                out: kept,
                input: owner,
            },
            gate_write,
            Operation::ConstScheduleBoundary {
                out: boundary,
                value: step,
            },
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                inputs: vec![ability, boundary],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let object = || TypedValue::<(), ()>::Object(());
    let player = || TypedValue::<(), ()>::Player(vizier_core::PlayerId(1));
    let waiting = [object(), player()];
    assert_eq!(scheduled::retained_boundary(&program, &waiting), Some(step));
    assert_eq!(
        scheduled::retained_boundary(&program, &waiting[..1]),
        None,
        "a registration without its player waits for nobody"
    );
    let fired = scheduled::fired_boundary(&program, &waiting[..1]);
    assert_eq!(fired, Some(step));
    assert_eq!(scheduled::fired_boundary(&program, &waiting), None);
    assert_eq!(scheduled::fired_boundary(&program, &[player()]), None);
    let mut ungated = program.clone();
    ungated.operations.remove(3);
    assert_eq!(scheduled::fired_boundary(&ungated, &waiting[..1]), None);
}
