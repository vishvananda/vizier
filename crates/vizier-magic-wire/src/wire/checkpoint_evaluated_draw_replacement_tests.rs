use super::*;
use crate::state::TopologyDescriptor;

const SELECTION: &str = "00000000-0000-4000-8000-000000001104";
const OUTSIDE: &str = "00000000-0000-4000-8000-000000001105";
const MANA: &str = "00000000-0000-4000-8000-000000001106";

fn setup(mode: vizier_magic::ExecutionMode, outside: bool) -> (MagicEngine, CardPack, u64) {
    setup_with_program(mode, outside, |_| {})
}

pub(super) fn setup_with_program(
    mode: vizier_magic::ExecutionMode,
    outside: bool,
    edit: impl FnOnce(&mut vizier_rules::Program),
) -> (MagicEngine, CardPack, u64) {
    setup_for_players(mode, outside, &[PlayerId(1), PlayerId(2)], edit)
}

pub(super) fn setup_for_players(
    mode: vizier_magic::ExecutionMode,
    outside: bool,
    players: &[PlayerId],
    edit: impl FnOnce(&mut vizier_rules::Program),
) -> (MagicEngine, CardPack, u64) {
    let source = format!(
        "{}\n{}",
        include_str!("../../../../fixtures/cards/draw-observation-continuation.jsonl"),
        include_str!("../../../../fixtures/cards/draw-replacement-continuation.jsonl")
    );
    let pack = composed_pack(
        &CardPack::from_json_lines(&source).expect("replacement source"),
        3,
        |program| {
            let amount = Register::new(5, ValueType::Int);
            program.operations.splice(
                0..0,
                [
                    Operation::ConstInt {
                        out: amount,
                        value: 1,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::LifeChange,
                        inputs: vec![program.parameters[0], amount],
                    },
                ],
            );
            edit(program);
        },
    );
    let fodder = pack.id_for_oracle(FODDER).unwrap();
    let definitions =
        [DEVICE, LIBRARY, SELECTION, MANA, OUTSIDE].map(|id| pack.id_for_oracle(id).unwrap());
    let mut deck = vec![fodder; 3];
    deck.extend(definitions);
    let mut topology =
        TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], 20_i64.into());
    topology.players = players
        .iter()
        .enumerate()
        .map(|(index, player)| vizier_magic::state::PlayerTopology {
            seat: vizier_magic::state::SeatId(u32::try_from(index).unwrap()),
            player: *player,
            starting_life: 20_i64.into(),
        })
        .collect();
    let decks = players
        .iter()
        .map(|player| {
            (
                *player,
                if *player == PlayerId(1) {
                    deck.clone()
                } else {
                    vec![fodder; 8]
                },
            )
        })
        .collect::<Vec<_>>();
    let mut engine = MagicEngine::new_with_topology_and_outside_game(
        MatchId([6; 16]),
        [12; 32],
        pack.clone(),
        &topology,
        decks,
        vec![(PlayerId(1), vec![fodder; 2])],
        definitions.len(),
    )
    .expect("replacement engine");
    engine.set_execution_mode(mode);
    let mut next = 1;
    for definition in definitions {
        let card = object(&engine, definition, ZoneKind::Hand);
        commit_test_command(
            &mut engine,
            &mut next,
            PlayerId(1),
            MagicCommand::CastSpell { object: card },
        );
        resolve(&mut engine, &mut next);
    }
    if outside {
        activate(&mut engine, &mut next, OUTSIDE);
        resolve(&mut engine, &mut next);
    }
    let source = object(
        &engine,
        pack.id_for_oracle(SELECTION).unwrap(),
        ZoneKind::Battlefield,
    );
    let MagicOutcome::SuspendedVariables(decision) = engine.submit(
        player_meta(&engine, PlayerId(1), next),
        MagicCommand::ActivateAbility {
            activation: vizier_magic::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    ) else {
        panic!("variable library selection activation")
    };
    let outcome = engine.submit(
        player_meta(&engine, PlayerId(1), next),
        decision.choose_x(2_i64.into()).unwrap(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("selection payment: {outcome:?}")
    };
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
    );
    resolve(&mut engine, &mut next);
    activate(&mut engine, &mut next, DEVICE);
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::PassPriority,
    );
    for player in &players[1..players.len() - 1] {
        commit_test_command(&mut engine, &mut next, *player, MagicCommand::PassPriority);
    }
    let outcome = engine.submit(
        player_meta(&engine, *players.last().unwrap(), next),
        MagicCommand::PassPriority,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(engine.pending_object_group_decision().is_some());
    (engine, pack, next)
}

