use super::{ProtectionSourceTypes, protection_matches_typed};
use crate::state::{ObjectQuality, ProtectionGrant, ProtectionQuality};
use vizier_content_magic::{ColorSet, ManaColor};
use vizier_core::ObjectId;
use vizier_rules::ObjectPredicate;

/// The fixed qualities never ask for an object's characteristics.
fn protection_matches(
    grants: &[ProtectionGrant],
    colors: ColorSet,
    artifact: bool,
    attachment_source: Option<ObjectId>,
) -> bool {
    super::protection_matches(grants, colors, artifact, attachment_source, &|_, _| {
        panic!("a fixed quality asked for an object")
    })
    .unwrap()
}

pub(in crate::game) fn protection_qualities_match_source_type_and_color_independently() {
    let artifact = ProtectionGrant {
        quality: ProtectionQuality::Artifacts,
        source: None,
        source_attachment_exempt: false,
        keeps: None,
    };
    let red = ProtectionGrant {
        quality: ProtectionQuality::Color(ManaColor::Red),
        ..artifact.clone()
    };
    let multicolored = ProtectionGrant {
        quality: ProtectionQuality::Multicolored,
        ..artifact.clone()
    };
    for bits in 0..32 {
        let colors = ColorSet::from_bits(bits).unwrap();
        for is_artifact in [false, true] {
            assert_eq!(
                protection_matches(std::slice::from_ref(&artifact), colors, is_artifact, None),
                is_artifact
            );
            assert_eq!(
                protection_matches(std::slice::from_ref(&red), colors, is_artifact, None),
                colors.contains(ManaColor::Red)
            );
            assert_eq!(
                protection_matches(
                    std::slice::from_ref(&multicolored),
                    colors,
                    is_artifact,
                    None
                ),
                colors.bits().count_ones() >= 2
            );
            assert_eq!(
                protection_matches(&[artifact.clone(), red.clone()], colors, is_artifact, None),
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
        keeps: None,
    };
    assert!(!protection_matches(
        std::slice::from_ref(&exempt),
        ColorSet::default(),
        true,
        Some(source)
    ));
    assert!(protection_matches(
        std::slice::from_ref(&exempt),
        ColorSet::default(),
        true,
        Some(other)
    ));
    assert!(protection_matches(
        std::slice::from_ref(&exempt),
        ColorSet::default(),
        true,
        None
    ));
    let intrinsic = ProtectionGrant {
        source_attachment_exempt: false,
        keeps: None,
        source: None,
        ..exempt.clone()
    };
    assert!(protection_matches(
        &[exempt.clone(), intrinsic],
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
        keeps: None,
    };
    for artifact in [false, true] {
        for instant in [false, true] {
            assert_eq!(
                protection_matches_typed(
                    std::slice::from_ref(&grant),
                    ColorSet::from_bits((1 << ManaColor::Red as u8) | (1 << ManaColor::Blue as u8))
                        .unwrap(),
                    ProtectionSourceTypes { artifact, instant },
                    None,
                    &|_, _| panic!("a fixed quality asked for an object"),
                )
                .unwrap(),
                instant,
            );
        }
    }
}

#[test]
fn an_object_quality_runs_once_for_each_grant_and_honors_the_exemption() {
    let source = ObjectId::from_parts(0, 1);
    let grant = ProtectionGrant {
        quality: ProtectionQuality::Objects(Box::new(ObjectQuality {
            predicate: ObjectPredicate::Token,
            operands: Vec::new(),
            you: None,
        })),
        source: Some(source),
        source_attachment_exempt: true,
        keeps: None,
    };
    let tests = std::cell::Cell::new(0);
    let matches = |attachment_source| {
        super::protection_matches(
            &[grant.clone(), grant.clone()],
            ColorSet::default(),
            false,
            attachment_source,
            &|_, _| {
                tests.set(tests.get() + 1);
                Ok(false)
            },
        )
        .unwrap()
    };
    assert!(!matches(None));
    assert_eq!(tests.get(), 2);
    assert!(!matches(Some(source)));
    assert_eq!(tests.get(), 2);
}

#[test]
fn controller_counts_are_not_guessed_in_protection_quality() {
    use vizier_rules::{IntegerComparison, ObjectNumber};

    let predicate = ObjectPredicate::Compare {
        number: ObjectNumber::ControllerGraveyardCardCount,
        comparison: IntegerComparison::LessThanOrEqual,
        value: 3,
    };
    // A historical source cannot supply its controller's current graveyard.
    assert!(super::quality_holds(&predicate, ColorSet::default(), &|_| Ok(true)).is_err());
    let negated = ObjectPredicate::Not(Box::new(predicate));
    assert!(super::quality_holds(&negated, ColorSet::default(), &|_| Ok(true)).is_err());
}
