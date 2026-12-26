//! Rules 702.106a and 315.5b: a conspiracy with hidden agenda is put into the
//! command zone face down, with a secretly chosen card name. The name is a
//! choice of the object, which the abilities read while it is face up.

use super::{
    CHOSEN_CARD_NAME_DESIGNATION, DesignationOccurrenceId, DesignationState, Duration, ObjectState,
    Representation, RuleTag, RulesSource, Timestamp, TypedValue,
};
use vizier_content_magic::CardNameId;

/// The face-down profile of the card: it has no characteristics.
pub const HIDDEN_AGENDA: RuleTag = RuleTag(702_106);

/// Turns the card face down with its chosen name. `None` for an object that
/// is no physical card.
pub fn hide(object: &mut ObjectState, name: CardNameId) -> Option<()> {
    let Representation::CardLike(card) = &mut object.representation else {
        return None;
    };
    card.face.face_down = Some(HIDDEN_AGENDA);
    let component = card.components().first().copied()?;
    object.designations.push(DesignationState {
        id: DesignationOccurrenceId(u64::from(component.index()) + 1),
        kind: CHOSEN_CARD_NAME_DESIGNATION,
        slot: 0,
        value: TypedValue::CardName(name),
        source: RulesSource::Rule(HIDDEN_AGENDA),
        created_at: Timestamp(0),
        duration: Duration::Permanent,
    });
    Some(())
}

/// Whether the object is a face-down conspiracy.
pub(crate) fn is_hidden(object: &ObjectState) -> bool {
    object
        .representation
        .card_like()
        .is_some_and(|card| card.face.face_down == Some(HIDDEN_AGENDA))
}
