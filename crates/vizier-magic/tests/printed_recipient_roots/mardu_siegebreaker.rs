//! Linked exile, actual created-object receipt, and the next end step.
use crate::attacking_copies::{
    A, B, BEAR, C, MURDER, SWAMP, attack, committed, life, position, round, tokens, unblocked,
    verify_copies,
};
use crate::common::{finish_payment, issued, submit};
use crate::knight::{cast_target, object_in, root};
use vizier_magic_wire::state::{StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, Target};

const SOURCE: &str = include_str!("mardu_siegebreaker.jsonl");
const BREAKER: &str = "1f82e4b9-e67f-4f34-ac4c-57b0b300ee42";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const LIVES: &str = "84dc94b2-95fb-4d53-aaa2-191cb645639f";

fn attacking() -> MagicEngine {
    let mut game = position(
        SOURCE,
        3,
        &[
            BEAR, LIVES, MOUNTAIN, PLAINS, SWAMP, SWAMP, SWAMP, SWAMP, SWAMP,
        ],
        &[BREAKER, MURDER],
    );
    let mut id = 1;
    let object = object_in(&game, Some(A), ZoneKind::Hand, BREAKER);
    let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    finish_payment(&mut game, &mut id, outcome);
    round(&mut game, &mut id);
    let target = game.pending_target_decision().expect("optional exile");
    let bear = object_in(&game, None, ZoneKind::Battlefield, BEAR);
    let source = object_in(&game, None, ZoneKind::Battlefield, BREAKER);
    assert_eq!(target.groups[0].legal_targets, vec![Target::Object(bear)]);
    assert!(target.decline().is_some());
    let choose = target.choose_single(Target::Object(bear)).unwrap();
    let mut invalid = choose.clone();
    let MagicCommand::ChooseTargets { groups, .. } = &mut invalid else {
        panic!("expected targets");
    };
    groups[0].targets = vec![Target::Object(source)];
    id = game.pending_command_id().unwrap().0;
    let before = game.state().canonical_hash();
    assert!(matches!(
        submit(&mut game, &mut id, A, invalid),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(game.state().canonical_hash(), before);
    committed(&issued(&mut game, &mut id, A, &choose));
    round(&mut game, &mut id);
    object_in(&game, None, ZoneKind::Exile, BEAR);
    attack(&mut game, &mut id, BREAKER, C);
    game
}

#[test]
fn each_opponent_copies_and_sacrifices_survivors_at_next_end_step() {
    let game = attacking();
    for viewer in [A, B, C] {
        let mut copy = root(&game, viewer).expect("linked exile and attack trigger");
        let mut id = 1000;
        round(&mut copy, &mut id);
        verify_copies(&copy, &[B, B, C, C], 2);

        let mut play = root(&copy, viewer).expect("created set and stated attackers");
        let copies = verify_copies(&play, &[B, B, C, C], 2);
        let mut id = 2000;
        cast_target(&mut play, &mut id, A, MURDER, copies[3].1);
        round(&mut play, &mut id);
        verify_copies(&play, &[B, B, C], 2);
        unblocked(&mut play, &mut id);
        assert_eq!((life(&play, B), life(&play, C)), (16, 14));
        assert_eq!(tokens(&play).len(), 3);
        round(&mut play, &mut id);
        assert_eq!(
            play.state().active_flow_context().unwrap().flow().turn.step,
            Some(StepKind::End),
        );
        assert_eq!(tokens(&play).len(), 3);
        round(&mut play, &mut id);
        assert!(tokens(&play).is_empty());
        object_in(&play, None, ZoneKind::Exile, BEAR);
        object_in(&play, None, ZoneKind::Battlefield, BREAKER);
    }
}

#[test]
fn departure_releases_exile_before_attack_resolves() {
    let game = attacking();
    for viewer in [A, B, C] {
        let mut play = root(&game, viewer).expect("attack trigger before release");
        let mut id = 3000;
        let breaker = object_in(&play, None, ZoneKind::Battlefield, BREAKER);
        cast_target(&mut play, &mut id, A, MURDER, breaker);
        round(&mut play, &mut id);
        object_in(&play, None, ZoneKind::Battlefield, BEAR);
        object_in(&play, Some(A), ZoneKind::Graveyard, BREAKER);
        round(&mut play, &mut id);
        assert!(tokens(&play).is_empty());
        unblocked(&mut play, &mut id);
        assert_eq!((life(&play, B), life(&play, C)), (20, 20));
    }
}
