use super::{CONVERTED_CAST, can_elect, cost_id};
use crate::game::test_support::{Driver, object_in};
use crate::state::{CastMethod, FaceOrientation, ObjectRole, ZoneKind};
use crate::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentSelection,
};
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000e001";
const NEAR_MISS: &str = "00000000-0000-4000-8000-00000000c003";
const LAND: &str = "00000000-0000-4000-8000-00000000d010";
const CARDS: &str = include_str!("../../../../fixtures/cards/foundation-converted-cast.jsonl");

fn fixture() -> MagicEngine {
    let land = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d010","name":"Generic Disturb Island","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {U}.","produced_mana":["U"]}"#;
    let other = include_str!("../../../../fixtures/cards/foundation-convert.jsonl");
    let pack = CardPack::from_json_lines(&format!("{CARDS}{other}{land}")).unwrap();
    let setup = crate::PuzzleSetup {
        life: [20, 20],
        cards: [
            (SUBJECT, ZoneKind::Hand, PlayerId(1)),
            (SUBJECT, ZoneKind::Graveyard, PlayerId(1)),
            (NEAR_MISS, ZoneKind::Graveyard, PlayerId(1)),
            (SUBJECT, ZoneKind::Graveyard, PlayerId(2)),
            (LAND, ZoneKind::Battlefield, PlayerId(1)),
            (LAND, ZoneKind::Battlefield, PlayerId(1)),
        ]
        .map(|(oracle, zone, owner)| crate::PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .into(),
    };
    MagicEngine::new_puzzle(MatchId([146; 16]), [146; 32], pack, &setup).unwrap()
}

pub(crate) fn converted_cast_permission_and_cost_are_bound_to_front_and_existing_zone_rights() {
    let engine = fixture();
    let subject = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    let graveyard = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, SUBJECT);
    assert!(can_elect(&engine, subject, PlayerId(1)));
    assert!(!can_elect(&engine, subject, PlayerId(2)));
    assert!(!can_elect(&engine, graveyard, PlayerId(1)));
    let definition = engine.card_definition(subject).unwrap();
    let front = engine.pack.default_face(definition).unwrap();
    assert_eq!(cost_id(&engine, subject), front.converted_cast_cost);
    assert_ne!(front.converted_cast_cost, Some(front.mana_cost));
}

pub(crate) fn converted_cast_payment_checkpoint_replays_back_spell_and_resolution() {
    let mut engine = fixture();
    let initial = engine.state.clone();
    let subject = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    let mut driver = Driver::new();
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::PlayBackFace { object: subject },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(pending) = outcome else {
        panic!("converted payment: {outcome:?}")
    };
    driver.checkpoint(&engine);
    for object in [
        object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, NEAR_MISS),
        object_in(&engine, Some(PlayerId(2)), ZoneKind::Graveyard, SUBJECT),
        object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, SUBJECT),
    ] {
        let mut forged = engine.clone();
        let cursor = forged.in_flight.as_mut().unwrap();
        cursor.subject = crate::game::in_flight::InFlightSubject::CastBack(object);
        cursor.refresh_hash();
        assert_eq!(
            forged.validate_in_flight(),
            Err(crate::EngineFault::InvalidInFlightCast)
        );
    }
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sources: pending.sources.clone(),
                ..Default::default()
            }),
        },
    );
    let spell = engine.stack_objects()[0];
    let state = engine.state.active_object(spell).unwrap();
    let ObjectRole::Spell(role) = &state.role else {
        panic!("spell")
    };
    assert_eq!(role.cast_via, CastMethod::Alternative(CONVERTED_CAST));
    assert_eq!(
        state.representation.card_like().unwrap().face.orientation,
        FaceOrientation::Transformed
    );
    let definition = engine.card_definition(spell).unwrap();
    assert_eq!(
        Some(state.representation.card_like().unwrap().face.face),
        engine.pack.cast_back_face(definition)
    );
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    let permanent = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    let state = engine.state.active_object(permanent).unwrap();
    assert_eq!(
        state.representation.card_like().unwrap().face.orientation,
        FaceOrientation::Transformed
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}
