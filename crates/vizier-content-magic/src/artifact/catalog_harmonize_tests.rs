use super::super::{ArtifactError, decode, encode};
use crate::CostExprId;

pub(crate) fn harmonize_codec_preserves_legacy_bytes_and_refuses_invalid_costs() {
    let original = crate::test_packs::slice().catalog;
    let bytes = encode(&original, true).unwrap();
    assert_eq!(encode(&decode(&bytes, true).unwrap(), true).unwrap(), bytes);
    let mut changed = original.clone();
    changed.faces[0].harmonize_cost = Some(changed.faces[0].mana_cost);
    let extended = encode(&changed, true).unwrap();
    let restored = decode(&extended, true).unwrap();
    assert_eq!(restored, changed);
    assert_eq!(encode(&restored, true).unwrap(), extended);
    assert_ne!(original.canonical_hash(), changed.canonical_hash());
    changed.faces[0].harmonize_cost = Some(CostExprId::from_index(u32::MAX));
    assert_eq!(
        decode(&encode(&changed, true).unwrap(), true),
        Err(ArtifactError::InvalidReference)
    );
}
