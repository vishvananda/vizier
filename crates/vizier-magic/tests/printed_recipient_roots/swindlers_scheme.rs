//! The caster of a countered spell is offered the revealed card while the
//! ability resolves (rules 608.2g and 608.2h). The root of each recipient
//! keeps that offer.
use crate::common::{
    advance_quietly, finish_payment, pass, submit, view_roundtrip_and_root, wire_pack,
};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SCHEME: &str = "e3ff6134-10dd-4565-afcb-0f41a2933d19";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const RUNECLAW: &str = "ec49dfcf-d16d-4621-af4b-4a6f09043221";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SOURCES: &str = include_str!("swindlers_scheme_sources.jsonl");

fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (SCHEME, A, ZoneKind::Battlefield),
        (BEARS, B, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((FOREST, B, ZoneKind::Battlefield), 2));
    rows.extend(std::iter::repeat_n((RUNECLAW, A, ZoneKind::Library), 3));
    rows.extend(std::iter::repeat_n((ISLAND, B, ZoneKind::Library), 3));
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
    MagicEngine::new_puzzle(
        MatchId([90; 16]),
        [90; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

#[test]
fn an_offer_to_the_caster_of_a_countered_spell_survives_both_recipient_roots() {
    let mut game = fixture();
    let mut id = 1;
    // Player A starts. Player B casts at a sorcery time of their own turn.
    loop {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.normal_turn_player == B && turn.phase == PhaseKind::PrecombatMain {
            break;
        }
        let outcome = advance_quietly(&mut game, &mut id);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    tap_mana(&mut game, &mut id, B, FOREST, 2);
    let bears = object_in(&game, Some(B), ZoneKind::Hand, BEARS);
    let outcome = submit(
        &mut game,
        &mut id,
        B,
        MagicCommand::CastSpell { object: bears },
    );
    finish_payment(&mut game, &mut id, outcome);
    // The trigger of the Scheme resolves, and A is asked to reveal.
    for _ in 0..4 {
        if game.pending_value_decision().is_some() {
            break;
        }
        pass(&mut game, &mut id);
    }
    let choice = game.pending_value_decision().expect("reveal question");
    id = game.pending_command_id().expect("reveal command").0;
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::Bool(true),
        },
    );
    let MagicOutcome::SuspendedObjectChoice(offer) = outcome else {
        panic!("offer: {outcome:?}");
    };
    assert_eq!(offer.candidates.len(), 1);

    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "swindlers-scheme", "offer");
    }
    // A view of the other player holds no authority to answer.
    match root(&game, A) {
        Ok(_) | Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer root: {error:?}"),
    }
    let mut copy = root(&game, B).expect("root of the chooser");
    let mut command = copy.pending_command_id().expect("offer command").0;
    let decision = copy.pending_object_choice_decision().expect("offer");
    let card = decision.candidates[0];
    let outcome = submit(&mut copy, &mut command, B, decision.choose(card).unwrap());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    resolve(&mut copy, &mut command);
    object_in(&copy, None, ZoneKind::Battlefield, RUNECLAW);
    object_in(&copy, Some(B), ZoneKind::Graveyard, BEARS);
}
