//! Printed 0-loyalty restock across a private discard-placement decision.
use crate::common::{finish_payment, pass, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{CardDefId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CHANDRA: &str = "0c2a9131-f3d7-4f71-8bcc-3c169574b2e3";
const LENG: &str = "867def48-4be8-4056-bcf1-d6b00450b9a3";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SOURCES: &str = include_str!("chandra_restock_sources.jsonl");

fn definition(engine: &MagicEngine, object: ObjectId) -> CardDefId {
    engine
        .state()
        .active_flow_context()
        .unwrap()
        .objects()
        .find(|(id, _)| *id == object)
        .unwrap()
        .1
        .representation
        .card_like()
        .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
        .unwrap()
}

fn zone_definitions(engine: &MagicEngine, player: PlayerId, zone: ZoneKind) -> Vec<CardDefId> {
    let mut result = region(engine, player, zone)
        .into_iter()
        .map(|object| definition(engine, object))
        .collect::<Vec<_>>();
    result.sort_unstable();
    result
}

fn before_choice() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (CHANDRA, A, ZoneKind::Hand),
        (LENG, A, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Hand),
        (FOREST, A, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 6));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            9,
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
        MatchId([177; 16]),
        [177; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 6);
    let spell = object_in(&game, Some(A), ZoneKind::Hand, CHANDRA);
    let cast = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: spell },
    );
    finish_payment(&mut game, &mut id, cast);
    resolve(&mut game, &mut id);
    let chandra = object_in(&game, None, ZoneKind::Battlefield, CHANDRA);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: chandra,
                ability_ordinal: 1,
            },
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "0 ability: {outcome:?}"
    );
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let outcome = pass(&mut game, &mut id);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedDiscardPlacement(_)
        ),
        "Leng resolution prefix: {outcome:?}"
    );
    assert!(
        game.pending_discard_placement_decision().is_some(),
        "Leng choice missing after resolution prefix"
    );
    (game, id)
}

fn choose_and_compare(mut game: MagicEngine, place: bool) {
    let decision = game
        .pending_discard_placement_decision()
        .expect("placement");
    assert_eq!(decision.player, A);
    let hand_before = zone_definitions(&game, A, ZoneKind::Hand);
    assert_eq!(decision.cards.len(), hand_before.len());
    assert!(hand_before.len() >= 2);
    assert!(region(&game, A, ZoneKind::Graveyard).is_empty());
    let plains = object_in(&game, Some(A), ZoneKind::Hand, PLAINS);
    assert!(decision.cards.contains(&plains));
    let placement = if place { vec![plains] } else { Vec::new() };
    let command = decision.choose(placement).expect("legal placement");
    let mut id = game.pending_command_id().expect("original command").0;
    let result = submit(&mut game, &mut id, A, command);
    assert!(
        matches!(result, MagicOutcome::Committed(_)),
        "resume: {result:?}"
    );
    assert!(game.pending_discard_placement_decision().is_none());
    let hand_after = zone_definitions(&game, A, ZoneKind::Hand);
    let graveyard = zone_definitions(&game, A, ZoneKind::Graveyard);
    assert_eq!(hand_after.len(), hand_before.len() + 1);
    assert_eq!(graveyard.len(), hand_before.len() - usize::from(place));
    let plains_def = game.card_pack().id_for_oracle(PLAINS).unwrap();
    assert_eq!(graveyard.contains(&plains_def), !place);
    assert_eq!(hand_after.contains(&plains_def), place);
    view_roundtrip_and_root(&game, A, "chandra", "restock resolved");
    view_roundtrip_and_root(&game, B, "chandra", "restock resolved");
}

#[test]
fn printed_chandra_zero_leng_choice_resumes_from_independent_root() {
    let (game, _) = before_choice();
    let pending = game.pending_discard_placement_decision().unwrap();
    assert_eq!(pending.player, A);
    let mut wrong_actor = game.clone();
    let before = wrong_actor.state().clone();
    let mut wrong_id = wrong_actor.pending_command_id().unwrap().0;
    let rejected = submit(
        &mut wrong_actor,
        &mut wrong_id,
        B,
        pending.choose(Vec::new()).expect("legal chooser action"),
    );
    assert!(
        matches!(rejected, MagicOutcome::Rejected(_)),
        "wrong actor: {rejected:?}"
    );
    assert_eq!(wrong_actor.state(), &before);
    assert!(matches!(
        root(&game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    for place in [false, true] {
        let branch = root(&game, A).expect("serialized chooser root");
        choose_and_compare(branch, place);
        choose_and_compare(game.clone(), place);
    }
}
