use super::{EngineFault, MagicEngine};
use crate::state::{
    CopyState, MagicEventKind, ObjectReference, ObjectRole, StackAbilityState, TargetRef,
    derive_copiable_values,
};

pub(super) fn push_mutation(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    target: &TargetRef,
    copy_colors: bool,
    retain_source_ability: bool,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let (ObjectReference::Live(source), TargetRef::Object(target)) = (&ability.source, target)
    else {
        return Ok(());
    };
    let source_object = engine
        .state
        .objects()
        .get(*source)
        .ok_or(EngineFault::StackObject)?;
    if !matches!(source_object.role, ObjectRole::Permanent(_)) {
        return Ok(());
    }
    let source_card = source_object
        .representation
        .card_like()
        .ok_or(EngineFault::Characteristics)?;
    let before = source_card.copy.as_deref().cloned();
    let mut copiable = crate::state::values_to_copy(
        engine
            .state
            .objects()
            .get(*target)
            .ok_or(EngineFault::Characteristics)?,
        engine.pack.catalog(),
        &engine.characteristic_rules,
    )
    .map_err(|_| EngineFault::Characteristics)?;
    if !copy_colors {
        copiable.colors = derive_copiable_values(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            *source,
        )
        .map_err(|_| EngineFault::Characteristics)?
        .colors;
    }
    if retain_source_ability {
        // Each added instance remains a separate ability, even when copied.
        copiable.abilities.push(ability.definition);
        copiable.abilities.sort_by_key(|ability| ability.index());
    }
    mutations.push(MagicEventKind::CopyStateChanged {
        object: *source,
        before: before.map(Box::new),
        after: Some(Box::new(CopyState {
            copiable,
            copied_from: ObjectReference::Live(*target),
            creator: super::object_provenance::creator_of_copy(
                engine,
                &ObjectReference::Live(*target),
            ),
            established_at: engine.state.next_timestamp,
            beneath: Vec::new(),
            other_face: None,
            other_face_nonmodal: false,
        })),
    });
    Ok(())
}
