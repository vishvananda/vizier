//! The player named by the target, including an opponent, chooses before the reveal.
use crate::common::{issued, issued_payment, pass, region, submit};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{
    CardObservation, DecisionValue, MagicEventKind, ObjectRole, PhaseKind, ZoneKind,
};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError, Target, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPHINX: &str = "f1ae89ff-b23b-44b2-a30c-6f2ae3216189";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn fixture(top: Option<&str>) -> (MagicEngine, u64) {
    let pack = crate::common::wire_pack(include_str!("named-top.jsonl"));
    let mut rows = vec![(SPHINX, A, ZoneKind::Battlefield)];
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Library), 4));
    if let Some(oracle) = top {
        rows.push((oracle, B, ZoneKind::Library));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([83; 16]),
        [83; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn activate(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    let source = object_in(game, None, ZoneKind::Battlefield, SPHINX);
    let activation = AbilityActivation {
        source,
        ability_ordinal: 0,
    };
    let command = MagicCommand::ActivateAbility { activation };
    let MagicOutcome::Suspended(target) = issued(game, id, A, &command) else {
        panic!("one player target required");
    };
    assert!(target.choose_single(Target::Object(source)).is_none());
    assert!(target.choose_single(Target::Player(A)).is_some());
    assert!(target.choose_single(Target::Player(B)).is_some());
    let command = target.choose_single(Target::Player(player)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    let mut outcome = issued(game, id, A, &command);
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        *id = game.pending_command_id().unwrap().0;
        outcome = issued_payment(game, &payment, ClientCommandId(*id));
        *id += 1;
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)));
    let context = game.state().active_flow_context().unwrap();
    assert!(context.objects().any(|(id, row)| {
        id == source && matches!(&row.role, ObjectRole::Permanent(state) if state.tapped)
    }));
}

fn resolve_to_name(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    let outcome = pass(game, id);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ),
        "{outcome:?}"
    );
    let choice = game
        .pending_value_decision()
        .expect("name must precede any top-card selection");
    assert_eq!((choice.player, choice.authority), (player, player));
    assert!(
        choice
            .candidates
            .iter()
            .all(|value| matches!(value, DecisionValue::CardName(_)))
    );
}

fn answer(game: &mut MagicEngine, player: PlayerId, name: &str) {
    let choice = game.pending_value_decision().unwrap();
    let registry = &game.card_pack().catalog().registries.card_names;
    let selected = DecisionValue::CardName(registry.id_for(name).unwrap());
    assert!(choice.candidates.contains(&selected));
    assert_eq!(choice.candidates.len(), registry.entries().len());
    let mut id = game.pending_command_id().unwrap().0;
    let command = |value| MagicCommand::ChooseValue {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        value,
    };
    let before = game.state().canonical_hash();
    let mut invalid = game.clone();
    assert!(matches!(
        submit(
            &mut invalid,
            &mut id,
            player,
            command(DecisionValue::Bool(false))
        ),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(invalid.state().canonical_hash(), before);
    let other = if player == A { B } else { A };
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(other, 7),
            other,
            &command(selected),
        )
        .is_err()
    );
    let library = region(game, player, ZoneKind::Library);
    let MagicOutcome::Committed(batch) = issued(game, &mut id, player, &command(selected)) else {
        panic!("the issued name must complete resolution");
    };
    for viewer in [A, B] {
        let observed = batch.events.iter().any(|event| {
            matches!(
                &event.kind,
                MagicEventKind::ObjectKnowledgeGranted { viewer: recipient, grants, observation, .. }
                    if *recipient == viewer
                        && grants.len() == 1
                        && library.contains(&grants[0].object)
                        && (viewer != player || *observation == Some(CardObservation::Revealed))
            )
        });
        assert_eq!(observed, !library.is_empty());
    }
    assert!(game.pending_value_decision().is_none());
}

fn check_result(game: &MagicEngine, player: PlayerId, moved: Option<(&str, ZoneKind)>) {
    if let Some((oracle, destination)) = moved {
        object_in(game, Some(player), destination, oracle);
    }
    if player == B {
        assert!(region(game, B, ZoneKind::Library).is_empty());
        for kind in [ZoneKind::Hand, ZoneKind::Graveyard] {
            assert_eq!(
                region(game, B, kind).len(),
                usize::from(moved.is_some_and(|(_, destination)| kind == destination))
            );
        }
    }
}

#[test]
fn named_top_issued_choice_resumes_in_decoded_roots() {
    for (player, top, name, moved) in [
        (B, Some(FOREST), "Forest", Some((FOREST, ZoneKind::Hand))),
        (
            B,
            Some(FOREST),
            "Island",
            Some((FOREST, ZoneKind::Graveyard)),
        ),
        (B, None, "Forest", None),
        (A, Some(FOREST), "Island", Some((ISLAND, ZoneKind::Hand))),
    ] {
        let (mut game, mut id) = fixture(top);
        for viewer in [A, B] {
            root(&game, viewer).expect("initial recipient root");
        }
        activate(&mut game, &mut id, player);
        for viewer in [A, B] {
            let mut copy = root(&game, viewer).expect("activated ability on stack");
            let mut next = id;
            resolve_to_name(&mut copy, &mut next, player);
            answer(&mut copy, player, name);
            check_result(&copy, player, moved);
        }
        resolve_to_name(&mut game, &mut id, player);
        let other = if player == A { B } else { A };
        let wait = root_with_graph(&game, other, |graph| {
            assert!(graph.is_private_wait_for(other));
            assert!(graph.pending_value_choice.is_none());
        });
        assert!(matches!(wait, Err(SimulationError::IncompleteKnowledge)));
        let mut copy = root(&game, player).expect("choosing player's continuation");
        answer(&mut copy, player, name);
        check_result(&copy, player, moved);
        answer(&mut game, player, name);
        for viewer in [A, B] {
            let copy = root(&game, viewer).expect("resolved recipient root");
            check_result(&copy, player, moved);
        }
    }
}

#[test]
fn hidden_top_is_indistinguishable_to_both_players_until_the_name() {
    let (mut left, mut left_id) = fixture(Some(FOREST));
    let (mut right, mut right_id) = fixture(Some(ISLAND));
    activate(&mut left, &mut left_id, B);
    activate(&mut right, &mut right_id, B);
    resolve_to_name(&mut left, &mut left_id, B);
    resolve_to_name(&mut right, &mut right_id, B);
    for viewer in [A, B] {
        let mut first = None;
        let _ = root_with_graph(&left, viewer, |graph| first = Some(graph.clone()));
        let _ = root_with_graph(&right, viewer, |graph| {
            assert_eq!(first.as_ref().unwrap(), &*graph);
        });
    }
    answer(&mut left, B, "Forest");
    answer(&mut right, B, "Forest");
    check_result(&left, B, Some((FOREST, ZoneKind::Hand)));
    check_result(&right, B, Some((ISLAND, ZoneKind::Graveyard)));
}
