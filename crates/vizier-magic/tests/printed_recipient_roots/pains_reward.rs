use crate::bidding::{A, B, answer, committed, forged_raise, life, question, start, waiting};
use crate::common::region;
use crate::knight::root;
use vizier_magic_wire::state::ZoneKind;

const SOURCE: &str = include_str!("pains_reward.jsonl");
const REWARD: &str = "4608c663-e088-40ca-a915-b6e39253eb98";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

#[test]
fn opening_zero_and_multiple_raises_draw_only_for_the_high_bidder() {
    let mut game = start(SOURCE, REWARD, SWAMP, 3, None);
    question(&game, A, 0);
    waiting(&answer(&mut game, A, Some(0)));
    question(&game, B, 1);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let before = region(&copy, A, ZoneKind::Hand).len();
        committed(&answer(&mut copy, B, None));
        assert_eq!(region(&copy, A, ZoneKind::Hand).len(), before + 4);
        assert_eq!(life(&copy, A), 20);
    }
    waiting(&answer(&mut game, B, Some(3)));
    question(&game, A, 4);
    waiting(&answer(&mut game, A, Some(4)));
    question(&game, B, 5);
    waiting(&answer(&mut game, B, Some(9)));
    question(&game, A, 10);
    forged_raise(&game);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let prior_hand = region(&copy, A, ZoneKind::Hand).len();
        let prior_library = region(&copy, B, ZoneKind::Library).len();
        committed(&answer(&mut copy, A, None));
        assert_eq!((life(&copy, A), life(&copy, B)), (20, 11));
        assert_eq!(region(&copy, A, ZoneKind::Hand).len(), prior_hand);
        assert_eq!(region(&copy, B, ZoneKind::Library).len(), prior_library - 4);
        assert_eq!(region(&copy, B, ZoneKind::Hand).len(), 4);
    }
    committed(&answer(&mut game, A, None));
    for viewer in [A, B] {
        let copy = root(&game, viewer).expect("settled reward");
        assert_eq!(life(&copy, B), 11);
        assert_eq!(region(&copy, B, ZoneKind::Hand).len(), 4);
        assert!(copy.pending_variable_decision().is_none());
    }
}
