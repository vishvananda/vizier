//! The objects of a set that a creating program captured for its delayed
//! ability: those that are public as the ability is scheduled.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{AbilityDefId, EngineFault, ObjectReference, ProgramId, RulesQuery, TypedValue};
use crate::state::ZoneKind;
use vizier_content_magic::delayed_arrivals;
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

pub(super) fn retained(
    query: RulesQuery<'_>,
    program: ProgramId,
    linked: AbilityDefId,
    objects: &[ObjectReference],
) -> Result<Vec<TypedValue>, EngineFault> {
    let catalog = query.pack.catalog();
    let child = catalog
        .ability(linked)
        .ok_or(EngineFault::AbilityDefinition)?;
    if delayed_arrivals::producer(catalog, child) != Some(program) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    // A token that left the battlefield cannot return (CR 111.8), and a
    // replacement can send a card to a private zone, which the trigger can
    // neither show nor follow. Neither leaves an entry in the recipient root.
    let battlefield = query.location(ZoneKind::Battlefield, None);
    let exile = query.location(ZoneKind::Exile, None);
    filter_arrivals(objects, |id| {
        query
            .object(id)
            .map(|row| row.location == battlefield || row.location == exile && !row.is_token())
    })
}

fn filter_arrivals(
    objects: &[ObjectReference],
    mut kept: impl FnMut(vizier_core::ObjectId) -> Option<bool>,
) -> Result<Vec<TypedValue>, EngineFault> {
    if objects.len() > usize::from(MAXIMUM_BOUNDED_ITEMS) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    // Preserve receipt order. The hash table only checks membership.
    let mut seen = std::collections::HashSet::with_capacity(objects.len());
    let mut captured = Vec::with_capacity(objects.len());
    for object in objects {
        // An object that left before the schedule is not found later.
        let ObjectReference::Live(id) = object else {
            continue;
        };
        if !seen.insert(id) {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        if kept(*id).ok_or(EngineFault::InvalidResolutionEffect)? {
            captured.push(TypedValue::Object(object.clone()));
        }
    }
    Ok(captured)
}

/// A waiting registration has one additional player operand. The turn gate
/// consumes it before the end step and the trigger sees only the set.
pub(in crate::game) fn valid_turn_registration<O: Ord, C>(
    event_kind: crate::state::RuleTag,
    captured: &[TypedValue<O, C>],
) -> bool {
    if event_kind == super::turn_gate::PLAYER_TURN_WAITS {
        let [objects @ .., TypedValue::Player(_)] = captured else {
            return false;
        };
        valid(objects)
    } else {
        valid(captured)
    }
}

/// Later departures may have converted a captured reference to LKI.
/// The delayed payload intersects these exact references with exile.
pub(in crate::game) fn valid<O: Ord, C>(values: &[TypedValue<O, C>]) -> bool {
    let mut seen = std::collections::BTreeSet::new();
    values.len() <= usize::from(MAXIMUM_BOUNDED_ITEMS)
        && values.iter().all(|value| match value {
            TypedValue::Object(object) => seen.insert(object),
            TypedValue::AbilityDefinition(_)
            | TypedValue::BasicLandType(_)
            | TypedValue::Bool(_)
            | TypedValue::CardDefinition(_)
            | TypedValue::CardName(_)
            | TypedValue::Color(_)
            | TypedValue::Component(_)
            | TypedValue::Integer(_)
            | TypedValue::KeywordAbility(_)
            | TypedValue::Player(_)
            | TypedValue::CreatureType(_)
            | TypedValue::CardType(_)
            | TypedValue::Rule(_) => false,
        })
}

#[test]
fn exile_arrivals_keep_order_and_visit_redirects_only_once() {
    use vizier_core::ObjectId;
    for size in [50, 200, 800] {
        let objects = (0..size)
            .map(|index| ObjectReference::Live(ObjectId::from_parts(index, 1)))
            .collect::<Vec<_>>();
        let expected = objects
            .iter()
            .step_by(2)
            .cloned()
            .map(TypedValue::Object)
            .collect::<Vec<TypedValue>>();
        let mut visits = 0;
        let kept = filter_arrivals(&objects, |id| {
            assert_eq!(ObjectReference::Live(id), objects[visits]);
            visits += 1;
            Some(visits % 2 == 1)
        })
        .unwrap();
        assert_eq!(visits, objects.len());
        assert_eq!(kept, expected);
        assert!(valid(&kept));
    }
}

#[test]
fn exile_arrivals_reject_forged_references_and_allow_subsequent_departures() {
    use vizier_core::ObjectId;
    let first = ObjectReference::Live(ObjectId::from_parts(1, 1));
    let departed = ObjectReference::LastKnown(crate::state::LastKnownId::from_index(0));
    let duplicate = vec![first.clone(), first.clone()];
    assert!(filter_arrivals(&duplicate, |_| Some(true)).is_err());
    assert!(filter_arrivals(&[first], |_| None).is_err());
    assert!(
        filter_arrivals(std::slice::from_ref(&departed), |_| Some(true))
            .is_ok_and(|kept| kept.is_empty())
    );
    assert!(valid(&Vec::<TypedValue>::new()));
    let captures: Vec<TypedValue> = duplicate.into_iter().map(TypedValue::Object).collect();
    assert!(!valid(&captures));
    let lki: TypedValue = TypedValue::Object(departed);
    assert!(valid(&[lki]));
    let extra: TypedValue = TypedValue::Bool(false);
    assert!(!valid(&[extra]));
}

#[test]
fn only_a_waiting_group_accepts_a_trailing_turn_player() {
    let waiting = super::turn_gate::PLAYER_TURN_WAITS;
    let armed = super::NEXT_END_STEP_SCHEDULE;
    let player: TypedValue = TypedValue::Player(vizier_core::PlayerId(2));
    let object: TypedValue = TypedValue::Object(ObjectReference::Live(
        vizier_core::ObjectId::from_parts(0, 1),
    ));
    assert!(valid_turn_registration(
        waiting,
        std::slice::from_ref(&player)
    ));
    assert!(!valid_turn_registration(
        armed,
        std::slice::from_ref(&player)
    ));
    assert!(!valid_turn_registration(
        waiting,
        std::slice::from_ref(&object)
    ));
    assert!(valid_turn_registration(
        armed,
        std::slice::from_ref(&object)
    ));
    assert!(!valid_turn_registration(
        waiting,
        &[player.clone(), object.clone()]
    ));
    assert!(!valid_turn_registration(
        waiting,
        &[object.clone(), object, player]
    ));
}
