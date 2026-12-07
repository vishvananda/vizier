//! Additional characteristic bounds on cards in a player's own zone.
use super::{RulesQuery, source_controller_zone_card_matches};
use crate::state::ObjectReference;
use vizier_content_magic::{AbilityZone, CardTypeId, SubtypeId};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn matches(
    query: RulesQuery<'_>,
    zone: AbilityZone,
    controller: PlayerId,
    object: ObjectId,
    card_types: &[CardTypeId],
    subtypes: &[SubtypeId],
    maximum_mana_value: u32,
) -> bool {
    source_controller_zone_card_matches(query, zone, controller, object, card_types, None)
        && query.current_characteristics(object).is_ok_and(|current| {
            subtypes
                .iter()
                .all(|subtype| current.type_line.subtypes.contains(subtype))
        })
        && query
            .object_reference_mana_value(&ObjectReference::Live(object))
            .is_some_and(|value| value <= i64::from(maximum_mana_value).into())
}

pub(super) fn predicate_matches(
    query: RulesQuery<'_>,
    predicate: &vizier_content_magic::TargetPredicate,
    controller: PlayerId,
    target: &crate::state::TargetRef,
) -> Option<bool> {
    use vizier_content_magic::TargetPredicate;
    match predicate {
        TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype { .. }
        | TargetPredicate::SourceControllerZoneCardsWithAnySubtype { .. }
        | TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue { .. }
        | TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue { .. }
        | TargetPredicate::SourceControllerZoneCards { .. }
        | TargetPredicate::SourceControllerZoneCardsWithColors { .. }
        | TargetPredicate::ZoneCards { .. } => Some(match target {
            crate::state::TargetRef::Object(object) => {
                super::zone_card_predicate_matches(query, predicate, controller, *object)
            }
            _ => false,
        }),
        _ => None,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::game::test_support::move_to_zone;
    use crate::state::{ObjectRole, ZoneKind};
    use crate::{CardPack, MagicEngine};
    use vizier_core::MatchId;

    pub(in crate::game) fn soulshift_zone_target_checks_owner_subtype_and_inclusive_mana_value() {
        super::bounded_recruitment_tests::recruitment_intersects_permanent_type_subtype_and_inclusive_value();
        let cards = [
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000f047","name":"Generic Spirit Spell","layout":"normal","mana_cost":"{3}","type_line":"Kindred Sorcery — Spirit","oracle_text":"Draw a card."}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000f048","name":"Generic Human","layout":"normal","mana_cost":"{2}","type_line":"Creature — Human","power":"1","toughness":"1","oracle_text":""}"#,
        ].join("\n");
        let pack = CardPack::from_json_lines(&cards).unwrap();
        let spirit = pack.id_for_name("Generic Spirit Spell").unwrap();
        let human = pack.id_for_name("Generic Human").unwrap();
        let subtype = pack.catalog().registries.subtypes.id_for("Spirit").unwrap();
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId([46; 16]),
            [46; 32],
            pack,
            [
                (PlayerId(1), vec![spirit, human]),
                (PlayerId(2), vec![spirit, human]),
            ],
            2,
        )
        .unwrap();
        let hand = engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .to_vec();
        let subject = *hand
            .iter()
            .find(|id| engine.card_definition(**id) == Some(spirit))
            .unwrap();
        assert!(!matches(
            engine.rules_query(),
            AbilityZone::Graveyard,
            PlayerId(1),
            subject,
            &[],
            &[subtype],
            3
        ));
        for (command, object) in hand.iter().enumerate() {
            move_to_zone(
                &mut engine,
                *object,
                ZoneKind::Graveyard,
                Some(PlayerId(1)),
                ObjectRole::ZoneCard,
                command as u64 + 1,
            );
        }
        let yard = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))));
        let subject = *yard
            .iter()
            .find(|id| engine.card_definition(**id) == Some(spirit))
            .unwrap();
        let near_miss = *yard
            .iter()
            .find(|id| engine.card_definition(**id) == Some(human))
            .unwrap();
        assert!(matches(
            engine.rules_query(),
            AbilityZone::Graveyard,
            PlayerId(1),
            subject,
            &[],
            &[subtype],
            3
        ));
        assert!(matches(
            engine.rules_query(),
            AbilityZone::Graveyard,
            PlayerId(1),
            subject,
            &[],
            &[subtype],
            4
        ));
        assert!(!matches(
            engine.rules_query(),
            AbilityZone::Graveyard,
            PlayerId(1),
            subject,
            &[],
            &[subtype],
            2
        ));
        assert!(!matches(
            engine.rules_query(),
            AbilityZone::Graveyard,
            PlayerId(2),
            subject,
            &[],
            &[subtype],
            3
        ));
        assert!(!matches(
            engine.rules_query(),
            AbilityZone::Graveyard,
            PlayerId(1),
            near_miss,
            &[],
            &[subtype],
            3
        ));
        assert!(!matches(
            engine.rules_query(),
            AbilityZone::Library,
            PlayerId(1),
            subject,
            &[],
            &[subtype],
            3
        ));
        let creature = engine.pack.creature_type().unwrap();
        let bounded = |maximum_mana_value| {
            vizier_content_magic::TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
                zone: AbilityZone::Graveyard,
                card_types: vec![creature],
                maximum_mana_value,
            }
        };
        let query = engine.rules_query();
        assert!(super::super::zone_card_predicate_matches(
            query,
            &bounded(2),
            PlayerId(1),
            near_miss
        ));
        assert!(super::super::zone_card_predicate_matches(
            query,
            &bounded(3),
            PlayerId(1),
            near_miss
        ));
        assert!(!super::super::zone_card_predicate_matches(
            query,
            &bounded(1),
            PlayerId(1),
            near_miss
        ));
        assert!(!super::super::zone_card_predicate_matches(
            query,
            &bounded(3),
            PlayerId(1),
            subject
        ));
        assert!(!super::super::zone_card_predicate_matches(
            query,
            &bounded(3),
            PlayerId(2),
            near_miss
        ));
    }
}

#[cfg(test)]
#[path = "query_bounded_recruitment_tests.rs"]
mod bounded_recruitment_tests;
