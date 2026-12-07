use vizier_core::CanonicalHasher;

pub(super) fn hash(
    hash: &mut CanonicalHasher,
    controller: crate::TargetControllerRelation,
    tapped: bool,
) {
    hash.tag(if tapped { 50 } else { 63 });
    hash.tag(match controller {
        crate::TargetControllerRelation::Any => 1,
        crate::TargetControllerRelation::SourceController => 2,
        crate::TargetControllerRelation::OpponentOfSourceController => 3,
        crate::TargetControllerRelation::NotSourceController => 4,
        crate::TargetControllerRelation::ControllerControlsBasicLand(land_type) => {
            4 + land_type.runtime_bit()
        }
    });
}
