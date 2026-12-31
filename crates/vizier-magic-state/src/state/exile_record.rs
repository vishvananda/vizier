//! CR 607.2a. One record of the cards that an object exiled.
//!
//! The record is a designation on the object for each card. It is written as
//! the card is exiled, and a card that leaves exile is a new object (rule
//! 400.7), so its entry ends then. The materials of a crafted permanent are
//! the cards it exiled to be crafted, so they are entries of the same record.
//! A read visits the entries of one object and no other card in exile.

use super::{
    DesignationKindId, DesignationState, EventApplyError, MagicState, ObjectReference, ObjectRole,
    ObjectState, RuleTag, TypedValue, ZoneKind,
};
use vizier_core::ObjectId;

/// A card that a linked ability of the object exiled.
pub const EXILED_WITH_DESIGNATION: DesignationKindId = DesignationKindId(46);
pub const EXILED_WITH_RULE: RuleTag = RuleTag(607_002);

/// The rule that writes an entry of this kind, for a kind that is an entry of
/// the record.
pub fn entry_rule(kind: DesignationKindId) -> Option<RuleTag> {
    if kind == EXILED_WITH_DESIGNATION {
        Some(EXILED_WITH_RULE)
    } else if kind == super::craft::MATERIAL_DESIGNATION {
        Some(RuleTag(702_167))
    } else {
        None
    }
}

/// Whether the entry names a card that has left exile since. Only a snapshot
/// keeps such an entry: the live record drops it. The card that left is a new
/// object (rule 400.7), so no reader of the record counts it.
pub fn ended(state: &MagicState, entry: &DesignationState) -> bool {
    entry_rule(entry.kind).is_some()
        && matches!(
            entry.value,
            TypedValue::Object(ObjectReference::Live(card)) if state.objects().get(card).is_none()
        )
}

/// The object, or the object as it last existed.
pub fn holder<'a>(state: &'a MagicState, object: &ObjectReference) -> Option<&'a ObjectState> {
    match object {
        ObjectReference::Live(object) => state.objects().get(*object),
        ObjectReference::LastKnown(id) => {
            state.last_known.get(*id).map(|snapshot| &snapshot.object)
        }
    }
}

/// The cards of the record that are still in exile, in identity order. A
/// token is not a card.
pub fn cards(state: &MagicState, source: &ObjectReference) -> Vec<ObjectId> {
    holder(state, source).map_or_else(Vec::new, |host| {
        members(state, host, |kind| entry_rule(kind).is_some())
    })
}

pub fn members(
    state: &MagicState,
    host: &ObjectState,
    counted: impl Fn(DesignationKindId) -> bool,
) -> Vec<ObjectId> {
    let mut cards = Vec::new();
    for designation in &host.designations {
        if !counted(designation.kind) {
            continue;
        }
        let TypedValue::Object(ObjectReference::Live(card)) = designation.value else {
            continue;
        };
        let Some(object) = state.objects().get(card) else {
            continue;
        };
        if object.game != host.game
            || object.is_token()
            || !matches!(object.role, ObjectRole::ZoneCard)
            || !state.instances.get(host.game).is_some_and(|game| {
                game.regions
                    .get(object.location.region)
                    .is_some_and(|region| region.kind == ZoneKind::Exile)
            })
        {
            continue;
        }
        cards.push(card);
    }
    cards.sort_unstable();
    cards.dedup();
    cards
}

/// Replace the designations of an object. A change that leaves the record as
/// it was does not read it: a card can go on the record between the plan of
/// that change and its commit, and the change keeps the entry.
pub(super) fn replace_beside_record(
    current: &mut super::SharedDesignationSet,
    before: &super::SharedDesignationSet,
    after: &super::SharedDesignationSet,
) -> Result<(), EventApplyError> {
    let has_record =
        |set: &[DesignationState]| set.iter().any(|v| v.kind == EXILED_WITH_DESIGNATION);
    if !has_record(current) && !has_record(before) && !has_record(after) {
        if current != before {
            return Err(EventApplyError::Precondition);
        }
        *current = after.clone();
        return Ok(());
    }
    let record = |value: &&DesignationState| value.kind == EXILED_WITH_DESIGNATION;
    let others = |value: &&DesignationState| value.kind != EXILED_WITH_DESIGNATION;
    if !before.iter().filter(record).eq(after.iter().filter(record)) {
        if current != before {
            return Err(EventApplyError::Precondition);
        }
        *current = after.clone();
        return Ok(());
    }
    if !current
        .iter()
        .filter(others)
        .eq(before.iter().filter(others))
    {
        return Err(EventApplyError::Precondition);
    }
    let kept = current.iter().filter(record).cloned().collect::<Vec<_>>();
    *current = super::SharedDesignationSet::from_vec(
        after.iter().filter(others).cloned().chain(kept).collect(),
    );
    Ok(())
}
