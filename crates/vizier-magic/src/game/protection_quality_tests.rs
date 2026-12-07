use super::{ProtectionSourceTypes, protection_matches, protection_matches_typed};
use crate::state::{ProtectionGrant, ProtectionQuality};
use vizier_content_magic::{ColorSet, ManaColor};
use vizier_core::ObjectId;

pub(in crate::game) fn protection_qualities_match_source_type_and_color_independently() {
    let artifact = ProtectionGrant {
        quality: ProtectionQuality::Artifacts,
        source: None,
        source_attachment_exempt: false,
    };
    let red = ProtectionGrant {
        quality: ProtectionQuality::Color(ManaColor::Red),
        ..artifact
    };
    let multicolored = ProtectionGrant {
        quality: ProtectionQuality::Multicolored,
        ..artifact
    };
    for bits in 0..32 {
        let colors = ColorSet::from_bits(bits).unwrap();
        for is_artifact in [false, true] {
            assert_eq!(
                protection_matches(&[artifact], colors, is_artifact, None),
                is_artifact
            );
            assert_eq!(
                protection_matches(&[red], colors, is_artifact, None),
                colors.contains(ManaColor::Red)
            );
            assert_eq!(
                protection_matches(&[multicolored], colors, is_artifact, None),
                colors.bits().count_ones() >= 2
            );
            assert_eq!(
                protection_matches(&[artifact, red], colors, is_artifact, None),
                is_artifact || colors.contains(ManaColor::Red)
            );
        }
    }
}

pub(in crate::game) fn source_attachment_exemption_does_not_disable_other_protection_grants() {
    let source = ObjectId::from_parts(0, 1);
    let other = ObjectId::from_parts(1, 1);
    let exempt = ProtectionGrant {
        quality: ProtectionQuality::Artifacts,
        source: Some(source),
        source_attachment_exempt: true,
    };
    assert!(!protection_matches(
        &[exempt],
        ColorSet::default(),
        true,
        Some(source)
    ));
    assert!(protection_matches(
        &[exempt],
        ColorSet::default(),
        true,
        Some(other)
    ));
    assert!(protection_matches(
        &[exempt],
        ColorSet::default(),
        true,
        None
    ));
    let intrinsic = ProtectionGrant {
        source_attachment_exempt: false,
        source: None,
        ..exempt
    };
    assert!(protection_matches(
        &[exempt, intrinsic],
        ColorSet::default(),
        true,
        Some(source)
    ));
}

#[test]
fn instant_qualification_is_independent_of_artifact_and_colors() {
    let grant = ProtectionGrant {
        quality: ProtectionQuality::Instants,
        source: None,
        source_attachment_exempt: false,
    };
    for artifact in [false, true] {
        for instant in [false, true] {
            assert_eq!(
                protection_matches_typed(
                    &[grant],
                    ColorSet::from_bits((1 << ManaColor::Red as u8) | (1 << ManaColor::Blue as u8))
                        .unwrap(),
                    ProtectionSourceTypes { artifact, instant },
                    None,
                ),
                instant,
            );
        }
    }
}
