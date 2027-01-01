//! The canonical token creator owns identities; counters are part of entry.
use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::{EngineFault, MagicEngine};
use vizier_content_magic::TokenDefId;
use vizier_core::PlayerId;

pub(super) fn plan(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    sink: &mut CoreActionSink<'_>,
    definition: TokenDefId,
    controller: PlayerId,
    amount: i64,
) -> Result<(), EngineFault> {
    super::token_creation::plan_with_counters(
        engine,
        source,
        sink,
        (definition, controller, 1),
        None,
        (super::PLUS_ONE_PLUS_ONE_COUNTER, amount),
    )
}
