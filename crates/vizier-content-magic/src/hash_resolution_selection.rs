fn hash_resolution_selection(
    hash: &mut CanonicalHasher,
    selection: &crate::ResolutionPermanentSelectionDefinition,
) {
    hash_len(hash, selection.card_types.len());
    for card_type in &selection.card_types {
        hash.u32(card_type.index());
    }
    match selection.color {
        Some(color) => {
            hash.bool(true);
            hash_mana_color(hash, color);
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
        hash_len(hash, selection.excluded_keywords.len());
        for keyword in &selection.excluded_keywords {
            hash.u32(keyword.index());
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
    // Keep prior hashes stable when this appended selector field is empty.
    if !selection.required_subtypes.is_empty() {
        hash_len(hash, selection.required_subtypes.len());
        for subtype in &selection.required_subtypes {
            hash.u32(subtype.index());
        }
    }
    // Appended only when present, so typed-field selections keep their hashes.
    if let Some(object) = &selection.object {
        hash.tag(3);
        hash_selection_predicate(hash, object);
    }
}

fn hash_selection_predicate(
    hash: &mut CanonicalHasher,
    object: &crate::SelectionPredicateDefinition,
) {
    vizier_rules::program_hash::hash_predicate(hash, &object.predicate);
    hash_len(hash, object.inputs.len());
    for input in &object.inputs {
        match input {
            crate::TargetPredicateInput::Source => hash.tag(3),
            crate::TargetPredicateInput::Controller => hash.tag(1),
            crate::TargetPredicateInput::Subtype(subtype) => {
                hash.tag(2);
                hash.u32(subtype.index());
            }
            crate::TargetPredicateInput::ChosenX => hash.tag(4),
            crate::TargetPredicateInput::EventPlayer => hash.tag(6),
            crate::TargetPredicateInput::EventAmount => hash.tag(7),
            crate::TargetPredicateInput::SourceTimesKicked => hash.tag(12),
            crate::TargetPredicateInput::ControllerGraveyardSize => hash.tag(15),
            crate::TargetPredicateInput::ScaledX { times, plus } => {
                hash.tag(14);
                hash.tag(*times);
                hash.tag(*plus);
            }
            crate::TargetPredicateInput::SourceSuccessor => hash.tag(8),
            crate::TargetPredicateInput::EventSuccessor => hash.tag(13),
            crate::TargetPredicateInput::DefendingPlayer => hash.tag(9),
            crate::TargetPredicateInput::ActivePlayer => hash.tag(10),
            crate::TargetPredicateInput::EventObject(number) => {
                hash.tag(11);
                hash.u32(u32::from(number.tag()));
            }
            crate::TargetPredicateInput::Counted { program, register } => {
                hash.tag(5);
                hash.u32(program.index());
                hash.u32(u32::from(*register));
            }
        }
    }
}
