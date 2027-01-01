//! A public scalar history belongs to both recipients. Only the authority
//! gets the issued answer. Rebuild and finish each visit independently.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, ViewerProjection,
    decode_checkpoint_bytes, encode_checkpoint_bytes,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const AUTOMATON: &str = "d50b1d2e-1825-432a-ab73-068fdc356f50";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";

fn prepared(
    source: &str,
    spell: &str,
    land: &str,
    count: usize,
    zone: ZoneKind,
) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    let mut rows = vec![
        (spell, A, ZoneKind::Hand),
        (BEAR, B, zone),
        (CRAB, A, zone),
        (AUTOMATON, B, zone),
        (MEMNITE, A, zone),
    ];
    rows.extend(std::iter::repeat_n((land, A, ZoneKind::Battlefield), count));
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n((land, owner, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(id, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([137; 16]),
        [137; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..20 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("no first main phase");
}

fn cast(game: &mut MagicEngine, mut id: u64, spell: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, spell);
    let result = issued(game, &mut id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = result {
        let pending = game.pending_command_id().unwrap();
        issued_payment(game, &payment, pending);
        id = pending.0 + 1;
    } else {
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }
    for viewer in [A, B] {
        root(game, viewer).expect("spell on the stack");
    }
    assert!(matches!(pass(game, &mut id), MagicOutcome::Committed(_)));
    let outcome = pass(game, &mut id);
    assert!(
        matches!(
            outcome,
            MagicOutcome::SuspendedValueChoice(_) | MagicOutcome::Committed(_)
        ),
        "{outcome:?}"
    );
    assert_eq!(game.pending_value_decision().unwrap().player, A);
}

fn answer(game: &MagicEngine, name: &str) -> DecisionValue {
    DecisionValue::CreatureType(
        game.card_pack()
            .catalog()
            .registries
            .subtypes
            .id_for(name)
            .unwrap(),
    )
}

fn respond(game: &mut MagicEngine, player: PlayerId, name: &str) {
    let choice = game.pending_value_decision().unwrap();
    assert_eq!((choice.player, choice.authority), (player, player));
    let value = answer(game, name);
    assert!(choice.candidates.contains(&value));
    assert!(choice.candidates.contains(&answer(game, "Whale")));
    let command = MagicCommand::ChooseValue {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        value,
    };
    let other = if player == A { B } else { A };
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(other, 7),
            other,
            &command,
        )
        .is_err()
    );
    let mut id = game.pending_command_id().unwrap().0;
    let result = issued(game, &mut id, player, &command);
    if player == A {
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "{result:?}"
        );
        assert_eq!(game.pending_value_decision().unwrap().authority, B);
    } else {
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
        assert!(game.pending_value_decision().is_none());
    }
}

fn locations(game: &MagicEngine, [bear, crab, automaton, memnite]: [bool; 4]) {
    for (id, owner, present) in [
        (BEAR, B, bear),
        (CRAB, A, crab),
        (AUTOMATON, B, automaton),
        (MEMNITE, A, memnite),
    ] {
        if present {
            let object = object_in(game, None, ZoneKind::Battlefield, id);
            let flow = game.state().active_flow_context().unwrap();
            let state = flow.objects().find(|(key, _)| *key == object).unwrap().1;
            assert!(matches!(&state.role, ObjectRole::Permanent(p) if p.base_controller == owner));
        } else {
            object_in(game, Some(owner), ZoneKind::Graveyard, id);
        }
    }
}

fn complete(game: &mut MagicEngine, spell: &str, last: &str) {
    respond(game, B, last);
    locations(game, [true, last == "Crab", true, false]);
    object_in(game, Some(A), ZoneKind::Graveyard, spell);
}

fn check_pause(game: &MagicEngine, spell: &str, player: PlayerId, zone: ZoneKind) {
    let previous = if player == A {
        vec![]
    } else {
        vec![answer(game, "Bear")]
    };
    let initial = zone == ZoneKind::Battlefield;
    locations(game, [initial; 4]);
    let bytes = encode_checkpoint_bytes(game);
    let mut restored = decode_checkpoint_bytes(&bytes, game.card_pack().clone()).unwrap();
    assert_eq!(
        restored.pending_value_decision(),
        game.pending_value_decision()
    );
    if player == A {
        respond(&mut restored, A, "Bear");
    }
    complete(&mut restored, spell, "Bear");
    for viewer in [A, B] {
        let mut copy = root_with_graph(game, viewer, |graph| {
            let progress = graph.resolution_progress.as_ref().unwrap();
            assert_eq!(progress.visit, Some(u32::from(player == B)));
            assert_eq!(progress.answers, previous);
            assert_eq!(
                graph.pending_value_choice.as_ref().unwrap().decision_player,
                player
            );
        })
        .expect("public type continuation");
        locations(&copy, [initial; 4]);
        if player == A {
            respond(&mut copy, A, "Bear");
        }
        complete(&mut copy, spell, "Crab");
        assert!(
            root_with_graph(game, viewer, |graph| {
                graph.resolution_progress.as_mut().unwrap().visit = Some(u32::from(player == A));
            })
            .is_err()
        );
        assert!(
            root_with_graph(game, viewer, |graph| {
                graph
                    .pending_value_choice
                    .as_mut()
                    .unwrap()
                    .candidates
                    .pop()
                    .unwrap();
            })
            .is_err()
        );
        if player == B {
            assert!(
                root_with_graph(game, viewer, |graph| {
                    graph.resolution_progress.as_mut().unwrap().answers.clear();
                })
                .is_err()
            );
            assert!(
                root_with_graph(game, viewer, |graph| {
                    graph.resolution_progress.as_mut().unwrap().answers[0] =
                        DecisionValue::Bool(true);
                })
                .is_err()
            );
        }
    }
}

pub(crate) fn exercise(source: &str, spell: &str, land: &str, count: usize, zone: ZoneKind) {
    let (mut game, id) = prepared(source, spell, land, count, zone);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        cast(&mut copy, 100, spell);
        respond(&mut copy, A, "Bear");
        complete(&mut copy, spell, "Bear");
    }
    cast(&mut game, id, spell);
    check_pause(&game, spell, A, zone);
    respond(&mut game, A, "Bear");
    check_pause(&game, spell, B, zone);
    complete(&mut game, spell, "Crab");
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        locations(&copy, [true, true, true, false]);
        object_in(&copy, Some(A), ZoneKind::Graveyard, spell);
    }
}
