use super::super::{ArtifactError, decode, encode};
use crate::{CostExprId, FaceDefId, Layout};

pub(crate) fn converted_cost_codec_preserves_legacy_bytes_and_commits_the_printed_cost() {
    let original = crate::test_packs::slice().catalog;
    let bytes = encode(&original, true).unwrap();
    assert_ne!(bytes.get(..4), Some(super::MARKER.to_le_bytes().as_slice()));
    assert_eq!(encode(&decode(&bytes, true).unwrap(), true).unwrap(), bytes);
    let mut changed = original.clone();
    let front_id = changed.cards[0].default_face;
    let front_index = usize::try_from(front_id.index()).unwrap();
    let back_id = FaceDefId::from_index(u32::try_from(changed.faces.len()).unwrap());
    let mut back = changed.faces[front_index].clone();
    back.id = back_id;
    changed.faces.push(back);
    changed.cards[0].layout = Layout::Transform;
    changed.cards[0].faces = vec![front_id, back_id];
    changed.faces[front_index].converted_cast_cost = Some(changed.faces[front_index].mana_cost);
    let decoded = decode(&encode(&changed, true).unwrap(), true).unwrap();
    assert_eq!(decoded.faces, changed.faces);
    assert_eq!(decoded.cards, changed.cards);
    assert_ne!(changed.canonical_hash(), original.canonical_hash());
    let hash = changed.canonical_hash();
    changed.faces[front_index].converted_cast_ordinal = Some(2);
    assert_ne!(changed.canonical_hash(), hash);
    assert_eq!(
        decode(&encode(&changed, true).unwrap(), true)
            .unwrap()
            .faces,
        changed.faces
    );
    changed.faces[front_index].converted_cast_ordinal = None;
    changed.faces[front_index].converted_cast_cost = Some(CostExprId::from_index(u32::MAX));
    assert_ne!(changed.canonical_hash(), hash);
    assert_eq!(
        decode(&encode(&changed, true).unwrap(), true),
        Err(ArtifactError::InvalidReference)
    );
    changed.faces[front_index].converted_cast_cost = None;
    changed.faces[usize::try_from(back_id.index()).unwrap()].converted_cast_cost =
        Some(changed.faces[front_index].mana_cost);
    assert_eq!(
        decode(&encode(&changed, true).unwrap(), true),
        Err(ArtifactError::InvalidReference)
    );
}
