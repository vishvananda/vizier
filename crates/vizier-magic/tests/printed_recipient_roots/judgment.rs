//! Friend and foe choices pass from the spell controller to the selected
//! players. Each answer below is also tried from an independently decoded root.

use crate::common::{advance_quietly, issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
    ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const JUDGMENT: &str = "7aacfc42-be6c-46a8-b474-f43a1b6b2ef8";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const WARDEN: &str = "f3fad295-1af2-4ecc-8546-b121ad6be27b";

fn fixture(opponent: &str) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("judgment.jsonl"));
    let card = |oracle: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: oracle == BEAR,
        plus_one_counters: u32::from(oracle == BEAR),
        attached_to: None,
    };
    let mut cards = vec![
        card(JUDGMENT, A, ZoneKind::Hand),
        card(BEAR, A, ZoneKind::Battlefield),
        card(MEMNITE, A, ZoneKind::Battlefield),
    ];
    // Simultaneous setup with Soul Warden and two other creatures would
    // require ordering triggers before any player could make decisions.
    if opponent == WARDEN {
        cards.push(card(WARDEN, B, ZoneKind::Hand));
        cards.push(card(PLAINS, B, ZoneKind::Battlefield));
    } else {
        cards.push(card(opponent, B, ZoneKind::Battlefield));
    }
    cards.extend((0..5).map(|_| card(ISLAND, A, ZoneKind::Battlefield)));
    for player in [A, B] {
        cards.extend((0..3).map(|_| card(ISLAND, player, ZoneKind::Library)));
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([93; 16]),
        [93; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    let main = |game: &mut MagicEngine, id: &mut u64, player| {
        for _ in 0..64 {
            let flow = game.state().active_flow_context().unwrap();
            let turn = &flow.flow().turn;
            if turn.normal_turn_player == player
                && turn.phase == PhaseKind::PrecombatMain
                && turn.step.is_none()
            {
                return;
            }
            let step = advance_quietly(game, id);
            assert!(matches!(step, MagicOutcome::Committed(_)), "{step:?}");
        }
        panic!("missing main phase");
    };
    if opponent == WARDEN {
        main(&mut game, &mut id, B);
        crate::knight::tap_mana(&mut game, &mut id, B, PLAINS, 1);
        let object = object_in(&game, Some(B), ZoneKind::Hand, WARDEN);
        let result = issued(&mut game, &mut id, B, &MagicCommand::CastSpell { object });
        if let MagicOutcome::SuspendedPayment(payment) = result {
            let command = game.pending_command_id().unwrap();
            assert!(matches!(
                issued_payment(&mut game, &payment, command),
                MagicOutcome::Committed(_)
            ));
            id = command.0 + 1;
        } else {
            assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
        }
        crate::knight::resolve(&mut game, &mut id);
    }
    main(&mut game, &mut id, A);
    (game, id)
}

fn begin(game: &mut MagicEngine, id: &mut u64) {
    let object = object_in(game, Some(A), ZoneKind::Hand, JUDGMENT);
    let cast = issued(game, id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = cast {
        let command = game.pending_command_id().unwrap();
        for viewer in [A, B] {
            match root(game, viewer) {
                Ok(mut copy) if viewer == A => {
                    let fork = copy.pending_payment().unwrap();
                    let pending = copy.pending_command_id().unwrap();
                    issued_payment(&mut copy, &fork, pending);
                }
                Ok(copy) => assert!(copy.pending_payment().is_none_or(|p| p.player != viewer)),
                Err(SimulationError::IncompleteKnowledge) if viewer == B => {}
                Err(error) => panic!("payment root {viewer:?}: {error:?}"),
            }
        }
        issued_payment(game, &payment, command);
        *id = command.0 + 1;
    } else {
        assert!(matches!(cast, MagicOutcome::Committed(_)), "{cast:?}");
    }
    for viewer in [A, B] {
        let copy = root(game, viewer).unwrap();
        assert_eq!(copy.project(viewer).stack.len(), 1);
    }
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    let step = pass(game, id);
    assert!(
        matches!(
            step,
            MagicOutcome::SuspendedValueChoice(_) | MagicOutcome::Committed(_)
        ) && game.pending_value_decision().is_some(),
        "{step:?}"
    );
}

#[derive(Clone, Copy)]
enum Answer {
    Friend(PlayerId, bool),
    Permanent(PlayerId, &'static str),
}

impl Answer {
    fn actor(self) -> PlayerId {
        match self {
            Self::Friend(..) => A,
            Self::Permanent(player, _) => player,
        }
    }

    fn command(self, game: &MagicEngine) -> MagicCommand {
        assert!(game.pending_target_decision().is_none());
        match self {
            Self::Friend(seat, friend) => {
                let choice = game.pending_value_decision().unwrap();
                assert_eq!((choice.authority, choice.player), (A, A));
                assert_eq!(choice.candidates.len(), 2);
                let visible = game.project(A).value_choice.unwrap();
                assert!(game.project(B).value_choice.is_none());
                assert_eq!(visible.candidates, choice.candidates);
                for (value, word) in [(true, "Friend"), (false, "Foe")] {
                    let index = choice
                        .candidates
                        .iter()
                        .position(|v| *v == DecisionValue::Bool(value))
                        .unwrap();
                    assert_eq!(visible.labels[index], format!("Player {}: {word}", seat.0));
                }
                MagicCommand::ChooseValue {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    value: DecisionValue::Bool(friend),
                }
            }
            Self::Permanent(player, oracle) => {
                let choice = game.pending_object_group_decision().unwrap();
                assert_eq!((choice.authority, choice.player), (player, player));
                assert_eq!(
                    (choice.minimum, choice.maximum, choice.ordered),
                    (1, 1, false)
                );
                assert_eq!(choice.candidates.len(), if player == A { 2 } else { 1 });
                assert!(choice.choose(Vec::new()).is_none());
                let island = object_in(game, None, ZoneKind::Battlefield, ISLAND);
                assert!(choice.choose(vec![island]).is_none());
                for candidate in &choice.candidates {
                    let current = game.current_characteristics(*candidate).unwrap();
                    assert_eq!(current.controller, Some(player));
                }
                let chosen = object_in(game, None, ZoneKind::Battlefield, oracle);
                choice.choose(vec![chosen]).expect("eligible creature")
            }
        }
    }
}

fn copies(game: &MagicEngine, expected: &[(PlayerId, &str)]) {
    let context = game.state().active_flow_context().unwrap();
    let tokens = context
        .objects()
        .filter(|(_, row)| row.is_token())
        .collect::<Vec<_>>();
    assert_eq!(tokens.len(), expected.len());
    for &(player, oracle) in expected {
        let original = object_in(game, None, ZoneKind::Battlefield, oracle);
        let printed = game.current_characteristics(original).unwrap();
        let (id, row) = tokens
            .iter()
            .find(|(_, row)| {
                row.representation.card_like().unwrap().intrinsic_owner() == Some(player)
            })
            .unwrap();
        let copy = game.current_characteristics(*id).unwrap();
        assert_eq!(copy.controller, Some(player));
        assert_eq!(copy.name, printed.name);
        assert_eq!(copy.colors, printed.colors);
        assert_eq!(copy.type_line, printed.type_line);
        assert_eq!(copy.abilities, printed.abilities);
        assert_eq!(
            (copy.power.unwrap().get(), copy.toughness.unwrap().get()),
            printed.base_power_toughness()
        );
        assert!(matches!(&row.role, ObjectRole::Permanent(card) if !card.tapped));
    }
}

fn answer(game: &mut MagicEngine, pick: Answer, after: &[(PlayerId, &str)]) {
    let actor = pick.actor();
    let apply = |engine: &mut MagicEngine| {
        let command = pick.command(engine);
        let mut id = engine.pending_command_id().unwrap().0;
        let outcome = issued(engine, &mut id, actor, &command);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_)
                    | MagicOutcome::SuspendedValueChoice(_)
                    | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "{outcome:?}"
        );
        copies(engine, after);
    };
    for viewer in [A, B] {
        match root(game, viewer) {
            Ok(mut copy) if viewer == actor => apply(&mut copy),
            Ok(copy) => {
                let mut projection = ViewerProjection::for_player_view(viewer, 7);
                if copy.pending_value_decision().is_some()
                    || copy.pending_object_group_decision().is_some()
                {
                    let command = pick.command(&copy);
                    assert!(
                        copy.player_view_action_for_command(&mut projection, viewer, &command)
                            .is_err()
                    );
                }
            }
            Err(SimulationError::IncompleteKnowledge) if viewer != actor => {}
            Err(error) => panic!("choice root {viewer:?}: {error:?}"),
        }
    }
    apply(game);
}

#[test]
fn judgment_restores_each_choice_and_commits_copies_before_returns() {
    use Answer::{Friend, Permanent};
    let (mut game, mut id) = fixture(CRAB);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        copies(&copy, &[]);
    }
    begin(&mut game, &mut id);
    // A is a foe. The other seat gets the first creature choice.
    answer(&mut game, Friend(A, false), &[]);
    answer(&mut game, Friend(B, true), &[]);
    answer(&mut game, Permanent(B, CRAB), &[(B, CRAB)]);
    let choice = game.pending_object_group_decision().unwrap();
    let crab = object_in(&game, None, ZoneKind::Battlefield, CRAB);
    assert!(choice.choose(vec![crab]).is_none());
    let forged = MagicCommand::ChooseObjectGroup {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        objects: vec![crab],
    };
    let before = game.state().canonical_hash();
    let mut command_id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        crate::common::submit(&mut game, &mut command_id, A, forged),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(game.state().canonical_hash(), before);
    answer(&mut game, Permanent(A, MEMNITE), &[(B, CRAB)]);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        copies(&copy, &[(B, CRAB)]);
        object_in(&copy, Some(A), ZoneKind::Hand, MEMNITE);
        object_in(&copy, Some(A), ZoneKind::Graveyard, JUDGMENT);
        object_in(&copy, None, ZoneKind::Battlefield, BEAR);
    }
}

