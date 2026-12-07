use super::{ArtifactError, Decoder, Encoder, decode, encode, static_selector_version};
use crate::{CostExprId, MutateDefinition, SuspendDefinition};

fn catalog() -> crate::DefinitionCatalog {
    crate::load_cardpack(include_bytes!(
        "../../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .expect("legacy cardpack")
    .catalog
}

pub(super) fn mutate_catalog_round_trips_cost_permission_and_other_casting_fields() {
    let original = catalog();
    let creature = original
        .registries
        .card_types
        .id_for("Creature")
        .expect("creature type");
    let index = original
        .faces
        .iter()
        .position(|face| face.type_line.card_types.contains(&creature))
        .expect("creature face");
    for from_graveyard in [false, true] {
        let mut changed = original.clone();
        let face = &mut changed.faces[index];
        let cost = face.mana_cost;
        face.mutate = Some(MutateDefinition {
            cost,
            from_graveyard,
        });
        face.bestow_cost = Some(cost);
        face.buyback = Some(crate::BuybackDefinition {
            mana_cost: cost,
            additional_costs: Vec::new(),
        });
        face.evoke_cost = Some(cost);
        face.kicker_cost = Some(crate::KickerCost::once(cost));
        face.flashback_cost = Some(cost);
        face.madness_cost = Some(cost);
        face.suspend = Some(SuspendDefinition {
            time_counters: 3,
            cost,
        });
        let bytes = encode(&changed, false).expect("encode mutate catalog");
        let decoded = decode(&bytes, false).expect("decode mutate catalog");
        assert_eq!(decoded.faces, changed.faces);
        assert_eq!(decoded.cards, changed.cards);
        assert_ne!(original.canonical_hash(), decoded.canonical_hash());
    }
}

pub(super) fn mutate_decoder_rejects_unknown_feature_bits_and_invalid_costs() {
    let mut changed = catalog();
    let creature = changed
        .registries
        .card_types
        .id_for("Creature")
        .expect("creature type");
    let index = changed
        .faces
        .iter()
        .position(|face| face.type_line.card_types.contains(&creature))
        .expect("creature face");
    let cost = changed.faces[index].mana_cost;
    changed.faces[index].mutate = Some(MutateDefinition {
        cost,
        from_graveyard: false,
    });
    let mut encoder = Encoder::default();
    static_selector_version::encode_marker(&mut encoder, &changed);
    let mut marker = encoder.finish();
    marker[5] |= 1;
    assert_eq!(
        static_selector_version::decode_marker(
            &mut Decoder::new(&marker).expect("decoder"),
            &marker
        ),
        Err(ArtifactError::InvalidReference)
    );
    changed.faces[index].mutate.as_mut().expect("mutate").cost = CostExprId::from_index(u32::MAX);
    assert_eq!(
        decode(
            &encode(&changed, false).expect("encode invalid catalog"),
            false
        ),
        Err(ArtifactError::InvalidReference)
    );
    changed.faces[index].mutate.as_mut().expect("mutate").cost = cost;
    changed.faces[index].type_line.card_types.clear();
    assert_eq!(
        decode(
            &encode(&changed, false).expect("encode invalid type"),
            false
        ),
        Err(ArtifactError::InvalidReference)
    );
}

#[test]
fn integrated_casting_feature_marker_keeps_prior_meanings() {
    crate::meld::tests::reciprocal_pair_is_linked_to_typed_definitions_once();
    crate::meld::tests::malformed_and_nonreciprocal_relations_are_refused();
    crate::meld::tests::partial_catalog_has_no_executable_pair();
    crate::meld::tests::stale_derived_pair_is_refused();
    super::dungeons::tests::assert_roundtrip();
    // Mutate must coexist with main's bestow, buyback and evoke fields.
    mutate_catalog_round_trips_cost_permission_and_other_casting_fields();
    mutate_decoder_rejects_unknown_feature_bits_and_invalid_costs();
}
