use vizier_content_magic::{
    EffectRecipient, EffectSpec, SourceTapCondition, StructuredAbility, TriggerConditionSpec,
    TriggerControllerScope, TriggerStep,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ability_ordinal, step_trigger_spec, trigger_ast};
use crate::ComplianceError;

pub(super) fn upkeep(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "upkeep_unique_greatest_life_player_controls_source"
        || !operation.operands.is_empty()
    {
        return Ok(None);
    }
    let mut trigger = step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.intervening_condition = Some(TriggerConditionSpec::UniqueGreatestLifePlayerExists);
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: trigger_ast(
            trigger,
            EffectSpec::SetControllerToUniqueGreatestLifePlayer {
                recipient: EffectRecipient::Source,
            },
        ),
    }))
}
