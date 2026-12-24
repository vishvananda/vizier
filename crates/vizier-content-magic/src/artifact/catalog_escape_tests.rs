use super::super::{ArtifactError, decode, encode};
use crate::{CostExprId, EscapeDefinition};

pub(crate) fn escape_codec_preserves_legacy_catalog_and_commits_cost_and_count() {
    let original = crate::test_packs::slice().catalog;
    let bytes = encode(&original, true).unwrap();
    assert_eq!(encode(&decode(&bytes, true).unwrap(), true).unwrap(), bytes);
    let mut changed = original.clone();
    changed.faces[0].escape = Some(EscapeDefinition {
        cost: changed.faces[0].mana_cost,
        exile_count: 3,
    });
    let decoded = decode(&encode(&changed, true).unwrap(), true).unwrap();
    assert_eq!(decoded.faces, changed.faces);
    assert_ne!(original.canonical_hash(), decoded.canonical_hash());
    changed.faces[0].escape.as_mut().unwrap().exile_count = 5;
    assert_ne!(changed.canonical_hash(), decoded.canonical_hash());
    changed.faces[0].escape.as_mut().unwrap().exile_count = 0;
    assert_eq!(
        decode(&encode(&changed, true).unwrap(), true),
        Err(ArtifactError::InvalidReference)
    );
    changed.faces[0].escape.as_mut().unwrap().exile_count = 3;
    changed.faces[0].escape.as_mut().unwrap().cost = CostExprId::from_index(u32::MAX);
    assert_eq!(
        decode(&encode(&changed, true).unwrap(), true),
        Err(ArtifactError::InvalidReference)
    );
}
