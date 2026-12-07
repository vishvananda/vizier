//! The bounded zone predicate intersects card type, subtype, owner, zone and value.
use super::*;
use crate::{CardPack, MagicEngine};
use vizier_core::MatchId;

pub(super) fn recruitment_intersects_permanent_type_subtype_and_inclusive_value() {
    let cards = [
        ("Recruit", "Creature — Mercenary", "{2}", "", "1", "1"),
        ("Relic", "Artifact — Mercenary", "{1}", "{T}: Add {C}.", "", ""),
        ("Ritual", "Kindred Sorcery — Mercenary", "{1}", "Draw a card.", "", ""),
        ("Human", "Creature — Human", "{1}", "", "1", "1"),
    ].into_iter().enumerate().map(|(i, (name, kind, cost, text, power, toughness))| {
        let mut card = serde_json::json!({"oracle_id":format!("00000000-0000-4000-8000-{:012}",9900+i),
            "name": name, "layout":"normal", "type_line":kind, "mana_cost":cost,
            "oracle_text":text});
        if !power.is_empty() { card["power"] = power.into(); card["toughness"] = toughness.into(); }
        card.to_string()
    }).collect::<Vec<_>>().join("\n");
    let pack = CardPack::from_json_lines(&cards).unwrap();
    let definitions =
        ["Recruit", "Relic", "Ritual", "Human"].map(|name| pack.id_for_name(name).unwrap());
    let subtype = pack
        .catalog()
        .registries
        .subtypes
        .id_for("Mercenary")
        .unwrap();
    let types = [
        "Artifact",
        "Creature",
        "Enchantment",
        "Land",
        "Planeswalker",
    ]
    .into_iter()
    .filter_map(|name| pack.catalog().registries.card_types.id_for(name))
    .collect::<Vec<_>>();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([47; 16]),
        [47; 32],
        pack,
        [
            (PlayerId(1), definitions.to_vec()),
            (PlayerId(2), definitions.to_vec()),
        ],
        0,
    )
    .unwrap();
    let library =
        engine.objects_in(engine.location(crate::state::ZoneKind::Library, Some(PlayerId(1))));
    let object = |definition| {
        *library
            .iter()
            .find(|id| engine.card_definition(**id) == Some(definition))
            .unwrap()
    };
    let query = engine.rules_query();
    let accepts = |definition, bound, controller, zone| {
        matches(
            query,
            zone,
            controller,
            object(definition),
            &types,
            &[subtype],
            bound,
        )
    };
    assert!(accepts(
        definitions[0],
        2,
        PlayerId(1),
        AbilityZone::Library
    ));
    assert!(accepts(
        definitions[1],
        2,
        PlayerId(1),
        AbilityZone::Library
    ));
    assert!(!accepts(
        definitions[0],
        1,
        PlayerId(1),
        AbilityZone::Library
    ));
    assert!(!accepts(
        definitions[2],
        2,
        PlayerId(1),
        AbilityZone::Library
    ));
    assert!(!accepts(
        definitions[3],
        2,
        PlayerId(1),
        AbilityZone::Library
    ));
    assert!(!accepts(
        definitions[0],
        2,
        PlayerId(2),
        AbilityZone::Library
    ));
    assert!(!accepts(definitions[0], 2, PlayerId(1), AbilityZone::Hand));
    // Existing untyped subtype searches still accept a Kindred sorcery.
    assert!(matches(
        query,
        AbilityZone::Library,
        PlayerId(1),
        object(definitions[2]),
        &[],
        &[subtype],
        2
    ));
}
