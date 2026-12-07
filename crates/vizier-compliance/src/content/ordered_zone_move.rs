use vizier_content_magic::{
    AbilityAst, AbilityZone, EffectPlayer, EffectSpec, MAXIMUM_BOUNDED_ITEMS, RegionKind,
    SpellEffectSpec, TargetChooser, TargetSpec, TargetSpecPredicate, ZoneMoveDestination,
    ZoneMovePlacement,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::permanent_type_operands;
use crate::ComplianceError;
use crate::content_support::rule_key_operand;

pub(super) fn fixed_target_group(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    let [destination, count, card_types @ ..] = operation.operands.as_slice() else {
        return Ok(None);
    };
    let Some(proto::value::Kind::Integer(count)) = count.kind else {
        return Ok(None);
    };
    if operation.operation_key != "move_target" {
        return Ok(None);
    }
    let count = u16::try_from(count)
        .ok()
        .filter(|count| (2..=MAXIMUM_BOUNDED_ITEMS).contains(count))
        .ok_or_else(|| {
            ComplianceError::invalid("fixed target count is outside the bounded vocabulary")
        })?;
    if rule_key_operand(destination) != Some("owner_hand") || card_types.is_empty() {
        return Err(ComplianceError::unsupported(
            "fixed target moves require owner_hand and card types",
        ));
    }
    Ok(Some(crate::content_support::composed_spell(
        vec![TargetSpec {
            count_binding: vizier_content_magic::TargetCountBinding::Fixed,
            minimum: count,
            maximum: count,
            predicate: TargetSpecPredicate::PermanentTypes(permanent_type_operands(card_types)?),
            distinct: true,
            chooser: TargetChooser::AbilityController,
        }],
        vec![EffectSpec::Primitive(
            vizier_content_magic::EffectPrimitive::MoveTarget(
                ZoneMoveDestination::OwnerHand.into(),
            ),
        )],
        None,
    )))
}

pub(super) fn structured(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    if operation.operation_key != "move_target_player_zone_cards_in_chosen_order" {
        return Ok(None);
    }
    let [source, destination, card_types @ ..] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "ordered move requires source and destination zones plus card types",
        ));
    };
    if card_types.is_empty() {
        return Err(ComplianceError::invalid(
            "ordered move requires at least one card type",
        ));
    }
    let source = match rule_key_operand(source) {
        Some("graveyard") => AbilityZone::Graveyard,
        _ => {
            return Err(ComplianceError::unsupported(
                "ordered move source zone is outside the portable vocabulary",
            ));
        }
    };
    let destination = match rule_key_operand(destination) {
        Some("library") => RegionKind::Library,
        _ => {
            return Err(ComplianceError::unsupported(
                "ordered move destination zone is outside the portable vocabulary",
            ));
        }
    };
    Ok(Some(AbilityAst::SpellEffects(SpellEffectSpec {
        additional_costs: Vec::new(),
        targets: vec![
            TargetSpec {
                count_binding: vizier_content_magic::TargetCountBinding::Fixed,
                minimum: 1,
                maximum: 1,
                predicate: TargetSpecPredicate::Player,
                distinct: true,
                chooser: TargetChooser::AbilityController,
            },
            TargetSpec {
                count_binding: vizier_content_magic::TargetCountBinding::Fixed,
                minimum: 0,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                predicate: TargetSpecPredicate::TargetPlayerZoneCards {
                    zone: source,
                    card_types: permanent_type_operands(card_types)?,
                    player_target_group: 1,
                },
                distinct: true,
                chooser: TargetChooser::AbilityController,
            },
        ],
        target_count_cost_increase: None,
        mode_choice: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_payment: None,
        effects: vec![EffectSpec::MoveTargetGroupToRegionInChosenOrder {
            target_group: 2,
            player: EffectPlayer::Target,
            destination: ZoneMoveDestination::PlayerRegion {
                region: destination,
                player: EffectPlayer::Target,
                placement: ZoneMovePlacement::Top,
            },
        }],
        duration: None,
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
    })))
}
