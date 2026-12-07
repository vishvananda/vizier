//! Recruitment uses the ordinary zone-card predicate at choice validation.
use super::*;
use vizier_content_magic::AbilityZone;

pub(in crate::game) fn recruitment_requires_own_library_permanent_subtype_and_inclusive_mana_value()
{
    let cards = [
        r#"{"oracle_id":"00000000-0000-4000-8000-000000005131","name":"Generic Bounded Rebel","layout":"normal","mana_cost":"{3}","type_line":"Creature — Rebel","power":"1","toughness":"1","oracle_text":""}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000005132","name":"Generic Rebel Relic","layout":"normal","mana_cost":"{0}","type_line":"Kindred Artifact — Rebel","oracle_text":"{T}: Add {C}."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000005133","name":"Generic Rebel Spell","layout":"normal","mana_cost":"{3}","type_line":"Kindred Sorcery — Rebel","oracle_text":"Draw a card."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000005134","name":"Generic Other Recruit","layout":"normal","mana_cost":"{3}","type_line":"Creature — Human","power":"1","toughness":"1","oracle_text":""}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000005135","name":"Generic Expensive Rebel","layout":"normal","mana_cost":"{4}","type_line":"Creature — Rebel","power":"1","toughness":"1","oracle_text":""}"#,
    ].join("\n");
    let pack = crate::CardPack::from_json_lines(&cards).unwrap();
    let names = [
        "Generic Bounded Rebel",
        "Generic Rebel Relic",
        "Generic Rebel Spell",
        "Generic Other Recruit",
        "Generic Expensive Rebel",
    ];
    let ids: Vec<_> = names
        .iter()
        .map(|name| pack.id_for_name(name).unwrap())
        .collect();
    let registries = &pack.catalog().registries;
    let types = ["Artifact", "Creature"].map(|name| registries.card_types.id_for(name).unwrap());
    let rebel = registries.subtypes.id_for("Rebel").unwrap();
    let engine = MagicEngine::new_with_opening_hands(
        vizier_core::MatchId([51; 16]),
        [51; 32],
        pack,
        [(PlayerId(1), ids.clone()), (PlayerId(2), ids.clone())],
        0,
    )
    .unwrap();
    let bounded = |zone, maximum_mana_value| {
        TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
            zone,
            card_types: types.to_vec(),
            required_subtypes: vec![rebel],
            maximum_mana_value,
        }
    };
    let query = engine.rules_query();
    for owner in [PlayerId(1), PlayerId(2)] {
        let library = engine.objects_in(engine.location(ZoneKind::Library, Some(owner)));
        for object in library {
            let index = ids
                .iter()
                .position(|id| Some(*id) == engine.card_definition(*object))
                .unwrap();
            let test = |zone, maximum| {
                zone_card_predicate_matches(query, &bounded(zone, maximum), PlayerId(1), *object)
            };
            assert_eq!(
                test(AbilityZone::Library, 3),
                owner == PlayerId(1) && index <= 1,
                "{} owner {owner:?}",
                names[index]
            );
            assert_eq!(
                test(AbilityZone::Library, 2),
                owner == PlayerId(1) && index == 1
            );
            assert_eq!(
                test(AbilityZone::Library, 0),
                owner == PlayerId(1) && index == 1
            );
            assert!(!test(AbilityZone::Graveyard, 3));
        }
    }
}
