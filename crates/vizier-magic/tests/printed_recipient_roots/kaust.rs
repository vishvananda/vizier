//! A printed effect turns an attacker face down. A different printed ability
//! turns it up. Its turn record alone distinguishes the two combat sources.
use crate::common::{advance_quietly, issued, issued_payment, pass, region, submit, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    Happening, HistorySpan, ObjectReference, PhaseKind, PriorityState, StepKind, ZoneKind,
};
use vizier_magic_wire::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, SimulationError, Target, TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const KAUST: &str = "af78c13f-67f8-42bf-b012-482a48af4f31";
const LOXODON: &str = "b588df7a-64d8-449e-b573-13badc8cdf56";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const BACKSLIDE: &str = "6d9746bc-0b72-4ac4-b48a-742b63b1c41b";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn position() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("kaust.jsonl"));
    let mut cards = Vec::new();
    let mut add = |oracle, owner, zone| {
        cards.push(PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        });
    };
    for permanent in [KAUST, LOXODON, BEAR, ISLAND, ISLAND] {
        add(permanent, A, ZoneKind::Battlefield);
    }
    add(BACKSLIDE, A, ZoneKind::Hand);
    for player in [A, B] {
        for _ in 0..4 {
            add(ISLAND, player, ZoneKind::Library);
        }
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([88; 16]),
        [88; 32],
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
        if flow.flow().turn.phase == PhaseKind::PrecombatMain {
            return (game, id);
        }
        committed(&pass(&mut game, &mut id));
    }
    panic!("precombat main phase")
}

fn cast_backslide(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, ISLAND, 2);
    let object = object_in(game, Some(A), ZoneKind::Hand, BACKSLIDE);
    let MagicOutcome::Suspended(choice) = issued(game, id, A, &MagicCommand::CastSpell { object })
    else {
        panic!("Backslide targets a creature with morph");
    };
    let target = permanent(game, LOXODON);
    let answer = choice.choose_single(Target::Object(target)).unwrap();
    let result = issued(game, id, A, &answer);
    if let MagicOutcome::SuspendedPayment(payment) = result {
        committed(&issued_payment(game, &payment, ClientCommandId(*id)));
        *id += 1;
    } else {
        committed(&result);
    }
    resolve(game, id);
}

fn attack(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..64 {
        let context = game.state().active_flow_context().unwrap();
        let flow = context.flow();
        if flow.turn.normal_turn_player == A
            && flow.turn.step == Some(StepKind::DeclareAttackers)
            && !matches!(flow.priority, PriorityState::Window { .. })
        {
            let command = MagicCommand::DeclareAttackers {
                attackers: vec![permanent(game, LOXODON), permanent(game, BEAR)],
                attacker_defenders: vec![],
                defender: B,
                bands: vec![],
            };
            committed(&issued(game, id, A, &command));
            return;
        }
        committed(&advance_quietly(game, id));
    }
    panic!("A's attack declaration")
}

fn activate(game: &mut MagicEngine, id: &mut u64) {
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: permanent(game, KAUST),
            ability_ordinal: 1,
        },
    };
    assert!(matches!(
        issued(game, id, A, &command),
        MagicOutcome::Suspended(_)
    ));
}

fn choose_attacker(game: &mut MagicEngine, id: &mut u64) {
    let choice = game.pending_target_decision().expect("activation target");
    assert_eq!(choice.authority, A);
    let target = Target::Object(permanent(game, LOXODON));
    assert_eq!(choice.groups[0].legal_targets, vec![target]);
    let bear = Target::Object(permanent(game, BEAR));
    assert!(choice.choose_single(bear).is_none());
    let mut refused = game.clone();
    let mut stale = *id;
    let forged = MagicCommand::ChooseTargets {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        groups: vec![TargetSelection {
            group_id: choice.groups[0].id,
            targets: vec![bear],
            divisions: vec![],
        }],
    };
    assert!(matches!(
        submit(&mut refused, &mut stale, A, forged),
        MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
    ));
    assert_eq!(refused.state(), game.state());
    committed(&issued(game, id, A, &choice.choose_single(target).unwrap()));
}

