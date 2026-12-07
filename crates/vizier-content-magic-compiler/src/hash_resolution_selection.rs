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
}
