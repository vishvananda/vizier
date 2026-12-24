//! A card that creates an emblem or a planeswalker token passes the whole
//! admission of its pack.

use super::CardPack;

const BIRTHDAY_ESCAPE: &str = r#"{"oracle_id":"4f958678-2a32-4a30-8fe7-47df9ada6b2f","name":"Birthday Escape","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Draw a card. The Ring tempts you.","keywords":[],"colors":["U"]}"#;

const EMPOWER: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000070155","name":"Jace Probe","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Empower Jace 2.","keywords":["Empower Jace"],"colors":["U"]}"#;

fn load(source: &str) -> CardPack {
    CardPack::from_json_lines(source).unwrap_or_else(|error| panic!("cardpack admission: {error}"))
}

/// The Ring emblem is made with the card (rule 701.54c). Admission checks the
/// shapes, the rules text and the programs of its four abilities.
#[test]
fn a_card_that_tempts_loads_with_the_ring_emblem() {
    let pack = load(BIRTHDAY_ESCAPE);
    let catalog = pack.catalog();
    let emblem = catalog
        .id_for_local(&vizier_content_magic::ring_emblem_identity())
        .expect("Ring emblem");
    let face = vizier_content_magic::emblem_ability_face(catalog, emblem).expect("emblem face");
    assert_eq!(face.abilities.len(), 4);
}

/// The Jace token states no starting loyalty. Empower puts its counters on it
/// after it enters.
#[test]
fn a_card_that_creates_a_planeswalker_token_loads() {
    let pack = load(EMPOWER);
    let catalog = pack.catalog();
    let planeswalker = catalog
        .registries
        .card_types
        .id_for("Planeswalker")
        .expect("planeswalker type");
    let jace = catalog
        .tokens
        .iter()
        .find(|token| token.type_line.card_types.contains(&planeswalker))
        .expect("Jace token");
    assert_eq!(jace.loyalty, None);
    assert_eq!(jace.abilities.len(), 2);
}
