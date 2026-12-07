//! The noncopiable abilities granted by CR 701.60c participate in layer 6.
use super::{CharacteristicError, CharacteristicQuery, CurrentCharacteristics};
use crate::state::{MagicState, SUSPECTED_DESIGNATION, Timestamp};
use vizier_content_magic::DefinitionCatalog;
use vizier_core::ObjectId;
pub(super) fn timestamp(state: &MagicState, object: ObjectId) -> Option<Timestamp> {
    state
        .objects()
        .get(object)?
        .designations
        .iter()
        .find(|record| record.kind == SUSPECTED_DESIGNATION)
        .map(|record| record.created_at)
}
/// Merge the rules-granted abilities with resolved and static ability effects.
/// Taking the pending timestamp prevents a later removal from being undone.
pub(super) fn grant_before(
    pending: &mut Option<Timestamp>,
    limit: Option<Timestamp>,
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
) {
    if pending.is_some_and(|timestamp| limit.is_none_or(|limit| timestamp <= limit)) {
        *pending = None;
        if let Some(menace) = catalog.registries.keywords.id_for("Menace")
            && let Err(index) = current.keywords.binary_search(&menace)
        {
            current.keywords.insert(index, menace);
        }
    }
}
/// Removing all abilities removes the granted blocking restriction, but neither
/// the designation nor another grant of menace decides this predicate.
pub(super) fn blocking_restriction(
    query: &mut CharacteristicQuery<'_>,
    object: ObjectId,
    current: &CurrentCharacteristics,
) -> Result<bool, CharacteristicError> {
    let Some(timestamp) = timestamp(query.state, object) else {
        return Ok(false);
    };
    super::ability_grant::survives(query, object, current, timestamp)
}
