use crate::game::test_support::{
    Driver, engine_with_card_source_and_opening, move_to_zone, object_in,
};
use crate::state::{ObjectReference, ObjectRole, ZoneKind};
use crate::{MagicCommand, MagicEngine};
use vizier_core::{MatchId, ObjectId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-000000007181";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007181","name":"Generic Zone Prototype","layout":"prototype","mana_cost":"{7}","type_line":"Artifact Creature — Construct","oracle_text":"Prototype {0} — 1/2","power":"6","toughness":"4"}"#;

fn assert_characteristics(
    engine: &MagicEngine,
    object: ObjectId,
    power: i64,
    toughness: i64,
    mana_value: i64,
) {
    let current = engine.current_characteristics(object).unwrap();
    assert_eq!(current.power.unwrap().get(), power);
    assert_eq!(current.toughness.unwrap().get(), toughness);
    assert_eq!(
        engine
            .rules_query()
            .object_reference_mana_value(&ObjectReference::Live(object))
            .unwrap()
            .get(),
        mana_value
    );
}

pub(super) fn characteristic_sets_follow_stack_battlefield_and_departure() {
    let mut engine =
        engine_with_card_source_and_opening(MatchId([181; 16]), SOURCE, &[SUBJECT], &[SUBJECT], 1);
    let player = PlayerId(1);
    let hand = object_in(&engine, Some(player), ZoneKind::Hand, SUBJECT);
    assert_characteristics(&engine, hand, 6, 4, 7);
    let mut driver = Driver::new();
    driver.commit(
        &mut engine,
        player,
        MagicCommand::PlayBackFace { object: hand },
    );
    let spell = object_in(&engine, None, ZoneKind::Stack, SUBJECT);
    assert_characteristics(&engine, spell, 1, 2, 0);
    driver.checkpoint(&engine);
    // A spell copy carries the selected set, not the card's default set.
    let copy = super::copy_spell_object::create(
        &engine,
        &ObjectReference::Live(spell),
        player,
        engine.state.objects().next_ids(1).unwrap()[0],
        crate::state::StackChoices::default(),
        None,
    )
    .unwrap();
    assert_eq!(
        copy.representation.card_like().unwrap().face,
        engine
            .state
            .objects()
            .get(spell)
            .unwrap()
            .representation
            .card_like()
            .unwrap()
            .face
    );
    assert_eq!(
        copy.representation
            .card_like()
            .unwrap()
            .copy
            .as_ref()
            .unwrap()
            .copiable
            .power
            .unwrap()
            .get(),
        1
    );
    driver.resolve(&mut engine);
    let permanent = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    assert_characteristics(&engine, permanent, 1, 2, 0);
    driver.checkpoint(&engine);
    move_to_zone(
        &mut engine,
        permanent,
        ZoneKind::Graveyard,
        Some(player),
        ObjectRole::ZoneCard,
        900,
    );
    let departed = object_in(&engine, Some(player), ZoneKind::Graveyard, SUBJECT);
    assert_characteristics(&engine, departed, 6, 4, 7);
}
