use vizier_content_magic::{AbilityAst, EffectPlayer, EffectSpec, PermanentType};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{positive_u32_operand, spell_without_targets};
use crate::ComplianceError;
use crate::content_support::rule_key_operand;

pub(super) fn structured(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    match (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        ("create_token", operands) => super::token::spell(operands).map(Some),
        ("add_mana_for_each", [selector, kind])
            if rule_key_operand(selector) == Some("creature_card_in_graveyard") =>
        {
            Ok(Some(spell_without_targets(vec![
                EffectSpec::ForEachObjectSetManaAndLife {
                    selector: vizier_content_magic::ObjectSetSelector {
                        color: None,
                        color_negated: false,
                        region: vizier_content_magic::RegionKind::Graveyard,
                        region_owner: Some(EffectPlayer::AbilityController),
                        permanent_types: vec![PermanentType::Creature],
                        controller: None,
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
                    color: super::mana_kind_operand(kind)?,
                    life: 0,
                },
            ])))
        }
        ("add_mana_for_each", _) => Err(ComplianceError::invalid(
            "local counted mana spell requires creature_card_in_graveyard and one mana kind",
        )),
        ("look_at_top_choose_one_reorder", [count]) => {
            let count = positive_u32_operand(count, "top-library count")?;
            let count = u16::try_from(count)
                .map_err(|_| ComplianceError::invalid("top-library count is too large"))?;
            Ok(Some(spell_without_targets(vec![
                EffectSpec::ReorderRegionTop {
                    count,
                    destination: Some(vizier_content_magic::ZoneMoveDestination::PlayerRegion {
                        region: vizier_content_magic::RegionKind::Hand,
                        player: EffectPlayer::AbilityController,
                        placement: vizier_content_magic::ZoneMovePlacement::Top,
                    }),
                },
            ])))
        }
        ("look_at_top_choose_one_reorder", _) => Err(ComplianceError::invalid(
            "local top-library choice requires one positive count",
        )),
        _ => Ok(None),
    }
}