fn activate(engine: &mut MagicEngine, next: &mut u64, oracle: &str) {
    let source = object(
        engine,
        engine.card_pack().id_for_oracle(oracle).unwrap(),
        ZoneKind::Battlefield,
    );
    commit_test_command(
        engine,
        next,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: vizier_magic::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
}

fn resolve(engine: &mut MagicEngine, next: &mut u64) {
    let players = engine
        .state()
        .root_instance()
        .players
        .keys()
        .copied()
        .collect::<Vec<_>>();
    for player in players {
        commit_test_command(engine, next, player, MagicCommand::PassPriority);
    }
}

pub(super) fn restored_answer(
    engine: &mut MagicEngine,
    pack: &CardPack,
    next: u64,
    command: MagicCommand,
) -> MagicOutcome {
    let before = encode_checkpoint_bytes(engine);
    let mut restored =
        decode_checkpoint_bytes(&before, pack.clone()).expect("restore before replacement answer");
    assert_eq!(encode_checkpoint_bytes(&restored), before);
    let meta = player_meta(engine, PlayerId(1), next);
    let expected = engine.submit(meta, command.clone());
    assert_eq!(restored.submit(meta, command.clone()), expected);
    let bytes = encode_checkpoint_bytes(engine);
    assert_eq!(encode_checkpoint_bytes(&restored), bytes);
    let retry = restored.submit_tracked(meta, command);
    assert!(retry.replayed);
    assert_eq!(retry.outcome, expected);
    assert_eq!(encode_checkpoint_bytes(&restored), bytes);
    decode_checkpoint_bytes(&bytes, pack.clone()).expect("replacement result replays");
    expected
}

fn resolve_chain(mode: vizier_magic::ExecutionMode, outside: bool) -> MagicEngine {
    let (mut engine, pack, next) = setup(mode, outside);
    let decision = engine.pending_object_group_decision().unwrap();
    assert_eq!(decision.candidates.len(), 2);
    let selected = decision.candidates[1];
    let before = engine.state().clone();
    let batches = engine.batches().len();
    let outcome = restored_answer(
        &mut engine,
        &pack,
        next,
        decision.choose(vec![selected]).unwrap(),
    );
    let command = if outside {
        let MagicOutcome::SuspendedComponent(component) = outcome else {
            panic!("outside choice: {outcome:?}")
        };
        assert_eq!(
            engine.state(),
            &before,
            "no partial replacement mutations before all choices"
        );
        assert_eq!(engine.batches().len(), batches);
        assert!(engine.project(PlayerId(2)).component.is_none());
        component.choose(component.candidates[1]).unwrap()
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        let discard = engine
            .pending_discard_placement_decision()
            .expect("post-draw choice");
        assert_eq!(discard.cards.len(), 1);
        let drawn = discard.cards[0];
        let events = &engine.batches().last().unwrap().events;
        for viewer in [PlayerId(1), PlayerId(2)] {
            let revealed = events
                .iter()
                .filter_map(|event| match &event.kind {
                    MagicEventKind::ObjectKnowledgeGranted {
                        viewer: recipient,
                        grants,
                        ..
                    } if *recipient == viewer => Some(grants),
                    _ => None,
                })
                .flatten()
                .map(|grant| grant.object)
                .collect::<Vec<_>>();
            assert_eq!(
                revealed,
                vec![drawn],
                "only the selected drawn card is revealed"
            );
        }
        discard.choose(vec![drawn]).unwrap()
    };
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        21
    );
    let outcome = restored_answer(&mut engine, &pack, next, command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        24,
        "remaining IR runs once"
    );
    if outside {
        assert!(
            !engine.batches()[batches..]
                .iter()
                .flat_map(|batch| &batch.events)
                .any(|event| matches!(
                    event.kind,
                    MagicEventKind::CardsDrawn { .. }
                        | MagicEventKind::ObjectKnowledgeGranted { .. }
                )),
            "the substituted outside card is neither drawn nor revealed"
        );
    }
    engine
}

#[test]
fn evaluated_draw_restores_through_library_selection_and_discard_replacement() {
    let checked = resolve_chain(vizier_magic::ExecutionMode::Checked, false);
    let production = resolve_chain(vizier_magic::ExecutionMode::Production, false);
    assert_eq!(checked.state(), production.state());
    assert_eq!(checked.batches(), production.batches());
}

#[test]
fn evaluated_draw_restores_through_library_selection_and_outside_card_replacement() {
    let checked = resolve_chain(vizier_magic::ExecutionMode::Checked, true);
    let production = resolve_chain(vizier_magic::ExecutionMode::Production, true);
    assert_eq!(checked.state(), production.state());
    assert_eq!(checked.batches(), production.batches());
}
