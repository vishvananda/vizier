//! Recipient continuations shared by printed per-pair battlefield observers.

use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    BlockAssignment, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError, Target,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(super) const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
pub(super) const CORPSE: &str = "fea95888-e16a-4209-9cd4-623f7f4d2f67";
pub(super) const SHIFT: &str = "6879f5ce-7a1b-4606-bad1-885779b0d456";
pub(super) const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

#[track_caller]
fn committed(result: &MagicOutcome) {
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn advance(game: &mut MagicEngine, id: &mut u64, wanted: StepKind) {
    for _ in 0..24 {
        let ctx = game.state().active_flow_context().unwrap();
        let flow = ctx.flow();
        if flow.turn.step == Some(wanted) && matches!(flow.priority, PriorityState::Unavailable) {
            return;
        }
        committed(&pass(game, id));
    }
    panic!("missing declaration step {wanted:?}");
}

pub(super) fn battlefield(game: &MagicEngine, card: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, card)
}

pub(super) fn power(game: &MagicEngine, card: &str) -> i64 {
    game.current_characteristics(battlefield(game, card))
        .unwrap()
        .power
        .unwrap()
        .get()
}

pub(super) fn in_graveyard(game: &MagicEngine, player: PlayerId, card: &str) -> bool {
    let ctx = game.state().active_flow_context().unwrap();
    let definition = game.card_pack().id_for_oracle(card).unwrap();
    let graveyard = ctx
        .objects_in(ctx.location(ZoneKind::Graveyard, Some(player)).unwrap())
        .unwrap();
    ctx.objects().any(|(object, state)| {
        graveyard.contains(&object)
            && state
                .representation
                .card_like()
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                == Some(definition)
    })
}

pub(super) fn stack(game: &MagicEngine) -> usize {
    let ctx = game.state().active_flow_context().unwrap();
    ctx.objects_in(ctx.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

pub(super) fn before_blocks(
    source: &str,
    observer: (&str, PlayerId),
    attackers: &[&str],
    blockers: &[&str],
    response: Option<(PlayerId, &str, &str)>,
) -> MagicEngine {
    let pack = wire_pack(source);
    let card = |oracle: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![card(observer.0, observer.1, ZoneKind::Battlefield)];
    for (player, creatures) in [(A, attackers), (B, blockers)] {
        cards.extend(
            creatures
                .iter()
                .map(|name| card(name, player, ZoneKind::Battlefield)),
        );
        cards.extend((0..4).map(|_| card(BEAR, player, ZoneKind::Library)));
    }
    if let Some((player, spell, land)) = response {
        cards.push(card(spell, player, ZoneKind::Hand));
        cards.push(card(land, player, ZoneKind::Battlefield));
    }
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
    advance(&mut game, &mut id, StepKind::DeclareAttackers);
    let attack = MagicCommand::DeclareAttackers {
        attackers: attackers
            .iter()
            .map(|name| battlefield(&game, name))
            .collect(),
        defender: B,
        bands: vec![],
        attacker_defenders: vec![],
    };
    committed(&issued(&mut game, &mut id, A, &attack));
    advance(&mut game, &mut id, StepKind::DeclareBlockers);
    game
}

pub(super) fn block(game: &mut MagicEngine, pairs: &[(&str, &str)]) {
    let blocks = pairs
        .iter()
        .map(|(blocker, attacker)| BlockAssignment {
            blocker: battlefield(game, blocker),
            attacker: battlefield(game, attacker),
        })
        .collect();
    committed(&issued(
        game,
        &mut 100,
        B,
        &MagicCommand::DeclareBlockers { blocks },
    ));
}

/// A non-authority receives only the public wait. Recreate both possible
/// orders on independent authority roots, binding each root's local IDs.
pub(super) fn ordered(game: &MagicEngine, player: PlayerId, reverse: bool) -> MagicEngine {
    let other = if player == A { B } else { A };
    let waiting = root_with_graph(game, other, |graph| {
        assert!(graph.pending);
        assert_eq!(graph.decision_control.unwrap().authority, player);
        assert!(graph.pending_trigger_order.is_none());
    });
    assert!(matches!(waiting, Err(SimulationError::IncompleteKnowledge)));
    if !reverse {
        let malformed = root_with_graph(game, player, |graph| {
            let queue = &mut graph.pending_trigger_order.as_mut().unwrap().queued;
            assert_eq!(queue.len(), 2);
            let vizier_magic_wire::SemanticQueuedTrigger::Card { announcement, .. } = &mut queue[0]
            else {
                panic!("card trigger required");
            };
            if announcement.captures.len() == 3 {
                announcement.captures.swap(1, 2);
            } else {
                assert_eq!(announcement.captures.len(), 1);
                announcement.captures.clear();
            }
        });
        assert!(matches!(
            malformed,
            Err(SimulationError::IncompleteKnowledge)
        ));
    }
    let mut copy = root(game, player).unwrap();
    let pending = copy.pending_trigger_order_decision().unwrap();
    assert_eq!((pending.authority, pending.player), (player, player));
    assert_eq!(pending.candidates.len(), 2);
    let mut order = pending.candidates.clone();
    assert!(pending.choose(vec![order[0], order[0]]).is_none());
    if reverse {
        order.reverse();
    }
    let command = pending.choose(order).unwrap();
    let mut id = copy.pending_command_id().unwrap().0;
    committed(&issued(&mut copy, &mut id, player, &command));
    assert_eq!(stack(&copy), 2);
    copy
}

pub(super) fn resolve(game: &mut MagicEngine, id: &mut u64) {
    assert!(stack(game) > 0);
    committed(&pass(game, id));
    committed(&pass(game, id));
}

pub(super) fn respond(game: &mut MagicEngine, player: PlayerId, spell: &str, target: &str) {
    let mut id = 200;
    if player == B {
        committed(&pass(game, &mut id));
    }
    let target = battlefield(game, target);
    let object = object_in(game, Some(player), ZoneKind::Hand, spell);
    let MagicOutcome::Suspended(request) =
        issued(game, &mut id, player, &MagicCommand::CastSpell { object })
    else {
        panic!("target required");
    };
    let command = request.choose_single(Target::Object(target)).unwrap();
    id = game.pending_command_id().unwrap().0;
    let answer = issued(game, &mut id, player, &command);
    if let MagicOutcome::SuspendedPayment(payment) = answer {
        let pending = game.pending_command_id().unwrap();
        committed(&issued_payment(game, &payment, pending));
        id = pending.0 + 1;
    } else {
        committed(&answer);
    }
    assert_eq!(stack(game), 2);
    resolve(game, &mut id);
    assert_eq!(stack(game), 1);
}
