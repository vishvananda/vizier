use crate::LandwalkLandQuality;
use vizier_rules::Program;

pub(super) fn lower(quality: LandwalkLandQuality) -> Program {
    crate::compiler_effects::constant_restriction_program(Vec::new(), quality.restriction_kind())
}

#[cfg(test)]
pub(crate) fn assert_contract() {
    use vizier_content_magic::{StaticRestriction, decode_static_restriction};
    use vizier_rules::{Operation, RestrictionKind};

    for (quality, kind) in [
        (
            LandwalkLandQuality::Legendary,
            RestrictionKind::LegendaryLandwalk,
        ),
        (
            LandwalkLandQuality::Nonbasic,
            RestrictionKind::NonbasicLandwalk,
        ),
        (LandwalkLandQuality::Snow, RestrictionKind::SnowLandwalk),
    ] {
        let program = lower(quality);
        assert!(matches!(
            program.operations.as_slice(),
            [Operation::EmitRestriction { kind: actual, inputs }, Operation::Return]
                if *actual == kind && inputs.is_empty()
        ));
        assert_eq!(
            decode_static_restriction(&program).unwrap(),
            StaticRestriction::LandwalkLandQuality(quality)
        );
    }
}
