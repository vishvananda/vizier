use super::{
    BoundaryContext, CauseRef, CommittedEvent, EngineFault, EventTransaction, stage_zone_changes,
};
use vizier_core::{EventSeq, ObjectId, PlayerId};

pub(super) fn stage(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    target: ObjectId,
    controller: PlayerId,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let request = crate::game::exile_return_transformed::return_request(
        crate::game::query::RulesQuery::new(transaction.state(), context.pack, context.rules),
        target,
        controller,
    )?;
    if let Some(request) = request {
        stage_zone_changes(transaction, context, cause, parent, &[request])
    } else {
        Ok(Vec::new())
    }
}
