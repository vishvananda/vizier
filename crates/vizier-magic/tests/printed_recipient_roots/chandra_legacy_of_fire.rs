//! Chandra's counter-removal receipt through independent recipient roots.
use crate::common::{issued, issued_payment, pass, region, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CHANDRA: &str = "8dfa789d-ae1c-4f18-a55c-f49a363a5e33";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SOURCE: &str = include_str!("chandra_legacy_of_fire.jsonl");

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![(CHANDRA, A, ZoneKind::Hand)];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 5));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            5,
        ));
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
        MatchId([213; 16]),
        [213; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..32 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("first main phase")
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "chandra-legacy-of-fire", stage);
    }
}

// Chandra enters with loyalty counters only in this fixture.
fn chandra_counters(game: &MagicEngine) -> i64 {
    let chandra = object_in(game, None, ZoneKind::Battlefield, CHANDRA);
    let flow = game.state().active_flow_context().unwrap();
    flow.objects()
        .find(|(id, _)| *id == chandra)
        .unwrap()
        .1
        .counters
        .values()
        .map(|count| count.get())
        .sum()
}

fn exile_count(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Exile, None).unwrap())
        .unwrap()
        .len()
}

fn resolve_choice(pending: &MagicEngine, remove: bool) {
    let mut chooser = root(pending, A).expect("chooser independent root");
    let chandra = object_in(&chooser, None, ZoneKind::Battlefield, CHANDRA);
    let choice = chooser
        .pending_object_group_decision()
        .expect("removal choice");
    assert_eq!(choice.player, A);
    assert_eq!(choice.authority, A);
    assert_eq!(choice.minimum, 0);
    assert!(choice.candidates.contains(&chandra));
    let command = choice
        .choose(if remove { vec![chandra] } else { vec![] })
        .expect("counter removal selection");
    let mut id = chooser.pending_command_id().unwrap().0;
    let outcome = issued(&mut chooser, &mut id, A, &command);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "choice: {outcome:?}"
    );
    assert_eq!(chandra_counters(&chooser), if remove { 2 } else { 3 });
    assert_eq!(exile_count(&chooser), usize::from(remove));
    assert_eq!(
        region(&chooser, A, ZoneKind::Library).len(),
        if remove { 4 } else { 5 }
    );
    if remove {
        object_in(&chooser, None, ZoneKind::Exile, MOUNTAIN);
    }
    views(
        &chooser,
        if remove {
            "one removed"
        } else {
            "none removed"
        },
    );
    for viewer in [A, B] {
        let copy = root(&chooser, viewer).expect("resolved independent root");
        assert_eq!(chandra_counters(&copy), if remove { 2 } else { 3 });
        assert_eq!(exile_count(&copy), usize::from(remove));
    }
}

#[test]
fn printed_chandra_legacy_of_fire_counter_receipt_survives_recipient_roots() {
    let (mut game, mut id) = fixture();
    views(&game, "initial");
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 5);
    let object = object_in(&game, Some(A), ZoneKind::Hand, CHANDRA);
    let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "cast: {outcome:?}"
    );
    views(&game, "payment");
    let mut payer = root(&game, A).expect("payer independent root");
    let payment = payer.pending_payment().unwrap();
    let pending_id = payer.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(&mut payer, &payment, pending_id),
        MagicOutcome::Committed(_)
    ));
    let mut id = pending_id.0 + 1;
    assert!(matches!(
        pass(&mut payer, &mut id),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut payer, &mut id),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(chandra_counters(&payer), 3);
    views(&payer, "entered");
    let chandra = object_in(&payer, None, ZoneKind::Battlefield, CHANDRA);
    let activation = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: chandra,
            ability_ordinal: 2,
        },
    };
    let result = issued(&mut payer, &mut id, A, &activation);
    assert!(
        matches!(result, MagicOutcome::Committed(_)),
        "zero activation: {result:?}"
    );
    assert!(matches!(
        pass(&mut payer, &mut id),
        MagicOutcome::Committed(_)
    ));
    let result = pass(&mut payer, &mut id);
    assert!(
        matches!(result, MagicOutcome::SuspendedObjectGroup(_)),
        "removal: {result:?}"
    );
    views(&payer, "pending removal");
    assert!(matches!(
        root(&payer, B),
        Err(vizier_magic_wire::SimulationError::IncompleteKnowledge)
    ));
    resolve_choice(&payer, false);
    resolve_choice(&payer, true);
}
