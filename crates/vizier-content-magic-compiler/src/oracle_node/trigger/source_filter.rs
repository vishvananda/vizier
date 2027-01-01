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
    if !matches!(from, Some(ir::EventZone::Graveyard)) {
        return false;
    }
    if matches!(to, ir::EventZone::Battlefield) {
        return own_source(objects);
    }
    // "From your graveyard" is a restriction on the old card. Preserve
    // every additional predicate, including a differently scoped graveyard.
    let mut named = 0;
    let filter = super::batch::owner_of_graveyard(objects, &mut named);
    named == 1 && own_source(&filter)
}

pub(in crate::oracle_node) fn is_source(objects: &ir::ObjectFilter) -> bool {
    matches!(named_object(objects), Some(ir::ObjectRef::Source))
}

pub(in crate::oracle_node) fn is_attached_host(objects: &ir::ObjectFilter) -> bool {
    matches!(named_object(objects), Some(ir::ObjectRef::AttachedTo(attachment))
        if matches!(attachment.as_ref(), ir::ObjectRef::Source))
}

#[test]
fn graveyard_departure_requires_the_source_and_its_own_zone() {
    use super::super::context::Lowering;
    use crate::{AbilityZone, TriggerObservationCondition, TriggerSubject};
    use ir::{EventZone, ObjectFilter, ObjectRef, PlayerRef, PlayerSet, ZoneScope};

    let event = |player, extra| {
        let mut filters = vec![
            ObjectFilter::InZone(ZoneScope::Players {
                players: PlayerSet::One(player),
                zone: EventZone::Graveyard,
            }),
            ObjectFilter::SameObject(ObjectRef::Source),
        ];
        if extra {
            filters.push(ObjectFilter::Tapped);
        }
        ir::EventSpec::ZoneChange {
            from: Some(EventZone::Graveyard),
            to: EventZone::Hand,
            objects: ObjectFilter::AllOf(filters),
        }
    };
    let lower = |event| {
        let mut lowering = Lowering::default();
        lowering.zones = Some(vec![AbilityZone::Graveyard]);
        super::lower_event(&mut lowering, &event)
    };
    let node = lower(event(PlayerRef::AbilityController, false)).unwrap();
    assert_eq!(node.spec.from_zone, Some(AbilityZone::Graveyard));
    assert_eq!(node.spec.to_zone, Some(AbilityZone::Hand));
    assert_eq!(node.spec.subject, TriggerSubject::Source);
    assert_eq!(
        node.spec.observation_condition,
        Some(TriggerObservationCondition::FromSourceControllersZone)
    );
    assert!(lower(event(PlayerRef::AbilityController, true)).is_err());
    assert!(lower(event(PlayerRef::Active, false)).is_err());
    let unscoped = event(PlayerRef::AbilityController, false);
    assert!(super::lower_event(&mut Lowering::default(), &unscoped).is_err());

    let rules = crate::default_ruleset().unwrap();
    let card = crate::compile_oracle_fixture(
        r#"{
            "oracle_id":"34242c44-a987-412c-9652-5242b9b5200c",
            "name":"Golgari Brownscale","layout":"normal","mana_cost":"{1}{G}{G}",
            "type_line":"Creature — Lizard","power":"2","toughness":"3",
            "oracle_text":"When this card is put into your hand from your graveyard, you gain 2 life.\nDredge 2 (If you would draw a card, you may mill two cards instead. If you do, return this card from your graveyard to your hand.)"
        }"#,
        &rules,
    )
    .unwrap();
    let mut compiled = crate::compile_catalog(
        &rules,
        vec![card],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    let ability = &mut compiled.catalog.abilities[0];
    assert_eq!(ability.active_zones.zones, [AbilityZone::Graveyard]);
    ability.active_zones.zones = vec![AbilityZone::Battlefield];
    assert_eq!(
        vizier_content_magic::validate_catalog(&compiled.catalog, &compiled.ruleset),
        Err(crate::ArtifactError::InvalidReference)
    );
}
