use super::super::query::RulesQuery;
use super::super::{EngineFault, MagicEngine};
use super::{CoreActionSink, CoreActionSource};
use crate::state::TargetRef;

pub(super) fn plan_target(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    target: &TargetRef,
    tapped: bool,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    super::super::trigger_tapped::push_mutation(
        engine,
        source.source_plan,
        target,
        tapped,
        Some(source.controller),
        sink.mutations,
    )
}

pub(super) fn plan(
    engine: &MagicEngine,
    query: &RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    tapped: bool,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    if let Some(attached_object) =
        super::super::query::attached_object_for_reference(*query, &source.source)
    {
        super::super::trigger_tapped::push_mutation(
            engine,
            source.source_plan,
            &TargetRef::Object(attached_object),
            tapped,
            Some(source.controller),
            sink.mutations,
        )?;
    }
    Ok(())
}
