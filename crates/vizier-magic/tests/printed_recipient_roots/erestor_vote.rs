use crate::common::{issued, pass, region, view_roundtrip_and_root};
use crate::knight::{object_in, root, root_with_graph};
use crate::vote_helpers::{A, B, BEAR, CRAB, open, reject_bad_evidence, vote};
use vizier_magic_wire::state::{ObjectRole, ZoneKind};
use vizier_magic_wire::{MagicEngine, MagicOutcome};

const SOURCE: &str = include_str!("erestor_vote.jsonl");
const ERESTOR: &str = "b65e1dff-9423-4840-a6af-78cb3e6f4f31";
const REPRESENTATIVE: &str = "8877b896-8458-4828-9ff6-9e0ecc180cf7";

fn assert_one_treasure(game: &MagicEngine) {
    let context = game.state().active_flow_context().unwrap();
    let mut tokens = context.objects().filter(|(_, row)| row.is_token());
    let (_, token) = tokens.next().unwrap();
    assert!(tokens.next().is_none());
    assert!(matches!(&token.role, ObjectRole::Permanent(p) if p.base_controller == B && !p.tapped));
    let card = token.representation.card_like().unwrap();
    let vizier_magic_wire::state::CardSubstrate::Token { definition, .. } = &card.substrate else {
        panic!("expected token");
    };
    let catalog = game.card_pack().catalog();
    let treasure = catalog.token(*definition).unwrap();
    assert_eq!(treasure.abilities.len(), 1);
    let name = catalog.registries.card_names.get(treasure.name).unwrap();
    assert!(name.external_id.contains("Treasure"));
}

#[test]
fn erestor_mixed_votes_scry_after_treasure_from_both_recipient_roots() {
    let (mut game, mut id) = open(SOURCE, &[(ERESTOR, A), (REPRESENTATIVE, B)]);
    vote(&mut game, &mut id, A, BEAR, false);
    vote(&mut game, &mut id, B, CRAB, false);
    assert!(
        root_with_graph(&game, B, |graph| {
            graph.pending_voting.as_mut().unwrap().answers[0] = None;
        })
        .is_err()
    );
    vote(&mut game, &mut id, B, BEAR, true);
    object_in(&game, None, ZoneKind::Exile, BEAR);
    object_in(&game, None, ZoneKind::Battlefield, CRAB);
    reject_bad_evidence(&game);
    for viewer in [A, B] {
        let mut stacked = root(&game, viewer).unwrap();
        let mut next = id + 100;
        assert!(matches!(
            pass(&mut stacked, &mut next),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            pass(&mut stacked, &mut next),
            MagicOutcome::SuspendedObjectGroup(_)
        ));
        assert_one_treasure(&stacked);
        for seat in [A, B] {
            view_roundtrip_and_root(&stacked, seat, "Erestor", "scry");
        }
        let mut copy = root(&stacked, A).unwrap();
        let mut answer_id = copy.pending_command_id().unwrap().0;
        let pending = copy.pending_object_group_decision().unwrap();
        assert_eq!(pending.authority, A);
        assert_eq!((pending.minimum, pending.maximum), (0, 1));
        let mut library = region(&copy, A, ZoneKind::Library);
        let top = library.pop().unwrap();
        assert_eq!(pending.candidates, [top]);
        let draw = library.pop().unwrap();
        assert!(region(&copy, A, ZoneKind::Hand).is_empty());
        let answer = pending.choose(vec![top]).unwrap();
        assert!(matches!(
            issued(&mut copy, &mut answer_id, A, &answer),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(region(&copy, A, ZoneKind::Hand).len(), 1);
        assert_eq!(region(&copy, A, ZoneKind::Library)[0], top);
        assert!(!region(&copy, A, ZoneKind::Library).contains(&draw));
        for seat in [A, B] {
            let after = root(&copy, seat).unwrap();
            assert_one_treasure(&after);
            assert_eq!(region(&after, A, ZoneKind::Hand).len(), 1);
            assert!(region(&after, B, ZoneKind::Hand).is_empty());
        }
    }
}
