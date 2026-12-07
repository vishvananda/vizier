use super::*;
use vizier_rules::{IterationAuthority, RegionKind, SelectorKind};

fn ready() -> (MagicEngine, u64, ObjectId) {
    let pack = damage::damage_pack_with(|program| {
        let players = Register::new(8, ValueType::PlayerSet);
        let player = Register::new(9, ValueType::Player);
        let target = Register::new(10, ValueType::Target);
        let battlefield = Register::new(11, ValueType::Region);
        let creature_type = Register::new(12, ValueType::Int);
        let objects = Register::new(13, ValueType::ObjectSet);
        let object = Register::new(14, ValueType::Object);
        let object_target = Register::new(15, ValueType::Target);
        let index = program
            .operations
            .iter()
            .position(|operation| {
                matches!(
                    operation,
                    Operation::ProposeEvent {
                        kind: ProposalKind::Damage,
                        ..
                    }
                )
            })
            .unwrap();
        let Operation::ProposeEvent { inputs, .. } = &program.operations[index] else {
            unreachable!()
        };
        let amount = inputs[1];
        program.operations.splice(
            index..=index,
            [
                Operation::Select {
                    out: players,
                    selector: SelectorKind::PlayersInTurnOrder,
                    inputs: vec![],
                    maximum: 2,
                },
                Operation::ResolveRegion {
                    out: battlefield,
                    kind: RegionKind::Battlefield,
                    owner: None,
                },
                Operation::ConstInt {
                    out: creature_type,
                    value: i64::from(vizier_content_magic::PermanentType::Creature.runtime_bit()),
                },
                Operation::Select {
                    out: objects,
                    selector: SelectorKind::ObjectsInRegionByCardType,
                    inputs: vec![battlefield, creature_type],
                    maximum: 2,
                },
                Operation::Simultaneous {
                    maximum: 4,
                    operations: vec![
                        Operation::ForEach {
                            collection: objects,
                            item: object,
                            maximum: 2,
                            authority: IterationAuthority::FiniteCollection,
                            operations: vec![
                                Operation::AsTarget {
                                    out: object_target,
                                    input: object,
                                },
                                Operation::ProposeEvent {
                                    kind: ProposalKind::Damage,
                                    inputs: vec![object_target, amount],
                                },
                            ],
                        },
                        Operation::ForEach {
                            collection: players,
                            item: player,
                            maximum: 2,
                            authority: IterationAuthority::FiniteCollection,
                            operations: vec![
                                Operation::AsTarget {
                                    out: target,
                                    input: player,
                                },
                                Operation::ProposeEvent {
                                    kind: ProposalKind::Damage,
                                    inputs: vec![target, amount],
                                },
                            ],
                        },
                    ],
                },
            ],
        );
        program
            .required_capabilities
            .extend([Capability::CandidateSelection, Capability::RegionQuery]);
    });
    let cards = [DEVICE, LIBRARY, damage::SHIELD, FODDER].map(|id| pack.id_for_oracle(id).unwrap());
    let (mut engine, mut next) = setup_permanents(&pack, 2, &cards);
    let creature = object(&engine, cards[3], ZoneKind::Battlefield);
    let shield = object(&engine, cards[2], ZoneKind::Battlefield);
    for player in [PlayerId(1), PlayerId(2)] {
        damage::shields_for(&mut engine, &mut next, shield, 3, player);
    }
    start_observation(&mut engine, &mut next);
    (engine, next, creature)
}

fn assert_batch(mode: vizier_magic::ExecutionMode) {
    let (mut engine, next, creature) = ready();
    let mut reference = engine.clone();
    engine.set_work_budget(12).unwrap();
    let mut evidence = work::Evidence::default();
    damage_result::answer(
        &mut engine,
        &mut reference,
        MagicCommand::PassPriority,
        PlayerId(2),
        next,
        mode,
        &mut evidence,
    );
    let before = engine.batches().len();
    evidence.assert_partial_group_restored();
    for player in [PlayerId(1), PlayerId(2)] {
        for remaining in [3, 2] {
            let decision = engine
                .project(player)
                .damage_order
                .expect("both players order their prevention");
            assert_eq!(decision.subject, player);
            assert_eq!(decision.options.len(), remaining);
            for (recipient, life) in [(PlayerId(1), 22), (PlayerId(2), 20)] {
                assert_eq!(
                    engine.state().root_instance().players[&recipient]
                        .life
                        .get(),
                    life,
                    "no recipient damage commits before the complete batch is ready"
                );
            }
            let command = MagicCommand::ChooseDamageInterception {
                decision_id: decision.id,
                decision_revision: decision.revision,
                option: decision.options[0].id,
            };
            let stale = MagicCommand::ChooseDamageInterception {
                decision_id: decision.id,
                decision_revision: vizier_core::StateRevision(decision.revision.0 + 1),
                option: decision.options[0].id,
            };
            let bytes = encode_checkpoint_bytes(&engine);
            assert!(matches!(
                engine.submit(player_meta(&engine, player, next), stale),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(encode_checkpoint_bytes(&engine), bytes);
            damage_result::answer(
                &mut engine,
                &mut reference,
                command,
                player,
                next,
                mode,
                &mut evidence,
            );
        }
    }
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        21
    );
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(2)]
            .life
            .get(),
        19
    );
    let damages = engine.batches()[before..]
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            vizier_magic::state::MagicEventKind::DamageDealt(damage) => Some(damage),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(damages.len(), 1, "one event, not one per loop or recipient");
    assert_eq!(damages[0].assignments.len(), 1);
    assert_eq!(damages[0].assignments[0].recipients.len(), 3);
    assert!(
        damages[0]
            .assignments[0].recipients
            .iter()
            .any(|recipient| matches!(recipient, vizier_magic::state::DamageRecipient::Object { object, amount }
                if *object == creature && amount.get() == 4))
    );
    let decision = engine.pending_discard_placement_decision().unwrap();
    damage_result::answer(
        &mut engine,
        &mut reference,
        decision.choose(decision.cards.clone()).unwrap(),
        decision.player,
        next,
        mode,
        &mut evidence,
    );
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        48
    );
    decode_checkpoint_bytes(
        &encode_checkpoint_bytes(&engine),
        engine.card_pack().clone(),
    )
    .unwrap();
}

#[test]
fn simultaneous_damage_defers_all_recipients_across_choices_and_checkpoint_slices() {
    assert_batch(vizier_magic::ExecutionMode::Production);
}

#[test]
fn checked_simultaneous_damage_preserves_one_event_and_following_draw() {
    assert_batch(vizier_magic::ExecutionMode::Checked);
}
