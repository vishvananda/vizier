use super::{
    ComplianceError, StructuredAbility, ability_ordinal, activated_effects, integer_operand,
    ordinary_activation, proto, rule_key_operand,
};
use vizier_content_magic::{
    EffectPlayer, EffectRecipient, EffectSpec, ManaCostExpr, ObjectSetSelector, RegionKind,
    TargetChooser, TargetSpec, TargetSpecPredicate, ZoneMoveDestination, ZoneMovePlacement,
};

pub(super) fn mill_target_player(
    index: usize,
    ability: &proto::AbilityDefinition,
    mana_cost: ManaCostExpr,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    let [count] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid("targeted mill requires one count"));
    };
    let count = u16::try_from(integer_operand(count)?)
        .ok()
        .filter(|count| *count > 0)
        .ok_or_else(|| ComplianceError::invalid("targeted mill count must be positive"))?;
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: activated_effects(
            ordinary_activation(mana_cost, ability.taps_source),
            vec![TargetSpec {
                count_binding: vizier_content_magic::TargetCountBinding::Fixed,
                minimum: 1,
                maximum: 1,
                predicate: TargetSpecPredicate::Player,
                distinct: true,
                chooser: TargetChooser::AbilityController,
            }],
            vec![EffectSpec::Primitive(
                vizier_content_magic::EffectPrimitive::Mill {
                    count: vizier_content_magic::NumberExpr::Constant(i64::from(count)),
                    recipient: EffectRecipient::Target,
                },
            )],
            None,
        ),
    })
}

pub(super) fn structured(
    index: usize,
    ability: &proto::AbilityDefinition,
    mana_cost: ManaCostExpr,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    let [source, destination] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "owned-region movement requires source and destination regions",
        ));
    };
    if rule_key_operand(source) != Some("graveyard")
        || rule_key_operand(destination) != Some("library")
    {
        return Err(ComplianceError::unsupported(
            "owned-region movement currently requires graveyard to library",
        ));
    }
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: activated_effects(
            ordinary_activation(mana_cost, ability.taps_source),
            Vec::new(),
            vec![
                EffectSpec::Primitive(vizier_content_magic::EffectPrimitive::MoveObjectSet {
                    choice: vizier_content_magic::ObjectSetChoice::All,
                    selection: vizier_content_magic::MagicMovementSetSelection {
                        selector: ObjectSetSelector {
                            region: RegionKind::Graveyard,
                            region_owner: Some(EffectPlayer::AbilityController),
                            permanent_types: Vec::new(),
                            controller: None,
                            color: None,
                            color_negated: false,
                            owner: None,
                            required_subtypes: Vec::new(),
                            excluded_subtypes: Vec::new(),
                            excluded_keywords: Vec::new(),
                            nontoken: false,
                            tapped: None,
                            tap_history: vizier_content_magic::ObjectSetTapHistory::Any,
                            original_expansion: None,
                            exclude_source: false,
                        },
                        object_owner: None,
                    },
                    destination: ZoneMoveDestination::PlayerRegion {
                        region: RegionKind::Library,
                        player: EffectPlayer::AbilityController,
                        placement: ZoneMovePlacement::Top,
                    },
                }),
                EffectSpec::Primitive(vizier_content_magic::EffectPrimitive::ShuffleRegion {
                    region: vizier_content_magic::MagicLibraryRegion {
                        player: EffectPlayer::AbilityController,
                    },
                }),
            ],
            None,
        ),
    })
}
