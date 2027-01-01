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

/// The creation gave this watcher only the tokens from its own proposal.
/// Retain their incarnation, independent of their current controller.
pub(super) fn created(
    query: RulesQuery<'_>,
    objects: &[ObjectReference],
    source: &ObjectReference,
) -> Result<Vec<TypedValue>, EngineFault> {
    let battlefield = query.location(ZoneKind::Battlefield, None);
    filter_arrivals(objects, |id| {
        let row = query.object(id)?;
        (row.is_token() && source != &ObjectReference::Live(id))
            .then_some(row.location == battlefield)
    })
}

/// Check the local bindings as well as the wire shape. A token may have
/// left the battlefield and become last known while the trigger waited.
pub(in crate::game) fn created_members(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    values: &[TypedValue],
) -> bool {
    let battlefield = query.location(ZoneKind::Battlefield, None);
    let Some(source) = query.reference_object(source) else {
        return false;
    };
    let mut seen = std::collections::HashSet::with_capacity(values.len());
    source.location == battlefield
        && values.iter().all(|value| {
            let TypedValue::Object(reference) = value else {
                return false;
            };
            query.reference_object(reference).is_some_and(|member| {
                member.location == battlefield
                    && member.is_token()
                    && member.id != source.id
                    && seen.insert(member.id)
            })
        })
}

/// An attack trigger can copy a whole set and hand that proposal's
/// receipt to a step trigger. A grant changes the source, never this link.
fn attack_copy_schedule(
    program: &vizier_rules::Program,
) -> Option<vizier_rules::ScheduleBoundaryKind> {
    use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};

    if program.kind != ProgramKind::TriggerResolution
        || !program
            .captures
            .iter()
            .any(|spec| spec.tag == vizier_rules::CREATED_OBJECTS_CAPTURE)
    {
        return None;
    }
    let attacking = program.operations.iter().find_map(|op| {
        if let Operation::ProposeEventWithResult {
            kind: ProposalKind::CreateTokenCopy,
            inputs,
            ..
        } = op
            && let [set, _, _, _, _, attack, ..] = inputs.as_slice()
            && set.value_type == ValueType::ObjectSet
        {
            return Some(*attack);
        }
        None
    })?;
    if !program.operations.contains(&Operation::ConstBool {
        out: attacking,
        value: true,
    }) || !crate::game::trigger_capture_schema::created_tokens::schedules_created_tokens(program)
    {
        return None;
    }
    delayed_arrivals::created_schedule(program).filter(|boundary| {
        matches!(
            boundary.step,
            vizier_rules::ScheduleStep::EndOfCombat | vizier_rules::ScheduleStep::End
        )
    })
}

/// Validate the same receipt while it waits and when it is on the stack.
/// Modification, controller and combat membership can all change in between.
/// Check the token substrate, not the creator of its copied values.
pub(in crate::game) fn attack_copy_members(
    query: RulesQuery<'_>,
    child: &vizier_content_magic::AbilityDefinition,
    source: &ObjectReference,
    members: &[TypedValue],
    registration: Option<&crate::state::EffectState>,
) -> bool {
    use vizier_content_magic::{AbilityLinkRole, TriggerStep};
    let catalog = query.pack.catalog();
    let parent = child
        .link
        .filter(|link| link.role == AbilityLinkRole::Pair)
        .and_then(|_| catalog.linked_ability_with_role(child.id, AbilityLinkRole::LinkedReference))
        .and_then(|id| catalog.ability(id))
        .and_then(|ability| ability.programs.resolution);
    let Some(boundary) = parent
        .and_then(|id| catalog.program(id))
        .and_then(attack_copy_schedule)
    else {
        return !registration.is_some_and(|effect| {
            catalog
                .program(effect.program)
                .and_then(attack_copy_schedule)
                .is_some()
        });
    };
    if let Some(effect) = registration {
        let crate::state::EffectKind::DelayedTrigger(delayed) = &effect.kind else {
            return false;
        };
        if Some(effect.program) != parent
            || effect.controller.is_none()
            || effect.duration != crate::state::Duration::Permanent
            || delayed.event_kind != super::schedule_event_kind(boundary)
            || delayed.source_policy != crate::state::SourceSnapshotPolicy::LastKnownAtTrigger
            || delayed.predicate.is_some()
            || delayed.cancellation_cost.is_some()
        {
            return false;
        }
    }
    child
        .trigger
        .as_ref()
        .is_some_and(|trigger| trigger.step == Some(TriggerStep::from(boundary.step)))
        && crate::game::trigger_capture_schema::created_tokens::valid(child, catalog, members)
        && created_members(query, source, members)
        && members.iter().all(|value| {
            let TypedValue::Object(reference) = value else {
                return false;
            };
            crate::game::object_provenance::created_by(query, reference, source) == Some(true)
        })
}

/// A delayed trigger awaiting source departure carries a live source last.
/// A step trigger instead keeps only the public creation receipt.
pub(in crate::game) fn valid_registration(
    query: RulesQuery<'_>,
    effect: &crate::state::EffectState,
) -> bool {
    use crate::state::{Duration, EffectKind, RulesSource};
    if !crate::game::damage_death_replacement::valid_exile_return(query, effect) {
        return false;
    }
    match &effect.kind {
        EffectKind::DelayedTrigger(delayed) => {
            let catalog = query.pack.catalog();
            if let Some(child) = catalog.ability(delayed.ability)
                && let RulesSource::Object(source) = &effect.source
            {
                if !attack_copy_members(query, child, source, &effect.captured, Some(effect)) {
                    return false;
                }
            } else if catalog
                .program(effect.program)
                .and_then(attack_copy_schedule)
                .is_some()
            {
                return false;
            }
        }
        EffectKind::Continuous(_)
        | EffectKind::Replacement(_)
        | EffectKind::Prevention(_)
        | EffectKind::Query(_)
        | EffectKind::Scheduled(_) => return true,
    }
    if !query
        .pack
        .catalog()
        .program(effect.program)
        .is_some_and(vizier_content_magic::created_departure::registers)
    {
        return true;
    }
    let RulesSource::Object(source @ ObjectReference::Live(_)) = &effect.source else {
        return false;
    };
    let Some((TypedValue::Object(watched), members)) = effect.captured.split_last() else {
        return false;
    };
    effect.controller.is_some()
        && effect.duration == Duration::Permanent
        && source == watched
        && created_members(query, source, members)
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
