//! CR 702.129: activation pays by exiling; the copy survives a checkpoint.
use super::test_support::{Driver, engine_with_card_source_and_opening, move_to_zone};
use super::{AbilityActivation, MagicCommand};
use crate::state::{CardSubstrate, ObjectRole, Representation, ZoneKind};
use vizier_content_magic::ManaColor;
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-000000007129";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007129","name":"Generic Eternal Subject","layout":"normal","mana_cost":"{U}{G}","type_line":"Legendary Artifact Creature — Zombie Cat","oracle_text":"Vigilance\nEternalize {0}","power":"1","toughness":"7","keywords":["Vigilance","Eternalize"]}"#;

pub(super) fn exile_cost_copy_exceptions_and_checkpoint() {
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"eternalize-test1"),
        SOURCE,
        &[SUBJECT; 12],
        &[SUBJECT; 12],
        3,
    );
    let hand = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    move_to_zone(
        &mut engine,
        hand[0],
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        1,
    );
    let mut driver = Driver {
        next_command: 10,
        restored: Vec::new(),
    };
    driver.enter_main(&mut engine);
    let source = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))[0];
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .is_empty()
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .is_empty()
    );
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    let battlefield = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    assert_eq!(battlefield.len(), 1);
    let object = engine.state.active_object(battlefield[0]).unwrap();
    let Representation::CardLike(representation) = &object.representation else {
        panic!("token");
    };
    assert!(matches!(
        representation.substrate,
        CardSubstrate::Token { .. }
    ));
    let values = &representation.copy.as_ref().unwrap().copiable;
    assert_eq!(values.mana_cost, None);
    assert_eq!(values.colors.bits(), 4);
    assert!(values.colors.contains(ManaColor::Black));
    assert_eq!(values.power.unwrap().get(), 4);
    assert_eq!(values.toughness.unwrap().get(), 4);
    let registry = &engine.pack.catalog().registries;
    assert_eq!(values.type_line.subtypes.len(), 2);
    for subtype in ["Zombie", "Cat"] {
        assert!(
            values
                .type_line
                .subtypes
                .contains(&registry.subtypes.id_for(subtype).unwrap())
        );
    }
    assert!(
        values
            .type_line
            .supertypes
            .contains(&registry.supertypes.id_for("Legendary").unwrap())
    );
    assert!(
        values
            .type_line
            .card_types
            .contains(&registry.card_types.id_for("Artifact").unwrap())
    );
    assert!(
        values
            .keywords
            .contains(&registry.keywords.id_for("Vigilance").unwrap())
    );
    assert_eq!(values.abilities.len(), 1);
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    assert_eq!(
        engine.objects_in(engine.location(ZoneKind::Battlefield, None)),
        battlefield
    );
}
