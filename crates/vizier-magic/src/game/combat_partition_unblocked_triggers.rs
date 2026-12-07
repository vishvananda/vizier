use super::{EngineFault, MagicEngine};
use vizier_content_magic::{AbilityDefinition, TriggerEventKind};
use vizier_core::ObjectId;

pub(super) fn definitions(
    engine: &MagicEngine,
    source: ObjectId,
) -> Result<Vec<&AbilityDefinition>, EngineFault> {
    super::combat_trigger_definitions::definitions(
        engine,
        source,
        TriggerEventKind::AttackerUnblocked,
    )
}
