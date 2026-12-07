//! Runtime proof for the shared special action, independent of catalog identity.
use super::test_support::Driver;
use super::{AbilityActivation, MagicCommand, MagicEngine};
use crate::{
    CardPack,
    state::{MagicEventKind, ZoneKind},
};
use vizier_core::{MatchId, PlayerId};

fn fixture(keyword: &str, toughness: &str) -> (MagicEngine, vizier_core::ObjectId, u32) {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000a138", "name": "Generic Counter Subject",
        "layout": "normal", "mana_cost": "{7}", "type_line": "Creature — Beast",
        "oracle_text": format!("Reach\n{keyword} {{2}}{{G}}"), "power": "4", "toughness": toughness,
        "keywords": ["Reach", keyword]
    })
    .to_string();
    let pack = CardPack::from_json_lines(&source).expect("compiled generic card");
    let card = pack
        .id_for_oracle("00000000-0000-4000-8000-00000000a138")
        .expect("card");
    let player = PlayerId(1);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"megamorph-action"),
        [23; 32],
        pack,
        [(player, vec![card]), (PlayerId(2), vec![card])],
        1,
    )
    .expect("engine");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&player)
        .expect("player")
        .unlimited_mana = true;
    engine.initial_state = super::share_state(engine.state.clone());
    let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(player)))[0];
    let ordinal = super::morph::ability(&engine, object)
        .expect("morph family")
        .ordinal;
    (engine, object, ordinal)
}

pub(super) fn counter_is_atomic_and_special_action_replays() {
    let (mut engine, object, ordinal) = fixture("Megamorph", "0");
    let mut driver = Driver::new();
    let player = PlayerId(1);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object,
                ability_ordinal: ordinal,
            },
        },
    );
    driver.resolve(&mut engine);
    let object = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let current = engine
        .rules_query()
        .current_characteristics(object)
        .expect("face down");
    assert_eq!(current.power, Some(2.into()));
    assert_eq!(current.toughness, Some(2.into()));
    assert!(
        current.keywords.is_empty(),
        "reach is hidden while face down"
    );
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object,
                ability_ordinal: ordinal,
            },
        },
    );
    assert!(
        engine.stack_objects().is_empty(),
        "special action has no stack object"
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .contains(&object)
    );
    let current = engine
        .rules_query()
        .current_characteristics(object)
        .expect("face up");
    assert_eq!(current.power, Some(5.into()));
    assert_eq!(current.toughness, Some(1.into()));
    assert!(
        current.keywords.contains(
            &engine
                .pack
                .catalog()
                .registries
                .keywords
                .id_for("Reach")
                .expect("reach")
        )
    );
    assert!(engine.batches.iter().flat_map(|batch| &batch.events).any(
        |event| matches!(event.kind,
        MagicEventKind::ObjectCounterChanged { object: changed, before, after, .. }
        if changed == object && before.get() == 0 && after.get() == 1)
    ));
    driver.checkpoint(&engine);
}

pub(super) fn ordinary_morph_does_not_receive_megamorph_counter() {
    let (mut engine, object, ordinal) = fixture("Morph", "5");
    let mut driver = Driver::new();
    let player = PlayerId(1);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object,
                ability_ordinal: ordinal,
            },
        },
    );
    driver.resolve(&mut engine);
    let object = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object,
                ability_ordinal: ordinal,
            },
        },
    );
    let current = engine
        .rules_query()
        .current_characteristics(object)
        .expect("face up");
    assert_eq!(current.power, Some(4.into()));
    assert_eq!(current.toughness, Some(5.into()));
    assert!(
        engine
            .batches
            .iter()
            .flat_map(|batch| &batch.events)
            .all(|event| !matches!(event.kind,
        MagicEventKind::ObjectCounterChanged { object: changed, .. } if changed == object))
    );
}
