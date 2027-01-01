use crate::common::pass;
use crate::knight::{object_in, root};
use crate::vote_helpers::{A, B, BEAR, open, reject_bad_evidence, vote};
use vizier_core::PlayerId;
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{MagicEngine, MagicOutcome};

const SOURCE: &str = include_str!("grudge_vote.jsonl");
const KEEPER: &str = "ffbf8459-fda2-4c1d-9841-c001c37d2141";

fn life(game: &MagicEngine, player: PlayerId) -> i64 {
    let flow = game.state().active_flow_context().unwrap();
    flow.instance().players.get(&player).unwrap().life.get()
}

#[test]
fn grudge_keeper_survives_source_exile_in_both_recipient_roots() {
    for (other_vote, expected) in [(BEAR, 18), (KEEPER, 20)] {
        let (mut game, mut id) = open(SOURCE, &[(KEEPER, B)]);
        vote(&mut game, &mut id, A, KEEPER, false);
        vote(&mut game, &mut id, B, other_vote, true);
        object_in(&game, None, ZoneKind::Exile, KEEPER);
        assert_eq!(life(&game, A), 20);
        reject_bad_evidence(&game);
        for viewer in [A, B] {
            let mut copy = root(&game, viewer).unwrap();
            let mut next = id + 100;
            for _ in 0..2 {
                assert!(matches!(
                    pass(&mut copy, &mut next),
                    MagicOutcome::Committed(_)
                ));
            }
            for seat in [A, B] {
                let after = root(&copy, seat).unwrap();
                assert_eq!(life(&after, A), expected);
                assert_eq!(life(&after, B), 20);
                object_in(&after, None, ZoneKind::Exile, KEEPER);
            }
        }
    }
}
