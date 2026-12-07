//! Exile permission follows the owner and the exact exiled incarnation.
use super::{AIRBEND_CAST, can_cast};
use crate::game::test_support::{Driver, move_to_zone, object_in};
use crate::state::{CastMethod, ManaRequirement, ObjectRole, StackChoices, ZoneKind};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{CheckedI64, MatchId, PlayerId};

const SPELL: &str = "00000000-0000-4000-8000-000000070165";
const SUBJECT: &str = "00000000-0000-4000-8000-000000070166";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000070165","name":"Generic Airbend Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Airbend target nonland permanent.","keywords":["Airbend"]}
{"oracle_id":"00000000-0000-4000-8000-000000070166","name":"Generic Airbend Subject","layout":"normal","mana_cost":"{7}","type_line":"Creature — Bird","oracle_text":"","power":"2","toughness":"2"}"#;

pub(crate) fn airbend_permission_is_owner_only_and_does_not_follow_reexile() {
    let pack = CardPack::from_json_lines(SOURCE).unwrap();
    let a = PlayerId(1);
    let b = PlayerId(2);
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: [
            (SPELL, a, ZoneKind::Hand),
            (SUBJECT, a, ZoneKind::Battlefield),
            (SUBJECT, b, ZoneKind::Graveyard),
        ]
        .into_iter()
        .map(|(id, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect(),
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([65; 16]), [66; 32], pack, &setup).unwrap();
    let unrelated = object_in(&engine, Some(b), ZoneKind::Graveyard, SUBJECT);
    move_to_zone(
        &mut engine,
        unrelated,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        99,
    );
    let mut driver = Driver::new();
    let spell = object_in(&engine, Some(a), ZoneKind::Hand, SPELL);
    let subject = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    driver.cast_target(&mut engine, a, spell, Target::Object(subject));
    driver.resolve(&mut engine);
    let exiled = engine
        .objects_in(engine.location(ZoneKind::Exile, None))
        .iter()
        .copied()
        .find(|id| engine.owner(*id) == Some(a))
        .unwrap();
    assert!(can_cast(&engine, exiled, a));
    assert!(!can_cast(&engine, exiled, b));
    let unrelated = engine
        .objects_in(engine.location(ZoneKind::Exile, None))
        .iter()
        .copied()
        .find(|id| engine.owner(*id) == Some(b))
        .unwrap();
    assert!(!can_cast(&engine, unrelated, b));
    assert_eq!(
        crate::game::cast_method::select(&engine, exiled, a, None),
        CastMethod::Alternative(AIRBEND_CAST)
    );
    assert_eq!(
        engine.spell_requirements(exiled, &StackChoices::default()),
        Some(vec![ManaRequirement::Generic(CheckedI64::new(2))])
    );
    driver.checkpoint(&engine);
    move_to_zone(
        &mut engine,
        exiled,
        ZoneKind::Graveyard,
        Some(a),
        ObjectRole::ZoneCard,
        100,
    );
    let graveyard = object_in(&engine, Some(a), ZoneKind::Graveyard, SUBJECT);
    move_to_zone(
        &mut engine,
        graveyard,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        101,
    );
    let reexiled = engine
        .objects_in(engine.location(ZoneKind::Exile, None))
        .iter()
        .copied()
        .find(|id| engine.owner(*id) == Some(a))
        .unwrap();
    assert_ne!(exiled, reexiled);
    assert!(!can_cast(&engine, reexiled, a));
    assert!(!crate::game::exile_play_permission::allows(
        &engine, a, reexiled
    ));
    driver.checkpoint(&engine);
}
