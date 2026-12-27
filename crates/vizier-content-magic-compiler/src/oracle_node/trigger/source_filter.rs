//! An event that names one object: the source of the ability or the permanent
//! that it is attached to, and whose graveyard a move of the source uses.

use oracle_ir_grammar::model::ir;

/// A permanent put into a graveyard from the battlefield goes to
/// its owner's graveyard (rule 400.3). Quantifying over all owners
/// leaves the event subject unchanged. Keep narrower filters intact.
pub(super) fn any_owner(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::OwnedBy(ir::PlayerSet::All))
}

/// The event names a single object and has no other restrictions.
fn named_object(objects: &ir::ObjectFilter) -> Option<&ir::ObjectRef> {
    if let ir::ObjectFilter::AllOf(filters) = objects {
        let mut restrictions = filters.iter().filter(|filter| !any_owner(filter));
        let object = restrictions.next()?;
        return restrictions
            .next()
            .is_none()
            .then(|| named_object(object))
            .flatten();
    }
    if let ir::ObjectFilter::SameObject(object) = objects {
        return Some(object);
    }
    None
}

/// "This creature of yours": the source, owned by the ability's controller.
fn own_source(objects: &ir::ObjectFilter) -> bool {
    let ir::ObjectFilter::AllOf(filters) = objects else {
        return false;
    };
    matches!(
        filters.as_slice(),
        [
            ir::ObjectFilter::OwnedBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
        ] | [
            ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            ir::ObjectFilter::OwnedBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        ]
    )
}

/// "Is put into your graveyard from the battlefield": a permanent goes to the
/// graveyard of its owner, so the controller must own it (rule 404.2).
pub(super) fn source_to_controller_graveyard(
    objects: &ir::ObjectFilter,
    from: Option<&ir::EventZone>,
    to: &ir::EventZone,
) -> bool {
    matches!(from, Some(ir::EventZone::Battlefield))
        && matches!(to, ir::EventZone::Graveyard)
        && own_source(objects)
}

/// "Is put into your graveyard from your library", from your hand or from
/// anywhere: a card
/// goes to the graveyard of its owner, who controls the ability in that
/// graveyard (rules 400.3 and 113.8).
pub(super) fn source_to_own_graveyard(
    objects: &ir::ObjectFilter,
    from: Option<&ir::EventZone>,
    to: &ir::EventZone,
) -> bool {
    matches!(
        from,
        None | Some(ir::EventZone::Hand | ir::EventZone::Library)
    ) && matches!(to, ir::EventZone::Graveyard)
        && own_source(objects)
}

/// The source's predecessor must have belonged to the controller's graveyard.
pub(super) fn source_from_controller_graveyard(
    objects: &ir::ObjectFilter,
    from: Option<&ir::EventZone>,
    to: &ir::EventZone,
) -> bool {
    matches!(from, Some(ir::EventZone::Graveyard))
        && matches!(to, ir::EventZone::Battlefield)
        && own_source(objects)
}

pub(in crate::oracle_node) fn is_source(objects: &ir::ObjectFilter) -> bool {
    matches!(named_object(objects), Some(ir::ObjectRef::Source))
}

pub(in crate::oracle_node) fn is_attached_host(objects: &ir::ObjectFilter) -> bool {
    matches!(named_object(objects), Some(ir::ObjectRef::AttachedTo(attachment))
        if matches!(attachment.as_ref(), ir::ObjectRef::Source))
}
