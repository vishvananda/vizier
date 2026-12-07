//! The definition ordinal carried by successful creation's reflexive action.
use vizier_rules::{ActionKind, Program};

/// Read the typed attached-creation action, refusing missing or ambiguous
/// actions and nonconstant or out-of-range definition ordinals.
#[must_use]
pub fn decode_attached_creation_reflexive(program: &Program) -> Option<u32> {
    let decoder = vizier_content_text::ProgramDecoder::new(program).ok()?;
    let [_, _, _, ordinal] = decoder
        .unique_action(ActionKind::ReflexiveAttachedCreation)
        .ok()?
    else {
        return None;
    };
    u32::try_from(decoder.integer(*ordinal).ok()?).ok()
}
