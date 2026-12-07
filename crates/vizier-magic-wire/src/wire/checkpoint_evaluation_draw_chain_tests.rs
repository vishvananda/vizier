use super::*;
use vizier_magic::{ExecutionMode, state::StepKind};

const SANCTUARY: &str = "00000000-0000-4000-8000-000000001107";
const SELECTION: &str = "00000000-0000-4000-8000-000000001104";
const MANA: &str = "00000000-0000-4000-8000-000000001106";

fn pack() -> CardPack {
    let source = concat!(
        include_str!("../../../../fixtures/cards/draw-observation-continuation.jsonl"),
        include_str!("../../../../fixtures/cards/draw-replacement-continuation.jsonl"),
        include_str!("../../../../fixtures/cards/targeted-evaluation-continuation.jsonl"),
    );
    let original =
        damage_departure::owner_transfer_pack(&CardPack::from_json_lines(source).unwrap());
    composed_pack(&original, 3, |program| {
        let count = Register::new(6, ValueType::Int);
        program.operations.splice(
            0..0,
            [
                Operation::ConstInt {
                    out: count,
                    value: 2,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs: vec![program.parameters[0], count],
                },
            ],
        );
        program
            .required_capabilities
            .insert(Capability::DrawProposal);
    })
}

fn ready(selection: bool) -> (MagicEngine, u64, ObjectId, work::SetupSnapshot) {
    let pack = pack();
    let mut permanents = [DEVICE, LIBRARY, SANCTUARY]
        .map(|id| pack.id_for_oracle(id).unwrap())
        .to_vec();
    if selection {
        permanents.extend([SELECTION, MANA].map(|id| pack.id_for_oracle(id).unwrap()));
    }
    let donor = pack.id_for_oracle(targets::REMOVER).unwrap();
    let fodder = pack.id_for_oracle(FODDER).unwrap();
    let mut deck = vec![fodder; 5];
    deck.extend(&permanents);
    deck.push(donor);
    let opening_hand = permanents.len() + 1;
    let mut topology = crate::state::TopologyDescriptor::standard_two_player(
        [PlayerId(1), PlayerId(2)],
        20_i64.into(),
    );
    topology.players.push(vizier_magic::state::PlayerTopology {
        seat: vizier_magic::state::SeatId(2),
        player: PlayerId(3),
        starting_life: 20_i64.into(),
    });
    let mut engine = MagicEngine::new_with_topology(
        MatchId([6; 16]),
        [31; 32],
        pack,
        &topology,
        vec![
            (PlayerId(1), deck),
            (PlayerId(2), vec![fodder; opening_hand + 2]),
            (PlayerId(3), vec![fodder; opening_hand + 2]),
        ],
        opening_hand,
    )
    .unwrap();
    let mut next = 1;
    for definition in permanents.iter().copied() {
        let card = object(&engine, definition, ZoneKind::Hand);
        commit_test_command(
            &mut engine,
            &mut next,
            PlayerId(1),
            MagicCommand::CastSpell { object: card },
        );
        resolve(&mut engine, &mut next);
    }
    let sanctuary = object(&engine, permanents[2], ZoneKind::Battlefield);
    damage_departure::transfer(&mut engine, &mut next, donor, sanctuary);
    advance_to_draw(&mut engine, &mut next);
    if selection {
        let source = object(&engine, permanents[3], ZoneKind::Battlefield);
        let outcome = engine.submit(
            player_meta(&engine, PlayerId(1), next),
            MagicCommand::ActivateAbility {
                activation: vizier_magic::AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
        let MagicOutcome::SuspendedVariables(choice) = outcome else {
            panic!("selection variable: {outcome:?}")
        };
        let outcome = engine.submit(
            player_meta(&engine, PlayerId(1), next),
            choice.choose_x(2_i64.into()).unwrap(),
        );
        let MagicOutcome::SuspendedPayment(choice) = outcome else {
            panic!("selection payment: {outcome:?}")
        };
        commit_test_command(
            &mut engine,
            &mut next,
            PlayerId(1),
            MagicCommand::ChoosePayment {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                choice: crate::ManaPaymentChoice::auto_pay(),
            },
        );
        resolve(&mut engine, &mut next);
    }
    let setup = work::SetupSnapshot::take(&mut engine);
    let source = object(&engine, permanents[0], ZoneKind::Battlefield);
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: vizier_magic::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    for player in [PlayerId(1), PlayerId(2)] {
        commit_test_command(&mut engine, &mut next, player, MagicCommand::PassPriority);
    }
    (engine, next, sanctuary, setup)
}

fn resolve(engine: &mut MagicEngine, next: &mut u64) {
    for player in [PlayerId(1), PlayerId(2), PlayerId(3)] {
        commit_test_command(engine, next, player, MagicCommand::PassPriority);
    }
}

fn advance_to_draw(engine: &mut MagicEngine, next: &mut u64) {
    for _ in 0..160 {
        let visible = engine.project(PlayerId(1));
        if let Some(choice) = engine.pending_replacement_decision() {
            assert_eq!(choice.player, PlayerId(1));
            commit_test_command(engine, next, PlayerId(1), choice.choose(0).unwrap());
            assert_eq!(engine.project(PlayerId(1)).turn.step, Some(StepKind::Draw));
            return;
        }
        let (player, command) = if let Some(holder) = visible.priority.holder {
            (holder, MagicCommand::PassPriority)
        } else if visible.turn.step == Some(StepKind::DeclareAttackers) {
            let active = visible.turn.active_player.unwrap();
            (
                active,
                MagicCommand::DeclareAttackers {
                    attacker_defenders: Vec::new(),
                    attackers: vec![],
                    defender: if active == PlayerId(1) {
                        PlayerId(2)
                    } else {
                        PlayerId(1)
                    },
                    bands: vec![],
                },
            )
        } else {
            assert_eq!(visible.turn.step, Some(StepKind::DeclareBlockers));
            let defender = if visible.turn.active_player == Some(PlayerId(1)) {
                PlayerId(2)
            } else {
                PlayerId(1)
            };
            (defender, MagicCommand::DeclareBlockers { blocks: vec![] })
        };
        match engine.submit(player_meta(engine, player, *next), command) {
            MagicOutcome::Committed(_) => *next += 1,
            MagicOutcome::SuspendedReplacement(_) => {}
            outcome => panic!("advance to draw: {outcome:?}"),
        }
    }
    panic!("did not reach the next draw step");
}

fn run_chain(mode: ExecutionMode, departed: bool, first_skipped: bool) {
    let (mut engine, mut next, sanctuary, setup) = ready(!departed);
    let mut reference = engine.clone();
    engine.set_work_budget(2).unwrap();
    let mut evidence = work::Evidence::for_actor(ActorId(103));
    damage_result::answer(
        &mut engine,
        &mut reference,
        MagicCommand::PassPriority,
        PlayerId(3),
        next,
        mode,
        &mut evidence,
    );
    let batches = engine.batches().len();
    if !departed {
        let choice = engine.pending_object_group_decision().unwrap();
        assert_eq!(choice.candidates.len(), 2);
        let chosen = choice.candidates[1];
        damage_result::answer(
            &mut engine,
            &mut reference,
            choice.choose(vec![chosen]).unwrap(),
            PlayerId(1),
            next,
            mode,
            &mut evidence,
        );
        assert_eq!(
            engine
                .serialization_record()
                .in_flight
                .unwrap()
                .object_group_selections
                .len(),
            1
        );
    }
    if first_skipped {
        let choice = engine.pending_replacement_decision().unwrap();
        damage_result::answer(
            &mut engine,
            &mut reference,
            choice.choose(1).unwrap(),
            PlayerId(1),
            next,
            mode,
            &mut evidence,
        );
        let cursor = engine.serialization_record().in_flight.unwrap();
        assert_eq!(cursor.rule_replacement_selections.len(), 1);
        assert!(
            cursor.rule_replacement_selections[0]
                .applied_program
                .is_some()
        );
        assert_applied_rule_admission(&engine);
        assert_eq!(
            engine.batches().len(),
            batches,
            "a partial draw request remains atomic"
        );
    }
    let choice = engine.pending_replacement_decision().unwrap();
    let stale = choice.choose(0).unwrap();
    if departed {
        next += 1;
        damage_result::answer(
            &mut engine,
            &mut reference,
            MagicCommand::Concede,
            PlayerId(3),
            next,
            mode,
            &mut evidence,
        );
        let bytes = encode_checkpoint_bytes(&engine);
        assert!(matches!(
            engine.submit(player_meta(&engine, PlayerId(1), next - 1), stale),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(encode_checkpoint_bytes(&engine), bytes);
        assert!(engine.state().objects().get(sanctuary).is_none());
        assert!(engine.pending_replacement_decision().is_none());
    } else {
        damage_result::answer(
            &mut engine,
            &mut reference,
            stale,
            PlayerId(1),
            next,
            mode,
            &mut evidence,
        );
        // The observed draw is a new request, not a replay of the prior skip.
        assert!(
            engine
                .serialization_record()
                .in_flight
                .unwrap()
                .rule_replacement_selections
                .is_empty()
        );
        let choice = engine.pending_replacement_decision().unwrap();
        damage_result::answer(
            &mut engine,
            &mut reference,
            choice.choose(0).unwrap(),
            PlayerId(1),
            next,
            mode,
            &mut evidence,
        );
    }
    assert!(engine.project(PlayerId(2)).discard_placement.is_none());
    let choice = engine.pending_discard_placement_decision().unwrap();
    damage_result::answer(
        &mut engine,
        &mut reference,
        choice.choose(choice.cards.clone()).unwrap(),
        PlayerId(1),
        next,
        mode,
        &mut evidence,
    );
    assert!(evidence.restored_slices() > 0);
    assert!(engine.serialization_record().in_flight.is_none());
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        23
    );
    let draws = engine.batches()[batches..]
        .iter()
        .flat_map(|batch| &batch.events)
        .filter(|event| matches!(event.kind, MagicEventKind::CardsDrawn { .. }))
        .count();
    assert_eq!(draws, if first_skipped { 2 } else { 3 });
    let restrictions = engine.batches()[batches..]
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            MagicEventKind::EffectCreated(effect)
                if matches!(effect.kind, vizier_magic::state::EffectKind::Query(_)) =>
            {
                Some(effect)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(restrictions.len(), usize::from(first_skipped));
    if let Some(effect) = restrictions.first() {
        assert_eq!(effect.controller, Some(PlayerId(1)));
        if departed {
            assert!(matches!(
                effect.source,
                vizier_magic::state::RulesSource::Object(
                    vizier_magic::state::ObjectReference::LastKnown(_)
                )
            ));
        }
    }
    decode_checkpoint_bytes(
        &encode_checkpoint_bytes(&engine),
        engine.card_pack().clone(),
    )
    .unwrap();
    setup.assert_complete_replay(&engine);
}

fn assert_applied_rule_admission(engine: &MagicEngine) {
    let checkpoint =
        private::PrivateCheckpoint::decode(encode_checkpoint_bytes(engine).as_slice()).unwrap();
    for field in 0..3 {
        let mut corrupt = checkpoint.clone();
        let selected = &mut corrupt
            .in_flight
            .as_mut()
            .unwrap()
            .rule_replacement_selections[0];
        match field {
            0 => selected.applied_program = None,
            1 => selected.applied_program = Some(u32::MAX),
            2 => selected.selected = None,
            _ => unreachable!(),
        }
        assert!(
            decode_checkpoint_bytes(&corrupt.encode_to_vec(), engine.card_pack().clone()).is_err(),
            "invalid applied draw rule {field}"
        );
    }
}

#[test]
fn applied_skip_draw_survives_source_departure() {
    run_chain(ExecutionMode::Production, true, true);
}
#[test]
fn checked_applied_skip_draw_survives_source_departure() {
    run_chain(ExecutionMode::Checked, true, true);
}
#[test]
fn draw_chain_continues_when_departure_removes_unselected_skip_source() {
    run_chain(ExecutionMode::Production, true, false);
}
#[test]
fn checked_draw_chain_continues_when_departure_removes_unselected_skip_source() {
    run_chain(ExecutionMode::Checked, true, false);
}
#[test]
fn applied_draw_replacements_survive_library_selection_and_clear_for_later_requests() {
    run_chain(ExecutionMode::Production, false, true);
}
#[test]
fn checked_applied_draw_replacements_survive_library_selection_and_clear_for_later_requests() {
    run_chain(ExecutionMode::Checked, false, true);
}
