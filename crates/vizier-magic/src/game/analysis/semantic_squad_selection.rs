//! Squad's public exile-payment references use the shared graveyard provenance proof.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::{ObjectState, StackChoices};
pub(super) fn public_selection(
    engine: &crate::MagicEngine,
    object: &ObjectState,
    choices: &StackChoices,
) -> bool {
    let Some(face) = object.representation.card_like().map(|card| card.face.face) else {
        return false;
    };
    let Some(count) = crate::game::replicate::exile_count(engine, face, choices) else {
        return false;
    };
    count > 0 && super::escape::public_exile_selection(engine, object, choices, usize::from(count))
}
