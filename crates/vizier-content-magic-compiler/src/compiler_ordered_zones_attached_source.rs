use vizier_rules::Program;

use super::{AbilitySpec, EffectPrimitive, EffectSpec};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Activated {
        return None;
    }
    let returns_source = match spec.effects.as_slice() {
        [
            EffectSpec::Primitive(EffectPrimitive::MoveAttachedObject {
                policy:
                    crate::MagicAttachedMovementPolicy {
                        tapped: false,
                        shuffle_library: false,
                    },
                destination: crate::ZoneMoveDestination::OwnerHand,
            }),
        ] => false,
        [
            EffectSpec::Primitive(EffectPrimitive::MoveAttachedObject {
                policy:
                    crate::MagicAttachedMovementPolicy {
                        tapped: false,
                        shuffle_library: false,
                    },
                destination: crate::ZoneMoveDestination::OwnerHand,
            }),
            EffectSpec::Primitive(EffectPrimitive::MoveSource(crate::SourceMovement {
                object: crate::SourceMovementObject::Source,
                optional: false,
                followup: None,
                destination: crate::ZoneMoveDestination::OwnerHand,
            })),
        ] => true,
        _ => return None,
    };

    Some(vizier_content_magic::attached_owner_hand_return_program(
        returns_source,
    ))
}
