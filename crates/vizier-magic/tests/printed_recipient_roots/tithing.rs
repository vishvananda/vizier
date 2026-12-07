//! Printed Tithing Blade entry choice survives an independent recipient root.
use crate::common::{finish_payment, pass, region, submit, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BLADE: &str = "883a4180-9ede-4249-a4b8-3a29c998fb63";
const CAT: &str = "c623bc4b-7fc1-4bc1-84e9-71c301dd402f";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn fixture(opposing_creatures: usize) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("tithing-sources.jsonl"));
    let mut rows = vec![(BLADE, A, ZoneKind::Hand), (CAT, A, ZoneKind::Battlefield)];
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), 2));
    rows.extend(std::iter::repeat_n(
        (CAT, B, ZoneKind::Battlefield),
        opposing_creatures,
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((SWAMP, player, ZoneKind::Library), 4));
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
        MatchId([148; 16]),
        [148; 32],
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
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, SWAMP, 2);
    let blade = object_in(&game, Some(A), ZoneKind::Hand, BLADE);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: blade },
    );
    finish_payment(&mut game, &mut id, outcome);
    resolve(&mut game, &mut id);
    (game, id)
}

fn count_cats(game: &MagicEngine, controller: PlayerId) -> usize {
    let definition = game.card_pack().id_for_oracle(CAT).unwrap();
    game.state().active_flow_context().unwrap().objects().filter(|(_, object)| {
        object.representation.card_like().and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition) == Some(definition)
            && matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.base_controller == controller)
    }).count()
}

#[test]
fn printed_tithing_blade_pending_sacrifice_and_empty_opponent_rebuild() {
    let (mut game, mut id) = fixture(2);
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let outcome = pass(&mut game, &mut id);
    let decision = match outcome {
        MagicOutcome::SuspendedObjectGroup(decision) => decision,
        // A trigger can commit the start of resolution and publish its choice
        // at that same boundary. Inspect the actual pending decision.
        MagicOutcome::Committed(_) => game
            .pending_object_group_decision()
            .expect("committed trigger resolution publishes its sacrifice choice"),
        other => panic!("sacrifice choice: {other:?}"),
    };
    assert_eq!(decision.player, B);
    assert_eq!((decision.minimum, decision.maximum), (1, 1));
    assert_eq!(decision.candidates.len(), 2);
    assert_eq!(count_cats(&game, A), 1);
    assert_eq!(count_cats(&game, B), 2);
    assert!(
        root(&game, A).is_err(),
        "the nonchooser has no authority over the pending choice"
    );
    let mut resumed = root(&game, B).expect("chooser independent root");
    let restored = resumed
        .pending_object_group_decision()
        .expect("restored sacrifice choice");
    assert_eq!(restored.player, B);
    assert_eq!(restored.candidates.len(), 2);
    let command = restored.choose(vec![restored.candidates[0]]).unwrap();
    let mut resumed_id = resumed.pending_command_id().unwrap().0;
    let outcome = submit(&mut resumed, &mut resumed_id, B, command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(count_cats(&resumed, A), 1);
    assert_eq!(count_cats(&resumed, B), 1);
    assert_eq!(region(&resumed, B, ZoneKind::Graveyard).len(), 1);
    for viewer in [A, B] {
        let copy = root(&resumed, viewer).expect("completed recipient root");
        assert_eq!(count_cats(&copy, A), 1);
        assert_eq!(count_cats(&copy, B), 1);
        assert_eq!(region(&copy, B, ZoneKind::Graveyard).len(), 1);
    }

    let (mut empty, mut empty_id) = fixture(0);
    resolve(&mut empty, &mut empty_id);
    assert!(empty.pending_object_group_decision().is_none());
    assert_eq!(count_cats(&empty, A), 1);
    assert!(region(&empty, B, ZoneKind::Graveyard).is_empty());
    for viewer in [A, B] {
        let copy = root(&empty, viewer).expect("empty-opponent root");
        assert_eq!(count_cats(&copy, A), 1);
        assert!(region(&copy, B, ZoneKind::Graveyard).is_empty());
    }
}
