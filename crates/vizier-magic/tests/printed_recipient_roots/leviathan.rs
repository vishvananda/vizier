//! Printed surveil, followed by a counted offer to another spell's controller.
use crate::common::{finish_payment, issued, issued_payment, pass, region, submit, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ManaRequirement, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup,
    SemanticReferenceGraph, SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "1a8185ed-636b-49ad-bf24-2ab02c7fb91e";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn on_stack(library: [&str; 2], prior: bool) -> MagicEngine {
    let pack = wire_pack(include_str!("leviathan.jsonl"));
    let mut rows = vec![
        (MEMNITE, A, ZoneKind::Hand),
        (FOREST, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Library),
        (SPELL, B, ZoneKind::Hand),
        (ISLAND, B, ZoneKind::Battlefield),
        (ISLAND, B, ZoneKind::Battlefield),
        (ISLAND, B, ZoneKind::Battlefield),
    ];
    rows.extend(library.map(|card| (card, B, ZoneKind::Library)));
    if prior {
        rows.push((ISLAND, B, ZoneKind::Graveyard));
    }
    let cards = rows
        .into_iter()
        .map(|(card, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(card).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([127; 16]),
        [127; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    let object = object_in(&game, Some(A), ZoneKind::Hand, MEMNITE);
    let outcome = submit(&mut game, &mut id, A, MagicCommand::CastSpell { object });
    finish_payment(&mut game, &mut id, outcome);
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));

    let object = object_in(&game, Some(B), ZoneKind::Hand, SPELL);
    let outcome = issued(&mut game, &mut id, B, &MagicCommand::CastSpell { object });
    let MagicOutcome::Suspended(choice) = outcome else {
        panic!("expected spell target, got {outcome:?}");
    };
    let victim = object_in(&game, None, ZoneKind::Stack, MEMNITE);
    let command = choice.choose_single(Target::Object(victim)).unwrap();
    let outcome = issued(&mut game, &mut id, B, &command);
    finish_payment(&mut game, &mut id, outcome);
    game
}

fn begin(game: &mut MagicEngine) {
    let mut id = 100;
    assert!(matches!(pass(game, &mut id), MagicOutcome::Committed(_)));
    assert!(matches!(
        pass(game, &mut id),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
    let group = game.pending_object_group_decision().unwrap();
    assert_eq!(group.authority, B);
    assert_eq!((group.minimum, group.maximum), (0, 2));
    assert!(group.ordered);
    assert!(game.pending_payment().is_none());
}

// Only the decision authority receives the executable private continuation.
// A recipient must supply both a valid subject and an answer to its own offer.
fn observer(game: &MagicEngine, viewer: PlayerId, actor: PlayerId) -> SemanticReferenceGraph {
    let mut seen = None;
    let copy = root_with_graph(game, viewer, |graph| {
        assert_eq!(graph.decision_control.unwrap().authority, actor);
        assert!(graph.pending_object_group.is_none());
        assert!(graph.pending_payment.is_none());
        if viewer == A {
            assert!(graph.visible_library.is_empty());
        }
        seen = Some(graph.clone());
    });
    assert!(matches!(copy, Err(SimulationError::IncompleteKnowledge)));
    seen.unwrap()
}

fn answer(game: &mut MagicEngine, objects: Vec<ObjectId>) -> MagicOutcome {
    let group = game.pending_object_group_decision().unwrap();
    assert_eq!(group.authority, B);
    let command = group.choose(objects).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, B, &command)
}

fn payment_root(game: &MagicEngine, amount: i64) -> MagicEngine {
    observer(game, B, A);
    root_with_graph(game, A, |graph| {
        assert!(graph.visible_library.is_empty());
        assert!(graph.pending_object_group.is_none());
        let payment = graph.pending_payment.as_ref().unwrap();
        assert!(payment.instruction_payment && payment.cancelable);
        assert_eq!(payment.decision_player, A);
        if amount == 0 {
            assert!(payment.remaining.is_empty());
        } else {
            assert_eq!(payment.remaining, [ManaRequirement::Generic(amount.into())]);
        }
    })
    .expect("the payer rebuilds the offer after the library choice")
}

fn settle(mut game: MagicEngine, pay: bool, graveyard: usize) {
    let victim = object_in(&game, None, ZoneKind::Stack, MEMNITE);
    let pending = game.pending_payment().unwrap();
    assert_eq!(pending.authority, A);
    let mut id = game.pending_command_id().unwrap().0;
    let result = if pay {
        issued_payment(&mut game, &pending, ClientCommandId(id))
    } else {
        let command = MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::Cancel,
        };
        issued(&mut game, &mut id, A, &command)
    };
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    assert!(game.pending_command_id().is_none());
    assert_eq!(region(&game, B, ZoneKind::Graveyard).len(), graveyard + 1);
    object_in(&game, Some(B), ZoneKind::Graveyard, SPELL);
    if pay {
        assert_eq!(object_in(&game, None, ZoneKind::Stack, MEMNITE), victim);
    } else {
        object_in(&game, Some(A), ZoneKind::Graveyard, MEMNITE);
    }
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        assert_eq!(region(&copy, B, ZoneKind::Graveyard).len(), graveyard + 1);
        if pay {
            object_in(&copy, None, ZoneKind::Stack, MEMNITE);
        } else {
            object_in(&copy, Some(A), ZoneKind::Graveyard, MEMNITE);
        }
    }
}

#[test]
fn private_surveil_then_payment_uses_the_committed_graveyard_in_both_roots() {
    let initial = on_stack([FOREST, MOUNTAIN], true);
    for viewer in [A, B] {
        let mut game = root_with_graph(&initial, viewer, |graph| {
            assert!(graph.visible_library.is_empty());
            assert!(graph.pending_payment.is_none());
        })
        .unwrap();
        begin(&mut game);
        observer(&game, A, B);
        let mut chooser = root_with_graph(&game, B, |graph| {
            let group = graph.pending_object_group.as_ref().unwrap();
            assert_eq!(group.decision_player, B);
            assert_eq!(group.candidates.len(), 2);
            assert_eq!(graph.visible_library.len(), 2);
            assert!(graph.visible_library.iter().all(|card| {
                card.owner == B && card.depth < 2 && group.candidates.contains(&card.handle)
            }));
            assert!(graph.pending_payment.is_none());
        })
        .unwrap();
        let moved = object_in(&chooser, Some(B), ZoneKind::Library, MOUNTAIN);
        assert!(matches!(
            answer(&mut chooser, vec![moved]),
            MagicOutcome::SuspendedPayment(_)
        ));
        assert_eq!(region(&chooser, B, ZoneKind::Library).len(), 1);
        object_in(&chooser, Some(B), ZoneKind::Graveyard, MOUNTAIN);
        let payer = payment_root(&chooser, 2);
        let tampered = root_with_graph(&chooser, A, |graph| {
            graph.pending_payment.as_mut().unwrap().remaining.clear();
        });
        assert!(matches!(tampered, Err(SimulationError::InvalidObservation)));
        settle(payer.clone(), true, 2);
        settle(payer, false, 2);
    }
}

#[test]
fn hidden_order_twins_and_an_optional_zero_payment_survive_resumption() {
    let mut left = on_stack([FOREST, MOUNTAIN], false);
    let mut right = on_stack([MOUNTAIN, FOREST], false);
    for viewer in [A, B] {
        let mut before = None;
        root_with_graph(&left, viewer, |graph| before = Some(graph.clone())).unwrap();
        root_with_graph(&right, viewer, |graph| {
            assert_eq!(Some(&*graph), before.as_ref());
        })
        .unwrap();
    }
    begin(&mut left);
    begin(&mut right);
    assert_eq!(observer(&left, A, B), observer(&right, A, B));
    let mut chooser = root(&left, B).unwrap();
    assert!(matches!(
        answer(&mut chooser, vec![]),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
    observer(&chooser, A, B);
    let mut order = root(&chooser, B).unwrap();
    let forest = object_in(&order, Some(B), ZoneKind::Library, FOREST);
    let mountain = object_in(&order, Some(B), ZoneKind::Library, MOUNTAIN);
    assert!(matches!(
        answer(&mut order, vec![forest, mountain]),
        MagicOutcome::SuspendedPayment(_)
    ));
    assert_eq!(region(&order, B, ZoneKind::Library), [mountain, forest]);
    let payer = payment_root(&order, 0);
    settle(payer.clone(), true, 0);
    settle(payer, false, 0);
}
