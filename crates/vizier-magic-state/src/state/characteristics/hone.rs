//! "A hone counter on an Equipment gives +1/+0 to any creature that
//! Equipment is attached to" (rule 122.1j). The counter does this by itself,
//! also when the Equipment has no abilities. It applies in layer 7c with the
//! other counters (rule 613.4c).
//!
//! Work: one test in a game whose card pack puts no hone counter. In another
//! game, one lookup of the attachments of the permanent in the index of the
//! game, and one counter lookup for each. The types of an Equipment are
//! derived only when it has a hone counter. A permanent without attachments
//! keeps an answer that depends on no other object.

use super::{CharacteristicError, CharacteristicRules, CurrentCharacteristics};
use crate::state::{MagicState, ObjectRole};
use vizier_content_magic::DefinitionCatalog;
use vizier_core::ObjectId;

pub(super) fn apply(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
    current: &mut CurrentCharacteristics,
) -> Result<(), CharacteristicError> {
    if !rules.hone {
        return Ok(());
    }
    let Some(power) = current.power else {
        return Ok(());
    };
    let Some(object) = state.objects().get(object_id) else {
        return Err(CharacteristicError::UnknownObject);
    };
    if !matches!(object.role, ObjectRole::Permanent(_)) {
        return Ok(());
    }
    let hone = crate::counter_kind::HONE_COUNTER;
    let mut total = power;
    for &from in state.attachment_sources_of_derived_host(object.game, object_id)? {
        let Some(attached) = state.objects().get(from) else {
            continue;
        };
        let Some(count) = attached.counters.get(&hone) else {
            continue;
        };
        if !matches!(&attached.role, ObjectRole::Permanent(status) if !status.phased_out) {
            continue;
        }
        let equipment = catalog.registries.subtypes.id_for("Equipment");
        let types = super::derive_before_power_toughness(state, catalog, rules, from)?.type_line;
        if !equipment.is_some_and(|equipment| types.subtypes.contains(&equipment)) {
            continue;
        }
        total = total
            .checked_add(*count)
            .map_err(|_| CharacteristicError::NumericOverflow)?;
    }
    current.power = Some(total);
    Ok(())
}
