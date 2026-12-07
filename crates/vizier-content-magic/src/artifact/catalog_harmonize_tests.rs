use super::super::{ArtifactError, decode, encode};
use crate::CostExprId;

pub(crate) fn harmonize_codec_preserves_legacy_bytes_and_refuses_invalid_costs() {
    let original = crate::load_cardpack(include_bytes!(
        "../../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .unwrap()
    .catalog;
    let bytes = encode(&original, false).unwrap();
    assert_eq!(
        encode(&decode(&bytes, false).unwrap(), false).unwrap(),
        bytes
    );
    let mut changed = original.clone();
    changed.faces[0].harmonize_cost = Some(changed.faces[0].mana_cost);
    let extended = encode(&changed, false).unwrap();
    let restored = decode(&extended, false).unwrap();
    assert_eq!(restored, changed);
    assert_eq!(encode(&restored, false).unwrap(), extended);
    assert_ne!(original.canonical_hash(), changed.canonical_hash());
    changed.faces[0].harmonize_cost = Some(CostExprId::from_index(u32::MAX));
    assert_eq!(
        decode(&encode(&changed, false).unwrap(), false),
        Err(ArtifactError::InvalidReference)
    );
}
