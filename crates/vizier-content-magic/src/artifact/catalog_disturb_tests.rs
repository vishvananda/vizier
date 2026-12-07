use super::super::{ArtifactError, decode, encode};
use crate::{CostExprId, FaceDefId, Layout};

pub(crate) fn disturb_codec_preserves_legacy_bytes_and_commits_the_printed_cost() {
    let original = crate::load_cardpack(include_bytes!(
        "../../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .unwrap()
    .catalog;
    let bytes = encode(&original, false).unwrap();
    assert_ne!(bytes.get(..4), Some(super::MARKER.to_le_bytes().as_slice()));
    assert_eq!(
        encode(&decode(&bytes, false).unwrap(), false).unwrap(),
        bytes
    );
    let mut changed = original.clone();
    let front_id = changed.cards[0].default_face;
    let front_index = usize::try_from(front_id.index()).unwrap();
    let back_id = FaceDefId::from_index(u32::try_from(changed.faces.len()).unwrap());
    let mut back = changed.faces[front_index].clone();
    back.id = back_id;
    changed.faces.push(back);
    changed.cards[0].layout = Layout::Transform;
    changed.cards[0].faces = vec![front_id, back_id];
    changed.faces[front_index].disturb_cost = Some(changed.faces[front_index].mana_cost);
    let decoded = decode(&encode(&changed, false).unwrap(), false).unwrap();
    assert_eq!(decoded.faces, changed.faces);
    assert_eq!(decoded.cards, changed.cards);
    assert_ne!(changed.canonical_hash(), original.canonical_hash());
    let hash = changed.canonical_hash();
    changed.faces[front_index].disturb_cost = Some(CostExprId::from_index(u32::MAX));
    assert_ne!(changed.canonical_hash(), hash);
    assert_eq!(
        decode(&encode(&changed, false).unwrap(), false),
        Err(ArtifactError::InvalidReference)
    );
    changed.faces[front_index].disturb_cost = None;
    changed.faces[usize::try_from(back_id.index()).unwrap()].disturb_cost =
        Some(changed.faces[front_index].mana_cost);
    assert_eq!(
        decode(&encode(&changed, false).unwrap(), false),
        Err(ArtifactError::InvalidReference)
    );
}

#[test]
fn disturb_extensions_coexist_with_splice_and_sneak() {
    let original = crate::load_cardpack(include_bytes!(
        "../../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .unwrap()
    .catalog;
    let mut changed = original.clone();
    let front_id = changed.cards[0].default_face;
    let index = usize::try_from(front_id.index()).unwrap();
    let back_id = FaceDefId::from_index(u32::try_from(changed.faces.len()).unwrap());
    let mut back = changed.faces[index].clone();
    back.id = back_id;
    changed.faces.push(back);
    changed.cards[0].layout = Layout::Transform;
    changed.cards[0].faces = vec![front_id, back_id];
    let cost = changed.faces[index].mana_cost;
    changed.faces[index].disturb_cost = Some(cost);
    changed.faces[index].sneak_cost = Some(cost);
    changed.faces[index].splice = vec![crate::SpliceDefinition {
        additional_costs: Vec::new(),
        qualification: crate::SpliceQualification::CardTypes(
            changed.faces[index].type_line.card_types.to_vec(),
        ),
        cost,
    }];
    // Exercise both extension headers and a disturb-only catalog with no
    // keyword ordinal header: distinct markers must decode in either shape.
    let mut without_ordinals = changed.clone();
    for face in &mut without_ordinals.faces {
        face.keyword_ordinals.clear();
    }
    assert_eq!(
        decode(&encode(&without_ordinals, false).unwrap(), false).unwrap(),
        without_ordinals
    );
    let bytes = encode(&changed, false).unwrap();
    let restored = decode(&bytes, false).unwrap();
    assert_eq!(restored, changed);
    assert_eq!(encode(&restored, false).unwrap(), bytes);
    let mut sneak_only = original.clone();
    sneak_only.faces[index].sneak_cost = Some(cost);
    let mut disturb_only = original;
    disturb_only.faces[index].disturb_cost = Some(cost);
    assert_ne!(sneak_only.canonical_hash(), disturb_only.canonical_hash());
    assert_eq!(
        vizier_rules::RestrictionKind::CantBeBlockedByBlockerPowerAtMost.tag(),
        100
    );
    assert_eq!(vizier_rules::RestrictionKind::SplitSecond.tag(), 102);
    assert_eq!(
        vizier_rules::RestrictionKind::ExileSourceInsteadOfGraveyard.tag(),
        103
    );
}
