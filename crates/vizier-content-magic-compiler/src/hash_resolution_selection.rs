fn hash_resolution_selection(
    hash: &mut CanonicalHasher,
    selection: &crate::ability_spec::ResolutionPermanentSelectionSpec,
) {
    super::hash_permanent_types(hash, &selection.permanent_types);
    if !selection.required_subtypes.is_empty() {
        super::hash_len(hash, selection.required_subtypes.len());
        for subtype in &selection.required_subtypes {
            hash.bytes(subtype.as_bytes());
        }
    }
    match selection.color {
        Some(color) => {
            hash.bool(true);
            super::hash_mana_color(hash, color);
        }
        None => hash.bool(false),
    }
    match selection.tapped {
        Some(tapped) => {
            hash.bool(true);
            hash.bool(tapped);
        }
        None => hash.bool(false),
    }
    if !selection.excluded_keywords.is_empty() {
        super::hash_len(hash, selection.excluded_keywords.len());
        for keyword in &selection.excluded_keywords {
            hash.i64(keyword.runtime_tag());
        }
    }
    hash.bool(selection.controller.is_some());
    if let Some(player) = selection.controller {
        hash_trigger_player(hash, player);
    }
    hash.bool(selection.creator.is_some());
    if let Some(creator) = selection.creator {
        match creator {
            crate::ResolutionObjectDefinition::Source => hash.tag(1),
            crate::ResolutionObjectDefinition::TargetGroup(group) => {
                hash.tag(2);
                hash.u32(u32::from(group));
            }
        }
    }
    // Appended only when present, so typed-field selections keep their hashes.
    if let Some(object) = &selection.object {
        hash.tag(3);
        hash_selection_predicate(hash, object);
    }
}

pub(super) fn hash_selection_predicate(
    hash: &mut CanonicalHasher,
    object: &crate::ability_spec::SelectionPredicateSpec,
) {
    vizier_rules::program_hash::hash_predicate(hash, &object.predicate);
    super::hash_len(hash, object.inputs.len());
    for input in &object.inputs {
        match input {
            crate::TargetSpecPredicateInput::Source => hash.tag(3),
            crate::TargetSpecPredicateInput::Controller => hash.tag(1),
            crate::TargetSpecPredicateInput::Subtype(subtype) => {
                hash.tag(2);
                hash.bytes(subtype.as_bytes());
            }
            crate::TargetSpecPredicateInput::ChosenX => hash.tag(4),
            crate::TargetSpecPredicateInput::EventPlayer => hash.tag(6),
            crate::TargetSpecPredicateInput::EventAmount => hash.tag(7),
            crate::TargetSpecPredicateInput::SourceTimesKicked => hash.tag(12),
            crate::TargetSpecPredicateInput::ControllerGraveyardSize => hash.tag(15),
            crate::TargetSpecPredicateInput::ScaledX { times, plus } => {
                hash.tag(14);
                hash.tag(*times);
                hash.tag(*plus);
            }
            crate::TargetSpecPredicateInput::SourceSuccessor => hash.tag(8),
            crate::TargetSpecPredicateInput::EventSuccessor => hash.tag(13),
            crate::TargetSpecPredicateInput::DefendingPlayer => hash.tag(9),
            crate::TargetSpecPredicateInput::ActivePlayer => hash.tag(10),
            crate::TargetSpecPredicateInput::EventObject(number) => {
                hash.tag(11);
                hash.u32(u32::from(number.tag()));
            }
            crate::TargetSpecPredicateInput::Counted(value) => {
                crate::hash::target_spec::hash_computed_input(hash, value);
            }
        }
    }
}
