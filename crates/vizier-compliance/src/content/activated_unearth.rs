use super::{
    AbilityAst, ComplianceError, StructuredAbility, ability_ordinal, ordinary_activation, proto,
};
use vizier_content_magic::{
    AbilityZone, ActivationTiming, EffectRecipient, EffectSpec, GrantedKeyword, RegionKind,
    ScheduleBoundaryKind, ScheduleStep, ZoneMoveDestination, ZoneMovePlacement,
};

pub(super) fn structured(
    index: usize,
    ability: &proto::AbilityDefinition,
    mana_cost: vizier_content_magic::ManaCostExpr,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    if !operation.operands.is_empty()
        || ability.taps_source
        || ability.sacrifices_source
        || !ability.costs.is_empty()
        || ability.source_disposition != proto::ActivationSourceDisposition::Unspecified as i32
    {
        return Err(ComplianceError::invalid(
            "unearth fixture has only a mana cost",
        ));
    }
    let mut activation = ordinary_activation(mana_cost, false);
    activation.active_zones = Some(vec![AbilityZone::Graveyard]);
    activation.timing = ActivationTiming::Sorcery;
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![
                EffectSpec::Primitive(vizier_content_magic::EffectPrimitive::MoveSource(
                    vizier_content_magic::SourceMovement {
                        object: vizier_content_magic::SourceMovementObject::Source,
                        optional: false,
                        followup: None,
                        destination: ZoneMoveDestination::SourceControllerBattlefield,
                    },
                )),
                EffectSpec::GrantKeyword {
                    keyword: GrantedKeyword::Haste,
                    recipient: EffectRecipient::Source,
                },
                EffectSpec::ScheduleEffect {
                    boundary: ScheduleBoundaryKind::any(ScheduleStep::End),
                    unless_paid: None,
                    effect: vizier_content_magic::ScheduledPayload::CapturedObject {
                        subject: vizier_content_magic::EffectRecipient::Source,
                        action: vizier_content_magic::ScheduledObjectAction::Move(
                            ZoneMoveDestination::SharedRegion {
                                region: RegionKind::Exile,
                                placement: ZoneMovePlacement::Top,
                            },
                        ),
                    },
                },
            ],
            duration: None,
        },
    })
}