fn marked(game: &MagicEngine, expected: bool) {
    let state = game.state().active_instance();
    let changed = state.rules_history.facts.iter().filter_map(|fact| {
        let (object, Happening::TurnedFaceUp) = fact.kind.permanent_event()? else {
            return None;
        };
        assert_eq!(fact.span, HistorySpan::Turn);
        Some(object.clone())
    });
    let attacker = permanent(game, LOXODON);
    assert!(changed.eq(expected.then_some(ObjectReference::Live(attacker))));
}

fn unblocked(game: &mut MagicEngine, id: &mut u64) {
    resolve(game, id);
    let command = MagicCommand::DeclareBlockers { blocks: vec![] };
    committed(&issued(game, id, B, &command));
    resolve(game, id);
    let flow = game.state().active_flow_context().unwrap();
    assert_eq!(flow.flow().turn.step, Some(StepKind::CombatDamage));
}

fn draw(game: &mut MagicEngine, id: &mut u64) {
    let before = region(game, A, ZoneKind::Hand).len();
    assert_eq!(game.state().active_instance().players[&B].life.get(), 12);
    marked(game, true);
    resolve(game, id);
    assert_eq!(region(game, A, ZoneKind::Hand).len(), before + 1);
    assert_eq!(region(game, B, ZoneKind::Hand).len(), 0);
}

#[test]
fn kaust_targets_and_draws_from_both_recipient_roots() {
    let (mut game, mut id) = position();
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        cast_backslide(&mut copy, &mut 1000);
        marked(&copy, false);
    }
    cast_backslide(&mut game, &mut id);
    attack(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root_with_graph(&game, viewer, |graph| {
            let hidden = graph
                .battlefield
                .iter()
                .find(|row| row.representation.is_face_down())
                .unwrap();
            if viewer == B {
                assert!(hidden.representation.card_definition().is_none());
            }
        })
        .unwrap();
        marked(&copy, false);
        let mut next = 2000;
        activate(&mut copy, &mut next);
        choose_attacker(&mut copy, &mut next);
        resolve(&mut copy, &mut next);
        marked(&copy, true);
    }
    activate(&mut game, &mut id);
    let mut chooser = root(&game, A).expect("controller's target prompt");
    let mut pending = chooser.pending_command_id().unwrap().0;
    choose_attacker(&mut chooser, &mut pending);
    resolve(&mut chooser, &mut pending);
    marked(&chooser, true);
    match root(&game, B) {
        Ok(observer) => {
            if let Some(choice) = observer.pending_target_decision() {
                assert_ne!(choice.authority, B);
            }
        }
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("unexpected wait error {error:?}"),
    }
    choose_attacker(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("activation on stack");
        marked(&copy, false);
        resolve(&mut copy, &mut 2500);
        marked(&copy, true);
    }
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("after the face change");
        let mut next = 3000;
        marked(&copy, true);
        unblocked(&mut copy, &mut next);
        draw(&mut copy, &mut next);
        let invalid = root_with_graph(&game, viewer, |graph| {
            let changed = graph
                .rules_history
                .iter_mut()
                .find(|fact| {
                    matches!(
                        fact.kind.permanent_event(),
                        Some((_, Happening::TurnedFaceUp))
                    )
                })
                .unwrap();
            changed.span = HistorySpan::Game;
        });
        assert!(matches!(invalid, Err(SimulationError::InvalidObservation)));
    }
    unblocked(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("combat damage and pending draw");
        draw(&mut copy, &mut 4000);
    }
    draw(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("after the draw");
        let mut next = 5000;
        attack(&mut copy, &mut next);
        marked(&copy, false);
        let mut copy = root(&copy, viewer).expect("next attack after the turn changed");
        marked(&copy, false);
        let before = region(&copy, A, ZoneKind::Hand).len();
        unblocked(&mut copy, &mut next);
        assert_eq!(copy.state().active_instance().players[&B].life.get(), 4);
        resolve(&mut copy, &mut next);
        assert_eq!(region(&copy, A, ZoneKind::Hand).len(), before);
    }
}
