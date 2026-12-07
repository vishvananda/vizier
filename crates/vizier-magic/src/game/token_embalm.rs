//! Embalm exceptions are copied values (CR 702.128), not continuous effects.
use super::{EngineFault, MagicEngine, MagicEventKind, ObjectReference, PlayerId, TokenDefId};
pub(super) fn plan(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    copied: &ObjectReference,
    pending: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut events =
        super::plan_copy_reference_after(engine, source, controller, definition, copied, pending)?;
    let [MagicEventKind::ObjectCreated { object, .. }] = events.as_mut_slice() else {
        return Err(EngineFault::Arena);
    };
    let crate::state::Representation::CardLike(representation) = &mut object.representation else {
        return Err(EngineFault::Characteristics);
    };
    let copy = representation
        .copy
        .as_mut()
        .ok_or(EngineFault::Characteristics)?;
    copy.copiable.mana_cost = None;
    copy.copiable.colors =
        vizier_content_magic::ColorSet::from_bits(1).map_err(|_| EngineFault::Characteristics)?;
    let token = engine
        .pack
        .catalog()
        .token(definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let [zombie] = token.type_line.subtypes.as_slice() else {
        return Err(EngineFault::AbilityDefinition);
    };
    let zombie = *zombie;
    if !copy.copiable.type_line.subtypes.contains(&zombie) {
        copy.copiable.type_line.subtypes.push(zombie);
        copy.copiable.type_line.subtypes.sort();
    }
    // Further copies inherit the no-mana-cost exception from these copied values.
    Ok(events)
}
