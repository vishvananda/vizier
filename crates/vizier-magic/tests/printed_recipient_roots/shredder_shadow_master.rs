//! The defender is captured by the attack trigger, including after source departure.
use crate::attacking_copies::{
    A, B, C, D, MURDER, SWAMP, attack, life, position, round, tokens, unblocked, verify_copies,
};
use crate::knight::{cast_target, object_in, root};
use vizier_magic_wire::state::ZoneKind;

const SOURCE: &str = include_str!("shredder_shadow_master.jsonl");
const MASTER: &str = "ee82947d-1cf0-4c53-84d4-81f81c6201ee";

#[test]
fn only_other_opponents_and_copied_damage_triggers_survive_departure() {
    let mut game = position(SOURCE, 4, &[MASTER, SWAMP, SWAMP, SWAMP], &[MURDER]);
    let mut id = 1;
    attack(&mut game, &mut id, MASTER, C);
    for viewer in [A, B, C, D] {
        let mut play = root(&game, viewer).expect("other opponents of the attacking player");
        let mut id = 1000;
        let master = object_in(&play, None, ZoneKind::Battlefield, MASTER);
        cast_target(&mut play, &mut id, A, MURDER, master);
        round(&mut play, &mut id);
        object_in(&play, Some(A), ZoneKind::Graveyard, MASTER);
        round(&mut play, &mut id);
        verify_copies(&play, &[B, D], 5);

        let mut combat = root(&play, viewer).expect("nonlegendary copies and delayed sacrifice");
        verify_copies(&combat, &[B, D], 5);
        let mut id = 2000;
        unblocked(&mut combat, &mut id);
        assert_eq!(
            (life(&combat, B), life(&combat, C), life(&combat, D)),
            (7, 20, 7)
        );
        assert!(tokens(&combat).is_empty());
    }
}

#[test]
fn duel_has_no_other_opponent_and_rounds_up_life_lost() {
    let mut game = position(SOURCE, 2, &[MASTER], &[]);
    let mut id = 1;
    attack(&mut game, &mut id, MASTER, B);
    for viewer in [A, B] {
        let mut play = root(&game, viewer).expect("duel attack");
        let mut id = 1000;
        round(&mut play, &mut id);
        assert!(tokens(&play).is_empty());
        unblocked(&mut play, &mut id);
        assert_eq!(life(&play, B), 7);
        object_in(&play, None, ZoneKind::Battlefield, MASTER);
    }
}

#[test]
fn original_and_copies_trigger_separately_and_only_tokens_are_sacrificed() {
    let mut game = position(SOURCE, 4, &[MASTER], &[]);
    let mut id = 1;
    attack(&mut game, &mut id, MASTER, D);
    round(&mut game, &mut id);
    for viewer in [A, B, C, D] {
        let mut play = root(&game, viewer).expect("original and two nonlegendary copies");
        verify_copies(&play, &[B, C], 5);
        let original = object_in(&play, None, ZoneKind::Battlefield, MASTER);
        assert!(
            !play
                .current_characteristics(original)
                .unwrap()
                .type_line
                .supertypes
                .is_empty()
        );
        let mut id = 1000;
        unblocked(&mut play, &mut id);
        assert_eq!((life(&play, B), life(&play, C), life(&play, D)), (7, 7, 7));
        assert!(tokens(&play).is_empty());
        assert_eq!(
            object_in(&play, None, ZoneKind::Battlefield, MASTER),
            original
        );
    }
}
