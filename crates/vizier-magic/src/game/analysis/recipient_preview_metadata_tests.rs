use super::recipient_payment_prefix_tests::Fixture;
use super::*;
use crate::state::ZoneKind;
use crate::{CardPack, VisiblePermanentDefinition};
use vizier_core::PlayerId;

#[test]
fn lotus_sacrifice_retains_face_and_lineage_on_a_new_graveyard_handle() {
    let mut fixture = Fixture::new(&["Basalt Monolith"], &["Black Lotus"]);
    fixture.cast("Basalt Monolith");
    let view = fixture.view();
    let lotus = &view.view().battlefield[0];
    let offer = view
        .view()
        .payment
        .as_ref()
        .unwrap()
        .sources
        .iter()
        .find(|row| row.mana_kind == Some(crate::state::ManaKind::Green.into()))
        .unwrap();
    let before = fixture.engine.serialization_record();
    let quote = fixture.quote(&[offer.id]).expect("Lotus quote");
    let graveyard = quote
        .selected
        .after
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Graveyard && zone.owner == Some(PlayerId(1)))
        .unwrap();
    let card = &graveyard.card_faces[0];
    assert_ne!(card.handle.0, lotus.handle);
    assert_eq!(card.lineage, lotus.lineage);
    assert_eq!(
        VisiblePermanentDefinition::Card(card.definition),
        lotus.definition
    );
    assert_eq!(card.owner, lotus.owner);
    assert_eq!(graveyard.cards, [card.handle]);
    assert!(quote.selected.after.permanents.is_empty());
    assert_eq!(fixture.engine.serialization_record(), before);
    assert!(
        fixture
            .quote(&[])
            .unwrap()
            .selected
            .after
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Graveyard && zone.owner == Some(PlayerId(1)))
            .unwrap()
            .card_faces
            .is_empty()
    );
}

#[test]
fn standalone_quotes_include_effective_characteristics_and_hide_opponent_hand_faces() {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/unlimited-playtest.vzc"
    )))
    .unwrap();
    let specification = [
        ("Grizzly Bears", PlayerId(1), ZoneKind::Battlefield, 2, None),
        (
            "Holy Strength",
            PlayerId(1),
            ZoneKind::Battlefield,
            0,
            Some(0),
        ),
        ("Black Lotus", PlayerId(1), ZoneKind::Battlefield, 0, None),
        ("Llanowar Elves", PlayerId(1), ZoneKind::Hand, 0, None),
        ("Fog", PlayerId(2), ZoneKind::Hand, 0, None),
    ];
    let cards = specification
        .into_iter()
        .map(
            |(name, owner, zone, plus_one_counters, attached_to)| crate::PuzzleCard {
                definition: pack.id_for_name(name).unwrap(),
                owner,
                zone,
                plus_one_counters,
                attached_to,
                tapped: false,
            },
        )
        .collect();
    let fixture = Fixture::with_cards(pack, cards);
    let view = fixture.view();
    let lotus_definition = fixture.engine.pack.id_for_name("Black Lotus").unwrap();
    let lotus = view
        .view()
        .battlefield
        .iter()
        .find(|row| row.definition == VisiblePermanentDefinition::Card(lotus_definition))
        .unwrap();
    let offer = view
        .view()
        .actions
        .iter()
        .find(|row| {
            row.source == Some(lotus.handle)
                && row.mana_kind == Some(crate::state::ManaKind::Green.into())
        })
        .unwrap();
    let before = fixture.engine.serialization_record();
    let batch = prepare_recipient_interactions(
        &fixture.engine.pack,
        &view
            .recipient()
            .search_request(&fixture.decks, &[], 1, [7; 32]),
        view.view(),
        PaymentPlanningLimits::default(),
    )
    .unwrap();
    let preview = batch
        .mana
        .into_iter()
        .find(|row| row.offer_id == offer.id)
        .unwrap()
        .after
        .expect("Lotus preview");
    let bears_definition = fixture.engine.pack.id_for_name("Grizzly Bears").unwrap();
    let bears = preview
        .permanents
        .iter()
        .find(|row| row.definition == VisiblePermanentDefinition::Card(bears_definition))
        .unwrap();
    assert_eq!((bears.power, bears.toughness), (Some(5), Some(6)));
    assert_eq!(bears.colors, [vizier_content_magic::ManaColor::Green]);
    assert_eq!(bears.counters.len(), 1);
    assert_eq!(bears.counters[0].1, 2);
    let strength_definition = fixture.engine.pack.id_for_name("Holy Strength").unwrap();
    let strength = preview
        .permanents
        .iter()
        .find(|row| row.definition == VisiblePermanentDefinition::Card(strength_definition))
        .unwrap();
    assert_eq!(bears.detail.attachments, [strength.handle.0]);
    assert!(strength.detail.rules_text_complete);
    assert!(!strength.detail.rules_text.is_empty());
    let own = preview
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(PlayerId(1)))
        .unwrap();
    assert_eq!(own.card_faces.len(), 1);
    let opponent = preview
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(PlayerId(2)))
        .unwrap();
    assert_eq!(opponent.count, 1);
    assert!(opponent.cards.is_empty());
    assert!(opponent.card_faces.is_empty());
    assert_eq!(fixture.engine.serialization_record(), before);
}
