//! Two unblocked attacks, then ordinary land plays and targeted casts.
use crate::common::issued;
use crate::hidden_grants::{
    A, B, FOREST, SHOCK, cast, check_forgeries, fixture, next_main, private_roots, rejected,
    until_exile,
};
use crate::knight::{object_in, root};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome};

const SOURCE: &str = include_str!("ixhel.jsonl");
const IXHEL: &str = "9fb7982f-fe35-4dea-a515-a0039ddbbaec";

fn end_step(prize: &str) -> MagicEngine {
    let mut game = fixture(SOURCE, IXHEL, prize);
    until_exile(&mut game, Some(IXHEL));
    game
}

#[test]
fn poison_grant_has_private_targets_and_issued_payment() {
    let game = end_step(SHOCK);
    check_forgeries(&game);
    for copy in private_roots(&game, SHOCK) {
        let resolved = cast(copy, SHOCK);
        let spell = object_in(&resolved, Some(B), ZoneKind::Graveyard, SHOCK);
        assert_eq!(resolved.object_owner(spell), Some(B));
        let view = resolved.project(B);
        assert_eq!(view.players.iter().find(|p| p.id == B).unwrap().life, 14);
    }
}

#[test]
fn land_waits_for_main_and_keeps_its_owner() {
    let game = end_step(FOREST);
    for mut copy in private_roots(&game, FOREST) {
        let object = object_in(&copy, None, ZoneKind::Exile, FOREST);
        let command = MagicCommand::PlayLand { object };
        rejected(&copy, &command);
        next_main(&mut copy);
        let mut id = 900;
        let outcome = issued(&mut copy, &mut id, A, &command);
        assert!(
            matches!(&outcome, MagicOutcome::Committed(_)),
            "{outcome:?}"
        );
        let land = object_in(&copy, None, ZoneKind::Battlefield, FOREST);
        assert_eq!(copy.object_owner(land), Some(B));
        assert_eq!(
            copy.current_characteristics(land).unwrap().controller,
            Some(A)
        );
        for viewer in [A, B] {
            root(&copy, viewer).expect("after foreign land play");
        }
    }
}
