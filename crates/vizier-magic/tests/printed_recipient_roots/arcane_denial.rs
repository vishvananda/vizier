//! Two independent registrations and the spell controller's draw decision.
use crate::common::{advance_quietly, issued, issued_payment, pass, region, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DENIAL: &str = "ab1cc360-b9de-48d9-9983-4dfe4a7d2a37";
const SPELL: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const HERALD: &str = "f21c3d22-6149-475f-ae6e-37a25ef020e5";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn stack_size(game: &MagicEngine) -> usize {
    let context = game.state().active_flow_context().unwrap();
    context
        .objects_in(context.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn hands(game: &MagicEngine) -> [usize; 2] {
    [A, B].map(|player| region(game, player, ZoneKind::Hand).len())
}

fn both(game: &MagicEngine) {
    for viewer in [A, B] {
        let copy = root(game, viewer).unwrap();
        assert_eq!(hands(&copy), hands(game));
        assert_eq!(stack_size(&copy), stack_size(game));
    }
}

fn actor_root(game: &MagicEngine, actor: PlayerId) -> MagicEngine {
    let viewer = if actor == A { B } else { A };
    let mut private = false;
    let other = root_with_graph(game, viewer, |graph| {
        private = graph.is_private_wait_for(viewer);
    });
    if private {
        assert!(matches!(other, Err(SimulationError::IncompleteKnowledge)));
    } else {
        let other = other.unwrap();
        assert!(
            other
                .pending_trigger_order_decision()
                .is_none_or(|v| v.authority == actor)
        );
        assert!(
            other
                .pending_value_decision()
                .is_none_or(|v| v.authority == actor)
        );
    }
    root(game, actor).unwrap()
}

fn response(protected: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("arcane_denial.jsonl"));
    let mut rows = vec![
        (SPELL, A, ZoneKind::Hand),
        (DENIAL, B, ZoneKind::Hand),
        (ISLAND, B, ZoneKind::Battlefield),
        (ISLAND, B, ZoneKind::Battlefield),
    ];
    if protected {
        rows.push((HERALD, B, ZoneKind::Battlefield));
    }
    for seat in [A, B] {
        for name in [FOREST, MOUNTAIN, PLAINS, FOREST] {
            rows.push((name, seat, ZoneKind::Library));
        }
    }
    let cards = rows
        .into_iter()
        .map(|(name, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(name).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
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
    for _ in 0..12 {
        let context = game.state().active_flow_context().unwrap();
        if context.flow().turn.phase == PhaseKind::PrecombatMain {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    both(&game);
    let object = object_in(&game, Some(A), ZoneKind::Hand, SPELL);
    assert!(matches!(
        issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object }),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let object = object_in(&game, Some(B), ZoneKind::Hand, DENIAL);
    assert!(matches!(
        issued(&mut game, &mut id, B, &MagicCommand::CastSpell { object }),
        MagicOutcome::Suspended(_)
    ));
    let mut game = root(&game, B).unwrap();
    let target = object_in(&game, None, ZoneKind::Stack, SPELL);
    let targets = game.pending_target_decision().unwrap();
    let command = targets.choose_single(Target::Object(target)).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    match issued(&mut game, &mut id, B, &command) {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(_) => {
            game = root(&game, B).unwrap();
            let pending = game.pending_command_id().unwrap();
            let payment = game.pending_payment().unwrap();
            assert!(matches!(
                issued_payment(&mut game, &payment, pending),
                MagicOutcome::Committed(_)
            ));
            id = pending.0 + 1;
        }
        outcome => panic!("unexpected payment outcome {outcome:?}"),
    }
    assert_eq!(stack_size(&game), 2);
    both(&game);
    (game, id)
}

fn upkeep(game: &MagicEngine, mut id: u64, seat: PlayerId, protected: bool) -> MagicEngine {
    let mut copy = root(game, seat).unwrap();
    let initial = hands(&copy);
    resolve(&mut copy, &mut id);
    assert_eq!(stack_size(&copy), usize::from(protected));
    object_in(&copy, Some(B), ZoneKind::Graveyard, DENIAL);
    if protected {
        resolve(&mut copy, &mut id);
        object_in(&copy, None, ZoneKind::Battlefield, SPELL);
    } else {
        object_in(&copy, Some(A), ZoneKind::Graveyard, SPELL);
    }
    both(&copy);
    let mut copy = root(&copy, seat).unwrap();
    for _ in 0..32 {
        if copy.pending_trigger_order_decision().is_some() {
            break;
        }
        assert!(matches!(
            advance_quietly(&mut copy, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    assert_eq!(hands(&copy), initial);
    let context = copy.state().active_flow_context().unwrap();
    assert_eq!(context.flow().turn.step, Some(StepKind::Upkeep));
    let pending = copy.pending_trigger_order_decision().unwrap();
    assert_eq!((pending.authority, pending.player), (B, B));
    assert_eq!(pending.candidates.len(), 2);
    copy
}

fn ordered(game: &MagicEngine, reverse: bool) -> (MagicEngine, u64) {
    let mut copy = actor_root(game, B);
    let pending = copy.pending_trigger_order_decision().unwrap();
    assert!(pending.choose(vec![pending.candidates[0]; 2]).is_none());
    let mut order = pending.candidates.clone();
    if reverse {
        order.reverse();
    }
    let command = pending.choose(order).unwrap();
    let mut id = copy.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut copy, &mut id, B, &command),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(stack_size(&copy), 2);
    both(&copy);
    (copy, id)
}

fn draw(game: &MagicEngine, reverse: bool, count: u16, viewer: PlayerId) {
    let (ordered, mut id) = ordered(game, reverse);
    let mut copy = root(&ordered, viewer).unwrap();
    let [a, b] = hands(&copy);
    if !reverse {
        resolve(&mut copy, &mut id);
        assert_eq!(hands(&copy), [a, b + 1]);
        assert_eq!(stack_size(&copy), 1);
        both(&copy);
    }
    // The second pass commits and opens the resolving player's choice.
    crate::knight::resolve(&mut copy, &mut id);
    let mut copy = actor_root(&copy, A);
    let decision = copy.pending_value_decision().unwrap();
    assert_eq!((decision.player, decision.authority), (A, A));
    assert_eq!(
        decision.candidates,
        (0..=2).map(DecisionValue::VoteOption).collect::<Vec<_>>()
    );
    let command = MagicCommand::ChooseValue {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        value: DecisionValue::VoteOption(count),
    };
    let mut id = copy.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut copy, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
    if reverse {
        assert_eq!(hands(&copy), [a + usize::from(count), b]);
        assert_eq!(stack_size(&copy), 1);
        both(&copy);
        resolve(&mut copy, &mut id);
    }
    assert_eq!(hands(&copy), [a + usize::from(count), b + 1]);
    assert_eq!(stack_size(&copy), 0);
    both(&copy);
}

#[test]
fn both_trigger_orders_and_every_draw_count_survive_recipient_reconstruction() {
    let (game, id) = response(false);
    for seat in [A, B] {
        let question = upkeep(&game, id, seat, false);
        for reverse in [false, true] {
            for amount in 0..=2 {
                draw(&question, reverse, amount, seat);
            }
        }
    }
}

#[test]
fn an_uncounterable_spell_still_leaves_both_upkeep_triggers() {
    let (game, id) = response(true);
    for seat in [A, B] {
        let question = upkeep(&game, id, seat, true);
        draw(&question, false, 2, seat);
    }
}