#[test]
fn judgment_batches_both_friends_and_copies_see_each_other_enter() {
    use Answer::{Friend, Permanent};
    let (mut game, mut id) = fixture(WARDEN);
    begin(&mut game, &mut id);
    answer(&mut game, Friend(A, true), &[]);
    answer(&mut game, Friend(B, true), &[]);
    answer(&mut game, Permanent(A, BEAR), &[]);
    let expected = [(A, BEAR), (B, WARDEN)];
    answer(&mut game, Permanent(B, WARDEN), &expected);
    // Original Warden sees both entrants. Its copy also sees the Bear.
    let order_triggers = |engine: &mut MagicEngine| {
        let order = engine.pending_trigger_order_decision().unwrap();
        assert_eq!(order.authority, B);
        assert_eq!(order.candidates.len(), 3);
        let command = order.choose(order.candidates.clone()).unwrap();
        let mut next = engine.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(engine, &mut next, B, &command),
            MagicOutcome::Committed(_)
        ));
        next
    };
    for viewer in [A, B] {
        match root(&game, viewer) {
            Ok(mut copy) if viewer == B => {
                order_triggers(&mut copy);
                assert_eq!(copy.project(B).stack.len(), 3);
            }
            Ok(copy) => assert!(
                copy.pending_trigger_order_decision()
                    .is_none_or(|p| p.authority != A)
            ),
            Err(SimulationError::IncompleteKnowledge) if viewer == A => {}
            Err(error) => panic!("trigger root {viewer:?}: {error:?}"),
        }
    }
    let mut next = order_triggers(&mut game);
    for _ in 0..3 {
        crate::knight::resolve(&mut game, &mut next);
    }
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        copies(&copy, &expected);
        let view = copy.project(viewer);
        assert!(view.stack.is_empty());
        assert_eq!(view.players.iter().find(|p| p.id == B).unwrap().life, 23);
    }
}

#[test]
fn judgment_foes_wait_for_both_selections_before_either_return() {
    use Answer::{Friend, Permanent};
    let (mut game, mut id) = fixture(CRAB);
    begin(&mut game, &mut id);
    answer(&mut game, Friend(A, false), &[]);
    answer(&mut game, Friend(B, false), &[]);
    answer(&mut game, Permanent(A, BEAR), &[]);
    object_in(&game, None, ZoneKind::Battlefield, BEAR);
    object_in(&game, None, ZoneKind::Battlefield, CRAB);
    answer(&mut game, Permanent(B, CRAB), &[]);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        copies(&copy, &[]);
        object_in(&copy, Some(A), ZoneKind::Hand, BEAR);
        object_in(&copy, Some(B), ZoneKind::Hand, CRAB);
        object_in(&copy, None, ZoneKind::Battlefield, MEMNITE);
        object_in(&copy, Some(A), ZoneKind::Graveyard, JUDGMENT);
    }
}
