//! CR 118.12 and 400.7. Only the captured card's exile successor returns.
use crate::common::{issued, pass, region};
use crate::evidence_payment::{
    A, B, BEAR, CRAB, SHOCK, ZERO, answer, committed, decisions, grave, pay_spell, reject, setup,
    wait,
};
use crate::knight::{object_in, root, tap_mana};
use vizier_magic_wire::state::{MagicEventKind, ObjectRole, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, Target};

const SOURCE: &str = include_str!("lamplight_phoenix.jsonl");
const PHOENIX: &str = "c6f7efad-381c-45ba-9976-159b7e78f7ed";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn death(affordable: bool) -> (MagicEngine, u64) {
    let mut rows = vec![
        (PHOENIX, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (BOLT, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Graveyard),
        (ZERO, A, ZoneKind::Graveyard),
        (CRAB, B, ZoneKind::Graveyard),
    ];
    if affordable {
        rows.push((SHOCK, A, ZoneKind::Graveyard));
    }
    let (mut game, mut id) = setup(SOURCE, rows);
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    let object = object_in(&game, Some(A), ZoneKind::Hand, BOLT);
    let phoenix = object_in(&game, None, ZoneKind::Battlefield, PHOENIX);
    let MagicOutcome::Suspended(choice) =
        issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object })
    else {
        panic!("Bolt target");
    };
    let command = choice.choose_single(Target::Object(phoenix)).unwrap();
    let outcome = issued(&mut game, &mut id, A, &command);
    pay_spell(&mut game, &mut id, outcome);
    for _ in 0..2 {
        committed(&pass(&mut game, &mut id));
    }
    assert_ne!(grave(&game, PHOENIX), phoenix);
    (game, id)
}

fn check(game: &MagicEngine) {
    let dead = grave(game, PHOENIX);
    let foreign = object_in(game, Some(B), ZoneKind::Graveyard, CRAB);
    let pending = game.pending_object_group_decision().unwrap();
    assert_eq!((pending.minimum, pending.maximum), (1, 4));
    assert!(!pending.candidates.contains(&dead));
    assert!(!pending.candidates.contains(&foreign));
    let bear = grave(game, BEAR);
    let bolt = grave(game, BOLT);
    reject(game, vec![dead, bolt]);
    reject(game, vec![bear, bolt]);
    reject(game, vec![foreign]);
    reject(game, vec![bear, bear]);
    let mut declined = game.clone();
    answer(&mut declined, None);
    assert_eq!(grave(&declined, PHOENIX), dead);
    assert_eq!(region(&declined, A, ZoneKind::Graveyard).len(), 5);

    let mut paid = game.clone();
    let evidence = vec![bear, bolt, grave(game, SHOCK), grave(game, ZERO)];
    let start = paid.batches().len();
    answer(&mut paid, Some(evidence.clone()));
    let returned = object_in(&paid, None, ZoneKind::Battlefield, PHOENIX);
    let moves: Vec<_> = paid.batches()[start..]
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| {
            if let MagicEventKind::ZoneChanged(batch) = &event.kind {
                Some(batch.transitions.as_slice())
            } else {
                None
            }
        })
        .flatten()
        .collect();
    let arrival = moves
        .iter()
        .find(|change| change.old_object == dead)
        .unwrap()
        .successors[0]
        .object
        .id;
    assert_ne!(arrival, returned);
    assert!(moves.iter().any(|change| {
        change.old_object == arrival
            && change
                .successors
                .iter()
                .any(|next| next.object.id == returned)
    }));
    for card in evidence {
        assert!(moves.iter().any(|change| change.old_object == card));
    }
    for viewer in [A, B] {
        let copy = root(&paid, viewer).unwrap();
        let id = object_in(&copy, None, ZoneKind::Battlefield, PHOENIX);
        assert!(
            copy.state()
                .active_flow_context()
                .unwrap()
                .objects()
                .any(|(object, row)| {
                    object == id
                        && matches!(&row.role, ObjectRole::Permanent(permanent) if permanent.tapped)
                })
        );
        for oracle in [BEAR, BOLT, SHOCK, ZERO] {
            object_in(&copy, None, ZoneKind::Exile, oracle);
        }
        object_in(&copy, Some(B), ZoneKind::Graveyard, CRAB);
        assert!(region(&copy, A, ZoneKind::Graveyard).is_empty());
    }
}

#[test]
fn combined_cost_tracks_one_return_and_all_evidence() {
    let (mut game, mut id) = death(true);
    decisions(&game, check);
    wait(&mut game, &mut id);
    check(&game);
}

#[test]
fn event_card_never_supplies_the_missing_mana_value() {
    let (game, _) = death(false);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut id = 1;
        let dead = grave(&copy, PHOENIX);
        for _ in 0..2 {
            committed(&pass(&mut copy, &mut id));
        }
        assert_eq!(grave(&copy, PHOENIX), dead);
        assert_eq!(region(&copy, A, ZoneKind::Graveyard).len(), 4);
        assert!(copy.pending_object_group_decision().is_none());
    }
}
