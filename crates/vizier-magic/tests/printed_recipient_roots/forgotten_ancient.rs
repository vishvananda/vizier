//! Publicly assigned shares of one donor's counters (rules 122.5 and 608.2d).
use crate::common::{issued, issued_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{
    DecisionValue, ObjectRole, PhaseKind, PriorityState, StepKind, ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ANCIENT: &str = "2ef75cf3-30dc-4852-a6d1-1d6391fad022";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";

fn fixture(count: u32, others: &[(&str, PlayerId)], cast: bool) -> MagicEngine {
    let pack = wire_pack(include_str!("forgotten_ancient.jsonl"));
    let mut rows = vec![(ANCIENT, B, ZoneKind::Battlefield, count)];
    rows.extend(
        others
            .iter()
            .map(|&(card, owner)| (card, owner, ZoneKind::Battlefield, 0)),
    );
    if cast {
        rows.push((BEARS, A, ZoneKind::Hand, 0));
        rows.push((MEMNITE, B, ZoneKind::Hand, 0));
        rows.extend(std::iter::repeat_n(
            (FOREST, A, ZoneKind::Battlefield, 0),
            2,
        ));
    }
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n(
            (FOREST, owner, ZoneKind::Library, 0),
            4,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, plus_one_counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([72; 16]),
        [72; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..16 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return game;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("A main phase")
}

fn power(game: &MagicEngine, oracle: &str) -> i64 {
    let id = object_in(game, None, ZoneKind::Battlefield, oracle);
    game.current_characteristics(id)
        .unwrap()
        .power
        .unwrap()
        .get()
}

fn next_upkeep(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..36 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.step == Some(StepKind::Upkeep) {
            return;
        }
        let declare = flow.flow().turn.step == Some(StepKind::DeclareAttackers)
            && !matches!(flow.flow().priority, PriorityState::Window { .. });
        let outcome = if declare {
            issued(
                game,
                id,
                A,
                &MagicCommand::DeclareAttackers {
                    attackers: Vec::new(),
                    defender: B,
                    bands: Vec::new(),
                    attacker_defenders: Vec::new(),
                },
            )
        } else {
            pass(game, id)
        };
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    panic!("B upkeep")
}

fn open_cast_choice(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    let outcome = pass(game, id);
    let pending = game.pending_object_choice_decision().unwrap();
    assert_eq!((pending.player, pending.authority), (B, B));
    assert_eq!(outcome, MagicOutcome::SuspendedObjectChoice(pending));
    check_wait(game);
}

fn answer_cast(game: &mut MagicEngine, accept: bool) {
    // Acceptance chooses the resolving trigger in this root's object identities.
    let pending = game.pending_object_choice_decision().unwrap();
    assert_eq!((pending.player, pending.authority), (B, B));
    assert!(game.offers_optional_resolution(pending.source));
    let ancient = object_in(game, None, ZoneKind::Battlefield, ANCIENT);
    assert!(game.resolution_choice_source_matches(pending.source, ancient));
    assert_eq!(pending.candidates, [pending.source]);
    let answer = if accept {
        pending.choose(pending.source).unwrap()
    } else {
        pending.cancel()
    };
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, B, &answer),
        MagicOutcome::Committed(_)
    ));
    assert!(game.pending_object_choice_decision().is_none());
    assert!(game.pending_command_id().is_none());
}

fn open_shares(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    // The last pass commits the start of resolution with a share still pending.
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    check_share_wait(game);
}

fn check_share_wait(game: &MagicEngine) {
    let pending = game.pending_value_decision().unwrap();
    assert_eq!((pending.player, pending.authority), (B, B));
    check_wait(game);
}

fn check_wait(game: &MagicEngine) {
    view_roundtrip_and_root(game, B, "ancient", "controller choice");
    view_roundtrip_and_root(game, A, "ancient", "observer wait");
    assert!(matches!(
        root(game, A),
        Err(SimulationError::IncompleteKnowledge)
    ));
}

fn answer_share(game: &mut MagicEngine, number: u16) -> MagicOutcome {
    let value = DecisionValue::VoteOption(number);
    let offer = game.pending_value_decision().unwrap();
    assert_eq!((offer.player, offer.authority), (B, B));
    assert!(offer.candidates.contains(&value));
    let mut id = game.pending_command_id().unwrap().0;
    issued(
        game,
        &mut id,
        B,
        &MagicCommand::ChooseValue {
            decision_id: offer.id,
            decision_revision: offer.expected_revision,
            value,
        },
    )
}

fn continue_shares(game: &mut MagicEngine, number: u16) {
    let outcome = answer_share(game, number);
    let pending = game.pending_value_decision().unwrap();
    assert_eq!(outcome, MagicOutcome::SuspendedValueChoice(pending));
    check_share_wait(game);
}

fn finish_shares(game: &mut MagicEngine, number: u16) {
    assert!(matches!(
        answer_share(game, number),
        MagicOutcome::Committed(_)
    ));
    assert!(game.pending_value_decision().is_none());
    assert!(game.pending_command_id().is_none());
}

fn cast(game: &mut MagicEngine, id: &mut u64, player: PlayerId, oracle: &str) {
    let object = object_in(game, Some(player), ZoneKind::Hand, oracle);
    let mut result = issued(game, id, player, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = result {
        assert_eq!(payment.player, player);
        for viewer in [A, B] {
            view_roundtrip_and_root(game, viewer, "ancient", "payment");
        }
        let command = game.pending_command_id().unwrap();
        result = issued_payment(game, &payment, command);
        *id = command.0 + 1;
    }
    assert!(matches!(result, MagicOutcome::Committed(_)));
    if oracle == BEARS {
        let flow = game.state().active_flow_context().unwrap();
        let tapped = flow
            .objects()
            .filter(|(_, state)| {
                matches!(
                    &state.role, ObjectRole::Permanent(p) if p.base_controller == A && p.tapped
                )
            })
            .count();
        assert_eq!(tapped, 2);
    }
}

#[test]
fn caster_pays_and_the_source_controller_may_accept_or_decline() {
    let mut game = fixture(0, &[], true);
    let mut id = 100;
    cast(&mut game, &mut id, A, BEARS);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        open_cast_choice(&mut copy, &mut 200);
        for accept in [false, true] {
            let mut chooser = root(&copy, B).unwrap();
            answer_cast(&mut chooser, accept);
            assert_eq!(power(&chooser, ANCIENT), i64::from(accept));
            resolve(&mut chooser, &mut 400);
            assert_eq!(power(&chooser, BEARS), 2);
            for seat in [A, B] {
                assert_eq!(
                    power(&root(&chooser, seat).unwrap(), ANCIENT),
                    i64::from(accept)
                );
            }
        }
    }
    open_cast_choice(&mut game, &mut id);
    answer_cast(&mut game, true);
    let mut id = 500;
    resolve(&mut game, &mut id);
    next_upkeep(&mut game, &mut id);
    open_shares(&mut game, &mut id);
    finish_shares(&mut game, 1);
    assert_eq!((power(&game, ANCIENT), power(&game, BEARS)), (0, 3));
    let mut id = 600;
    for _ in 0..8 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.phase == PhaseKind::PrecombatMain {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    cast(&mut game, &mut id, B, MEMNITE);
    open_cast_choice(&mut game, &mut id);
    answer_cast(&mut game, true);
    assert_eq!(power(&game, ANCIENT), 1);
    resolve(&mut game, &mut 800);
    assert_eq!(power(&game, MEMNITE), 1);
}

#[test]
fn split_shares_are_staged_bounded_and_recoverable() {
    let mut game = fixture(4, &[(BEARS, A), (GIANT, B)], false);
    next_upkeep(&mut game, &mut 100);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        open_shares(&mut copy, &mut 200);
        let mut first = root(&copy, B).unwrap();
        let previous = first.pending_value_decision().unwrap();
        let stale = MagicCommand::ChooseValue {
            decision_id: previous.id,
            decision_revision: previous.expected_revision,
            value: DecisionValue::VoteOption(0),
        };
        continue_shares(&mut first, 1);
        let mut replay = first.clone();
        let mut replay_id = replay.pending_command_id().unwrap().0;
        let before = replay.state().canonical_hash();
        assert!(matches!(
            submit(&mut replay, &mut replay_id, B, stale),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(replay.state().canonical_hash(), before);
        let mut second = root(&first, B).unwrap();
        assert_eq!(
            (
                power(&second, ANCIENT),
                power(&second, BEARS),
                power(&second, GIANT)
            ),
            (4, 2, 3)
        );
        let pending = second.pending_value_decision().unwrap();
        assert_eq!(
            pending.candidates,
            (0..=3).map(DecisionValue::VoteOption).collect::<Vec<_>>()
        );
        let invalid = MagicCommand::ChooseValue {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            value: DecisionValue::VoteOption(4),
        };
        let mut rejected = second.clone();
        let before = rejected.state().canonical_hash();
        let mut id = rejected.pending_command_id().unwrap().0;
        assert!(matches!(
            submit(&mut rejected, &mut id, B, invalid),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(rejected.state().canonical_hash(), before);
        finish_shares(&mut second, 2);
        for seat in [A, B] {
            let settled = root(&second, seat).unwrap();
            assert_eq!(power(&settled, ANCIENT), 1);
            let mut shares = [power(&settled, BEARS) - 2, power(&settled, GIANT) - 3];
            shares.sort_unstable();
            assert_eq!(shares, [1, 2]);
        }
    }
}

#[test]
fn empty_supply_no_recipient_zero_and_chunked_shares() {
    for (count, others) in [(0, vec![(BEARS, A)]), (3, vec![])] {
        let mut game = fixture(count, &others, false);
        next_upkeep(&mut game, &mut 100);
        for viewer in [A, B] {
            let mut copy = root(&game, viewer).unwrap();
            resolve(&mut copy, &mut 200);
            assert_eq!(power(&copy, ANCIENT), i64::from(count));
            assert!(copy.pending_value_decision().is_none());
        }
    }
    let mut game = fixture(65, &[(BEARS, A)], false);
    next_upkeep(&mut game, &mut 100);
    open_shares(&mut game, &mut 200);
    let mut decline = root(&game, B).unwrap();
    finish_shares(&mut decline, 0);
    assert_eq!((power(&decline, ANCIENT), power(&decline, BEARS)), (65, 2));
    continue_shares(&mut game, 62);
    let mut copy = root(&game, B).unwrap();
    finish_shares(&mut copy, 3);
    assert_eq!((power(&copy, ANCIENT), power(&copy, BEARS)), (0, 67));
}
