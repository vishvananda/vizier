//! CR 121.2 and 121.6. B draws twice during A's spell. Each choice
//! interrupts resolution, and only after both returns does B lose life.
use crate::common::{finish_payment, issued, pass, region, submit, wire_pack};
use crate::knight::{object_in, root, root_with_graph, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{GameInt, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticObjectReference,
    SemanticPendingSubject, SemanticTriggerCapture, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SIGN: &str = "c6207f6a-a624-4754-88f5-dbe700c841ff";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";

fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn interrupted(outcome: &MagicOutcome) {
    assert!(
        matches!(
            outcome,
            MagicOutcome::SuspendedObjectGroup(_) | MagicOutcome::Committed(_)
        ),
        "{outcome:?}"
    );
}

fn fixture(source: &str, enchantment: &str, destination: ZoneKind) -> MagicEngine {
    let pack = wire_pack(source);
    let mut rows = vec![
        (SIGN, A, ZoneKind::Hand),
        (SWAMP, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Library),
        (ISLAND, A, ZoneKind::Library),
        (MEMNITE, A, ZoneKind::Graveyard),
        (enchantment, B, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Graveyard),
        (CRAB, B, ZoneKind::Graveyard),
        (SWAMP, B, ZoneKind::Graveyard),
    ];
    if destination == ZoneKind::Hand {
        rows.push((ISLAND, B, ZoneKind::Library));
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
        MatchId([87; 16]),
        [87; 32],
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
        committed(&pass(&mut game, &mut id));
    }
    tap_mana(&mut game, &mut id, A, SWAMP, 2);
    let object = object_in(&game, Some(A), ZoneKind::Hand, SIGN);
    let MagicOutcome::Suspended(choice) =
        submit(&mut game, &mut id, A, MagicCommand::CastSpell { object })
    else {
        panic!("expected a target for Sign in Blood")
    };
    let answer = choice.choose_single(Target::Player(B)).unwrap();
    let payment = submit(&mut game, &mut id, A, answer);
    finish_payment(&mut game, &mut id, payment);
    committed(&pass(&mut game, &mut id));
    interrupted(&pass(&mut game, &mut id));
    game
}

fn expect_life(game: &MagicEngine, expected: i64) {
    let player = game.state().active_instance().players.get(&B).unwrap();
    assert_eq!(player.life.get(), expected);
    assert_eq!(player.turn_usage.cards_drawn.get(), 0);
    assert_eq!(player.failed_draw_attempts, 0);
}

fn choose(game: &mut MagicEngine, destination: ZoneKind, first: bool) -> MagicOutcome {
    expect_life(game, 20);
    let choice = game.pending_object_group_decision().unwrap();
    assert_eq!((choice.player, choice.authority), (B, B));
    assert_eq!((choice.minimum, choice.maximum), (1, 1));
    let hand = destination == ZoneKind::Hand;
    let mut expected = region(game, B, ZoneKind::Graveyard);
    if !hand {
        let land = object_in(game, Some(B), ZoneKind::Graveyard, SWAMP);
        assert!(choice.choose(vec![land]).is_none());
        expected.retain(|object| *object != land);
    }
    assert_eq!(expected.len(), 1 + usize::from(hand) + usize::from(first));
    assert_eq!(choice.candidates.len(), expected.len());
    assert!(
        expected
            .iter()
            .all(|object| choice.candidates.contains(object))
    );
    assert!(choice.choose(vec![]).is_none());
    let foreign = object_in(game, Some(A), ZoneKind::Graveyard, MEMNITE);
    assert!(choice.choose(vec![foreign]).is_none());
    let card = if first {
        if hand { SWAMP } else { CRAB }
    } else {
        BEAR
    };
    let selected = object_in(game, Some(B), ZoneKind::Graveyard, card);
    let command = choice.choose(vec![selected]).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, B, &command)
}

fn finish(game: &mut MagicEngine, destination: ZoneKind) {
    committed(&choose(game, destination, false));
    assert!(game.pending_object_group_decision().is_none());
    expect_life(game, 18);
    let hand = destination == ZoneKind::Hand;
    assert_eq!(region(game, B, ZoneKind::Library).len(), usize::from(hand));
    assert_eq!(region(game, B, ZoneKind::Graveyard).len(), 1);
    object_in(game, Some(A), ZoneKind::Graveyard, SIGN);
    object_in(game, hand.then_some(B), destination, BEAR);
    object_in(
        game,
        hand.then_some(B),
        destination,
        if hand { SWAMP } else { CRAB },
    );
}

fn reject_forged(game: &MagicEngine, viewer: PlayerId) {
    assert!(
        root_with_graph(game, viewer, |graph| {
            graph
                .pending_object_group
                .as_mut()
                .unwrap()
                .candidates
                .pop()
                .unwrap();
        })
        .is_err()
    );
    for forged_source in [false, true] {
        assert!(
            root_with_graph(game, viewer, |graph| {
                let choice = graph.pending_object_group.as_ref().unwrap();
                let SemanticPendingSubject::ResolutionAbility(handle) = choice.subject else {
                    panic!("expected an interrupted draw replacement")
                };
                let row = graph
                    .stack
                    .iter_mut()
                    .find(|row| row.object == handle)
                    .unwrap();
                let history = &mut row.references.triggered.as_mut().unwrap().captures;
                if forged_source {
                    *history = vec![
                        SemanticTriggerCapture::Integer(GameInt::new(0)),
                        SemanticTriggerCapture::Object(SemanticObjectReference::Present(
                            choice.candidates[0],
                        )),
                    ];
                } else {
                    history[0] = SemanticTriggerCapture::Integer(GameInt::new(-1));
                }
            })
            .is_err()
        );
    }
}

pub(super) fn exercise(source: &str, enchantment: &str, destination: ZoneKind) {
    let mut game = fixture(source, enchantment, destination);
    for viewer in [A, B] {
        reject_forged(&game, viewer);
        let mut copy = root(&game, viewer).unwrap();
        interrupted(&choose(&mut copy, destination, true));
        finish(&mut copy, destination);
    }
    interrupted(&choose(&mut game, destination, true));
    for viewer in [A, B] {
        reject_forged(&game, viewer);
        finish(&mut root(&game, viewer).unwrap(), destination);
    }
    finish(&mut game, destination);
    for viewer in [A, B] {
        expect_life(&root(&game, viewer).unwrap(), 18);
    }
}
