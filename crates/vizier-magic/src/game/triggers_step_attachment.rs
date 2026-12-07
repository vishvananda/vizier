use super::super::query::RulesQuery;
use super::{EngineFault, PlayerId};
use vizier_core::ObjectId;

pub(super) fn controller(
    query: RulesQuery<'_>,
    source: ObjectId,
    attached: Option<ObjectId>,
) -> Result<Option<PlayerId>, EngineFault> {
    if let Some(player) = query.attached_player(source) {
        return Ok(Some(player));
    }
    let Some(attached) = attached else {
        return Ok(None);
    };
    let controller = query
        .current_characteristics_shared(attached)
        .map_err(|_| EngineFault::Characteristics)?
        .controller
        .ok_or(EngineFault::TriggerPlayer)?;
    Ok(Some(controller))
}
