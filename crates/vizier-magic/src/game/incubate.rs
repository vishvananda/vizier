//! The canonical token creator owns identities; counters are part of entry.
use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::{EngineFault, MagicEngine};
use crate::state::{GameInt, MagicEventKind};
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
    let mut created = super::token_creation::plan_after(
        engine,
        &source.source,
        controller,
        definition,
        1,
        sink.mutations,
    )?;
    for event in &mut created {
        // Another token that a count rule adds gets no counters.
        if let MagicEventKind::ObjectCreated { object, .. } = event
            && amount > 0
            && super::token_creation::of_definition(object, definition)
        {
            object
                .counters
                .insert(super::PLUS_ONE_PLUS_ONE_COUNTER, GameInt::from(amount));
        }
    }
    sink.mutations.append(&mut created);
    Ok(())
}
