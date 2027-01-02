//! Owned capture layouts of query and scheduled effects, one entry per produced
//! kind and tag or operation. The recipient graph discloses only listed shapes.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::{
    CaptureLayout, CaptureSlot, RuleQueryEffect, RuleQueryKind, ScheduledEffect, TypedValue,
};

#[path = "effect_capture_layout_schedule.rs"]
mod scheduled;

pub(super) use scheduled::boundary as scheduled_public_capture_boundary;
pub(super) use scheduled::fired_boundary as scheduled_capture_boundary;

/// Returns every capture shape a producer creates for this query kind and tag.
///
/// Tag 49 is shared: Island Sanctuary's attack restriction names a player, and
/// the labeled defender partition lists object and label pairs. Their readers
/// ignore each other's shape.
pub(crate) fn query_layouts(query: &RuleQueryEffect) -> Option<&'static [CaptureLayout]> {
    use CaptureSlot::{
        AbilityDefinition, Bool, CardName, Color, Integer, LiveOperand, Object, Player, Recipient,
    };
    use RuleQueryKind::{Permission, Requirement, Restriction};
    if query.query == super::loss_replacement::NEXT_LOSS {
        return (query.kind == Requirement && query.predicate.is_none() && query.priority == 0)
            .then_some(&[CaptureLayout::Fixed(&[AbilityDefinition])]);
    }
    if query.query == super::graveyard_spell_permission::USED_GRAVEYARD_GRANT {
        return (query.kind == Restriction && query.predicate.is_none() && query.priority == 0)
            .then_some(&[CaptureLayout::Fixed(&[AbilityDefinition])]);
    }
    if [
        super::spell_change::AWAITED_SPELL_CHANGE,
        super::spell_change::BOUND_SPELL_CHANGE,
    ]
    .contains(&query.query)
    {
        let layout: &'static [CaptureLayout] =
            if query.query == super::spell_change::AWAITED_SPELL_CHANGE {
                &[
                    CaptureLayout::Fixed(&[Player, Integer]),
                    CaptureLayout::Fixed(&[Player, Integer, AbilityDefinition]),
                    CaptureLayout::Fixed(&[Player, Integer, Integer]),
                ]
            } else {
                &[
                    CaptureLayout::Fixed(&[Object, Integer]),
                    CaptureLayout::Fixed(&[Object, Integer, Integer]),
                    CaptureLayout::Fixed(&[Object, Integer, AbilityDefinition]),
                ]
            };
        return (query.kind == Permission && query.predicate.is_none() && query.priority == 0)
            .then_some(layout);
    }
    let partition = super::combat_partition::LABELED_DEFENDER_PARTITION;
    let sanctuary = super::skip_replacement::ISLAND_SANCTUARY_ATTACK_RESTRICTION;
    if [
        crate::state::ignored_restrictions::IGNORE_ATTACHED_RESTRICTIONS,
        super::airbend::AIRBEND_CAST,
        super::library_top_exile::PLAY_EXILED_CARD,
        super::play_grant::PLAY_GRANTED_CARD,
        super::play_grant_cost::GRANTED_COST,
        crate::state::REPLACEABLE_TOP_EXILE_GRANT,
        super::linked_exile_mana::CAST_PERMISSION,
        super::linked_exile_mana::PAYMENT_NOTE,
        super::plot::PLOT_CAST,
        super::gained_suspend::GAINED_SUSPEND,
        super::warp::WARP_PERMISSION,
        super::rule_query_effect::CAST_SPELLS_AS_THOUGH_FLASH,
    ]
    .contains(&query.query)
        && (query.predicate.is_some() || query.priority != 0)
    {
        return None;
    }
    Some(match (query.kind, query.query) {
        (Permission, crate::state::ignored_restrictions::IGNORE_ATTACHED_RESTRICTIONS) => {
            &[CaptureLayout::Fixed(&[AbilityDefinition])]
        }
        (Permission, tag)
            if tag == super::controlled_play::CONTROLLED_SPELL_RESOLUTION_AUTHORITY =>
        {
            &[CaptureLayout::Fixed(&[Player])]
        }
        (Permission, tag) if tag == super::life_paid_mana::LIFE_PAID_MANA_ACTION_RULE => {
            &[CaptureLayout::Fixed(&[Integer, Integer, Integer])]
        }
        (Permission, tag) if tag == super::prevention::PREVENTION_PAYMENT_ACTION_RULE => &[
            CaptureLayout::Fixed(&[Recipient, Integer, Integer]),
            CaptureLayout::Fixed(&[Recipient, Integer, Integer, Integer, Integer, Bool]),
        ],
        (Restriction, tag)
            if tag == super::hand_size::FORMAT_MAXIMUM_HAND_SIZE
                && query.predicate.is_none()
                && query.priority == 0 =>
        {
            &[CaptureLayout::Fixed(&[Integer])]
        }
        (Permission, tag) if tag == super::random_block_assignment::RANDOM_BLOCK_ASSIGNMENT => {
            &[CaptureLayout::Fixed(&[])]
        }
        (Permission, tag)
            if tag == super::mana_activation_triggers::CHOOSE_LAND_TAP_COLOR
                && query.predicate.is_none()
                && query.priority == 0 =>
        {
            &[CaptureLayout::Fixed(&[])]
        }
        (Permission, tag)
            if tag == super::mana_activation_triggers::MANA_PRODUCTION_MODIFICATION =>
        {
            &[CaptureLayout::Fixed(&[Integer, Integer, Integer])]
        }
        (Permission, tag)
            if tag == crate::state::CAPTURED_COLOR_PROTECTION
                && query.predicate.is_none()
                && query.priority == 0 =>
        {
            &[CaptureLayout::Fixed(&[Object, Integer])]
        }
        (Permission, tag) if tag == super::forced_blocking::UNLIMITED_BLOCK_CAPACITY => {
            &[CaptureLayout::Fixed(&[Object])]
        }
        (Permission, tag) if tag == super::companion::RULE => &[CaptureLayout::Fixed(&[
            crate::state::CaptureSlot::Component,
        ])],
        (Restriction, tag)
            if matches!(
                tag,
                super::rule_query_effect::PLAYER_LIFE_TOTAL_LOCKED
                    | super::rule_query_effect::PLAYER_PROTECTION_FROM_EVERYTHING
            ) && query.predicate.is_none()
                && query.priority == 0 =>
        {
            &[CaptureLayout::Fixed(&[Player])]
        }
        (Permission, tag)
            if tag == super::rule_query_effect::CONTROL_BLOCKERS
                || tag == super::rule_query_effect::CONTROL_OPPOSING_BLOCKERS =>
        {
            &[CaptureLayout::Fixed(&[Player])]
        }
        (Permission, tag) if tag == super::rule_query_effect::CAST_SPELLS_AS_THOUGH_FLASH => {
            &[CaptureLayout::Fixed(&[Player])]
        }
        (Permission, tag)
            if tag == super::library_top_exile::PLAY_EXILED_CARD
                || tag == crate::state::REPLACEABLE_TOP_EXILE_GRANT
                || tag == super::airbend::AIRBEND_CAST =>
        {
            &[CaptureLayout::Fixed(&[Object])]
        }
        (Permission, tag)
            if tag == super::plot::PLOT_CAST || tag == super::warp::WARP_PERMISSION =>
        {
            &[CaptureLayout::Fixed(&[Object, Integer])]
        }
        (Permission, tag) if tag == super::gained_suspend::GAINED_SUSPEND => {
            &[CaptureLayout::Fixed(&[Object, AbilityDefinition])]
        }
        (Permission, tag) if tag == super::play_grant::PLAY_GRANTED_CARD => &[
            CaptureLayout::Fixed(&[Object, Integer, Integer]),
            CaptureLayout::Fixed(&[Object, Integer, Integer, Integer]),
        ],
        (Permission, tag) if tag == super::play_grant_cost::GRANTED_COST => {
            &[CaptureLayout::Fixed(&[Object, Player, Integer])]
        }
        (Permission, tag) if tag == crate::state::imprint::LINKED_CARD => {
            &[CaptureLayout::Fixed(&[Object, Integer, Object])]
        }
        (Permission, tag)
            if tag == super::library_top_reorder::hideaway::HIDEAWAY
                && query.predicate.is_none()
                && query.priority == 0 =>
        {
            &[CaptureLayout::Fixed(&[Object, Integer])]
        }
        (Permission, tag) if tag == super::linked_exile_mana::CAST_PERMISSION => {
            &[CaptureLayout::Fixed(&[Bool, Object])]
        }
        (Permission, tag) if tag == super::linked_exile_mana::PAYMENT_NOTE => &[
            CaptureLayout::PrefixedPairs(&[Bool], [Integer, Integer]),
            CaptureLayout::PrefixedPairs(&[Bool, Object], [Integer, Integer]),
        ],
        (Requirement, tag)
            if tag == super::forced_blocking::BLOCK_EACH_ATTACKER_REQUIREMENT
                || tag == super::forced_blocking::BLOCKED_IF_ABLE_REQUIREMENT
                || tag == super::forced_blocking::ALL_ABLE_BLOCK_REQUIREMENT
                || tag == super::forced_blocking::BLOCK_IF_ABLE_REQUIREMENT
                || tag == super::unblockable::TIMED_BLOCK_REQUIREMENT =>
        {
            &[CaptureLayout::Fixed(&[Object])]
        }
        (Requirement, tag) if tag == super::attack_requirement::ATTACK_IF_ABLE => &[
            CaptureLayout::Fixed(&[Recipient]),
            CaptureLayout::Fixed(&[Object, Player]),
        ],
        (Requirement, tag) if tag == super::goad_requirement::GOAD => {
            &[CaptureLayout::Fixed(&[Object])]
        }
        // Global restrictions capture a player; targeted restrictions such as
        // Wall of Dust capture the creature that cannot attack.
        (Restriction, tag) if tag == super::rule_query_effect::CANT_ATTACK => {
            &[CaptureLayout::Fixed(&[Recipient])]
        }
        (Restriction, tag)
            if tag == super::spell_casting_prohibition::CANT_CAST_SPELLS
                && query.predicate.is_none()
                && query.priority == 0 =>
        {
            &[CaptureLayout::Fixed(&[])]
        }
        (Restriction, tag)
            if tag == super::player_rule_effect::PLAYER_STATIC_RULE
                && query.predicate.is_none()
                && query.priority == 0 =>
        {
            &[
                CaptureLayout::Fixed(&[Player]),
                CaptureLayout::Fixed(&[Player, CardName]),
                CaptureLayout::Fixed(&[Player, Color]),
                CaptureLayout::Fixed(&[Player, Bool]),
            ]
        }
        (Restriction, tag)
            if (tag == crate::state::DAMAGE_CANT_BE_PREVENTED
                || tag == crate::state::SOURCE_DAMAGE_CANT_BE_PREVENTED)
                && query.predicate.is_none()
                && query.priority == 0 =>
        {
            &[CaptureLayout::Fixed(&[])]
        }
        // The controller of the effect, then at most two players, objects or
        // numbers that the rule names.
        (Restriction, tag)
            if tag == super::live_rules::LIVE_RULE
                && query.predicate.is_none()
                && query.priority == 0 =>
        {
            &[
                CaptureLayout::Fixed(&[Player]),
                CaptureLayout::Fixed(&[Player, LiveOperand]),
                CaptureLayout::Fixed(&[Player, LiveOperand, LiveOperand]),
            ]
        }
        (Restriction, tag)
            if tag == super::rule_query_effect::CANT_BLOCK
                || tag == super::rule_query_effect::CANT_BLOCK_SOURCE
                || tag == super::detain::DETAIN
                || tag == super::unblockable::CANT_BE_BLOCKED
                || tag == super::unblockable::CANT_BE_BLOCKED_BY_WALLS
                || tag == super::unblockable::CANT_BE_BLOCKED_BY_DESCRIBED
                || tag == super::unblockable::TIMED_OBJECT_RULE
                || tag == super::unblockable::CAN_ATTACK_AS_THOUGH_NO_DEFENDER
                || tag == super::regeneration_prohibition::CANT_BE_REGENERATED
                || tag == super::regeneration_prohibition::CANT_BE_REGENERATED_BY_SOURCE
                || tag == super::rule_query_effect::CANT_PREVENT_OR_REDIRECT_DAMAGE_TO_OBJECT
                || tag == super::rule_query_effect::EXILE_DAMAGED_BY_SOURCE_INSTEAD_OF_DYING
                || tag == super::rule_query_effect::EXILE_DAMAGED_PERMANENTS_INSTEAD_OF_DYING
                || tag == super::rule_query_effect::ASSIGNS_NO_COMBAT_DAMAGE =>
        {
            &[CaptureLayout::Fixed(&[Object])]
        }
        (Restriction, tag)
            if tag == super::rule_query_effect::EXILE_CONTROLLED_UNTIL_END_STEP
                || tag == super::rule_query_effect::EXILE_DYING_CREATURES
                || tag == super::rule_query_effect::EXILE_DYING_OPPOSING_CREATURES
                || tag == super::rule_query_effect::EXILE_OWNED_CARDS_INSTEAD_OF_GRAVEYARD
                || tag == crate::state::PLANESWALK_BY_DIE_IS_CHAOS
                || tag == crate::state::BLANK_PLANAR_ROLLS_ARE_CHAOS =>
        {
            &[CaptureLayout::Fixed(&[Player])]
        }
        (Restriction, tag) if tag == partition && tag == sanctuary => &[
            CaptureLayout::Fixed(&[Player]),
            CaptureLayout::Pairs([Object, Bool]),
        ],
        (Restriction, tag) if tag == partition => &[CaptureLayout::Pairs([Object, Bool])],
        (Restriction, tag) if tag == sanctuary => &[CaptureLayout::Fixed(&[Player])],
        (Permission | Requirement | Restriction, _) => return None,
    })
}

/// Whether the captures match one listed layout for this query.
pub(crate) fn query_captures_match<O, C>(
    query: &RuleQueryEffect,
    captured: &[TypedValue<O, C>],
) -> bool {
    query_layouts(query)
        .is_some_and(|layouts| layouts.iter().any(|layout| layout.matches(captured)))
        && match query.query {
            crate::state::CAPTURED_COLOR_PROTECTION => {
                matches!(captured, [TypedValue::Object(_), TypedValue::Integer(colors)] if (1..=31).contains(&colors.get()))
            }
            super::hand_size::FORMAT_MAXIMUM_HAND_SIZE => {
                matches!(captured, [TypedValue::Integer(size)] if u16::try_from(size.get()).is_ok())
            }
            super::linked_exile_mana::PAYMENT_NOTE => {
                super::linked_exile_mana::note_captures_match(captured)
            }
            super::linked_exile_mana::CAST_PERMISSION => {
                matches!(captured, [TypedValue::Bool(true), TypedValue::Object(_)])
            }
            _ => true,
        }
}

/// A linked return cannot acquire a trigger from another producer through a
/// recipient graph. Other operations retain their existing layout checks.
pub(crate) fn linked_set_producer_matches<O, C, E>(
    catalog: &vizier_content_magic::DefinitionCatalog,
    program: vizier_content_magic::ProgramId,
    scheduled: &ScheduledEffect<O, E>,
    captured: &[TypedValue<O, C>],
) -> bool {
    use super::linked_exile::{OBSERVED_SET, RELEASED_SET, REPLACEABLE_SET, SET_EXILE_RULE};
    use vizier_rules::LinkedExileSetFollowup as Followup;

    let followup = if scheduled.operation == OBSERVED_SET {
        let [TypedValue::Object(_), TypedValue::AbilityDefinition(child)] = captured else {
            return false;
        };
        let Some(parent) = catalog.linked_ability_with_role(
            *child,
            vizier_content_magic::AbilityLinkRole::LinkedReference,
        ) else {
            return false;
        };
        if super::reflexive_creation::companion(catalog, parent) != Some(*child)
            || catalog.ability(parent).and_then(|a| a.programs.resolution) != Some(program)
        {
            return false;
        }
        Followup::ObserveControlledEntry
    } else if matches!(scheduled.operation, REPLACEABLE_SET | RELEASED_SET) {
        Followup::ReturnPrevious
    } else {
        return true;
    };
    scheduled.event_kind == SET_EXILE_RULE
        && !scheduled.tracked.is_empty()
        && catalog.program(program).is_some_and(|producer| {
            vizier_rules::inspect_invocations(producer)
                .actions
                .iter()
                .any(|action| {
                    action.kind == vizier_rules::ActionKind::ManageLinkedExileSet
                        && action.integer_inputs.as_slice()
                            == [None, Some(i64::from(followup.tag()))]
                })
        })
}

/// Returns the capture shape of a scheduled operation. Tracked objects are a
/// separate field mapped through the object closure.
pub(crate) fn scheduled_layout<O, E>(scheduled: &ScheduledEffect<O, E>) -> Option<CaptureLayout> {
    use CaptureSlot::{AbilityDefinition, Bool, Object};
    let operation = (scheduled.operation, scheduled.event_kind);
    if operation == (super::haunt::OPERATION, super::haunt::RULE) {
        return Some(CaptureLayout::Fixed(&[]));
    }
    if operation
        == (
            super::linked_exile::OBSERVED_SET,
            super::linked_exile::SET_EXILE_RULE,
        )
    {
        return Some(CaptureLayout::Fixed(&[Object, AbilityDefinition]));
    }
    if operation == (super::champion::OPERATION, super::champion::RULE) {
        return Some(CaptureLayout::Fixed(&[AbilityDefinition]));
    }
    if operation
        == (
            super::linked_exile::LINKED_EXILE_RETURN_OPERATION,
            super::linked_exile::LINKED_EXILE_RULE,
        )
        || operation
            == (
                super::linked_exile::TARGET_EXILE_RETURN_OPERATION,
                super::linked_exile::TARGET_EXILE_RULE,
            )
        || operation
            == (
                super::linked_exile::REPLACEABLE_SET,
                super::linked_exile::SET_EXILE_RULE,
            )
        || operation
            == (
                super::linked_exile::RELEASED_SET,
                super::linked_exile::SET_EXILE_RULE,
            )
        || operation
            == (
                super::linked_exile::SET_EXILE_RETURN_OPERATION,
                super::linked_exile::SET_EXILE_RULE,
            )
        || operation
            == (
                super::linked_exile::HAND_EXILE_RETURN_OPERATION,
                super::linked_exile::SET_EXILE_RULE,
            )
        || operation
            == (
                super::linked_exile::GRAVEYARD_EXILE_RETURN_OPERATION,
                super::linked_exile::SET_EXILE_RULE,
            )
        || operation
            == (
                super::linked_exile::MONARCH_EXILE_RETURN_OPERATION,
                super::linked_exile::SET_EXILE_RULE,
            )
        || operation
            == (
                super::linked_exile::RETAINED_EXILE_OPERATION,
                super::linked_exile::RETAINED_EXILE_RULE,
            )
        || operation
            == (
                super::linked_exile::delayed::OPERATION,
                super::linked_exile::delayed::RULE,
            )
    {
        // The primary exiled card's retained information.
        Some(CaptureLayout::Fixed(&[Object]))
    } else if operation
        == (
            super::phasing::SOURCE_BOUND_PHASING_OPERATION,
            super::phasing::PHASING_RULE,
        )
    {
        // Whether the group phases in tapped.
        Some(CaptureLayout::Fixed(&[Bool]))
    } else if operation
        == (
            super::damage_history::DAMAGE_HISTORY_OPERATION,
            super::damage_history::DAMAGE_HISTORY_RULE,
        )
    {
        Some(CaptureLayout::Fixed(&[]))
    } else if operation
        == (
            super::marked_land::MARKED_LAND_OPERATION,
            super::marked_land::MARKED_LAND_EVENT,
        )
    {
        Some(CaptureLayout::Fixed(&[CaptureSlot::Integer]))
    } else {
        None
    }
}

/// Delayed-trigger captures are the scheduling program's values in tag order,
/// and the tags are not retained. An integer's meaning generally cannot be
/// recovered, so only object and player captures are disclosed. An event kind
/// with a fixed layout is one exception: a prevention shield's counter rider
/// holds its recipient and the damage its shield has prevented. A fully decoded
/// public target-power producer also explains its nonnegative power and zero.
/// A linear pinned scheduling producer can additionally explain exact literal
/// captures in tag order. A separately decoded basic-land-type choice explains
/// that exact enum; other queried or chosen scalars do not receive that grant.
pub(crate) fn delayed_trigger_captures_disclosable<O: Ord, C>(
    catalog: &vizier_content_magic::DefinitionCatalog,
    program: vizier_content_magic::ProgramId,
    event_kind: crate::state::RuleTag,
    captured: &[TypedValue<O, C>],
) -> bool {
    if catalog
        .program(program)
        .is_some_and(vizier_content_magic::damage_history_return::is_return_program)
    {
        return event_kind == super::schedule::CATALOG_CONTROLLER_CHANGE_SCHEDULE
            && super::trigger_capture_schema::delayed_observer::arrival_captures(captured);
    }
    if catalog
        .program(program)
        .and_then(vizier_content_magic::aura_reanimation::enters_tapped)
        .is_some()
    {
        return event_kind == super::schedule::CATALOG_EVENT_SCHEDULE
            && match captured {
                [TypedValue::Object(_)] => true,
                [TypedValue::Object(arrival), TypedValue::Object(aura)] => arrival != aura,
                _ => false,
            };
    }
    if catalog
        .program(program)
        .and_then(|program| scheduled::boundary(program, captured))
        .is_some_and(|boundary| super::schedule::turn_gate::has_kind(boundary, event_kind))
    {
        return true;
    }
    if matches!(captured,
        [TypedValue::Object(_), TypedValue::Integer(power), TypedValue::Integer(zero)]
            if power.get() >= 0 && zero.get() == 0)
        && catalog
            .program(program)
            .and_then(vizier_content_magic::scheduled_target_power_boundary)
            .is_some_and(|boundary| super::schedule::turn_gate::has_kind(boundary, event_kind))
    {
        return true;
    }
    if event_kind == super::paradigm::PARADIGM_SCHEDULE || event_kind == super::epic::EPIC_SCHEDULE
    {
        return matches!(captured, [TypedValue::Object(_)]);
    }
    if event_kind == super::marked_land::COUNTER_CLEANUP_UPKEEP {
        return matches!(captured.split_first(),
            Some((TypedValue::Integer(counter), objects))
                if vizier_content_magic::CounterKind::from_runtime_tag(counter.get()).is_some()
                    && objects.iter().all(|value| matches!(value, TypedValue::Object(_))));
    }
    if event_kind == super::prevention::COUNTER_RIDER_SCHEDULE {
        // This native tag is also used by catalog spell-cast registrations.
        // An empty capture list is explained only by that exact producer.
        if captured.is_empty()
            && catalog
                .program(program)
                .and_then(vizier_content_magic::scheduled_spell_cast_duration)
                .is_some()
        {
            return true;
        }
        return catalog.program(program).is_some_and(|program| {
            super::trigger_capture_schema::registered::step::counter_rider(program, captured)
        });
    }
    captured
        .iter()
        .all(|value| matches!(value, TypedValue::Object(_) | TypedValue::Player(_)))
}

/// A public movement total has no object identity to disclose. Both the
/// waiting effect and the trigger on the stack use the same numeric domain.
pub(super) fn hand_count<O, C>(values: &[TypedValue<O, C>]) -> bool {
    let [value] = values else {
        return false;
    };
    match value {
        TypedValue::Integer(count) => {
            (0..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(&count.get())
        }
        TypedValue::Object(_)
        | TypedValue::Player(_)
        | TypedValue::AbilityDefinition(_)
        | TypedValue::BasicLandType(_)
        | TypedValue::Bool(_)
        | TypedValue::CardDefinition(_)
        | TypedValue::CardName(_)
        | TypedValue::Color(_)
        | TypedValue::Component(_)
        | TypedValue::KeywordAbility(_)
        | TypedValue::CreatureType(_)
        | TypedValue::CardType(_)
        | TypedValue::Rule(_) => false,
    }
}

pub(crate) fn delayed_registration_disclosable<O: Ord, C>(
    catalog: &vizier_content_magic::DefinitionCatalog,
    program: vizier_content_magic::ProgramId,
    trigger: &crate::state::DelayedTriggerEffect,
    captured: &[TypedValue<O, C>],
) -> bool {
    if let Some(valid) =
        super::schedule::predecessor::registration_layout(catalog, program, trigger, captured)
    {
        return valid;
    }
    if let Some(child) = catalog.ability(trigger.ability)
        && vizier_content_magic::scheduled_count::producer(catalog, child, None).is_some()
    {
        return vizier_content_magic::scheduled_count::producer(catalog, child, Some(program))
            .is_some_and(|boundary| {
                super::schedule::turn_gate::has_kind(boundary, trigger.event_kind)
            })
            && trigger.source_policy == crate::state::SourceSnapshotPolicy::LastKnownAtTrigger
            && trigger.cancellation_cost.is_none()
            && trigger.predicate.is_none()
            && hand_count(captured);
    }
    if let Some(schema) = catalog
        .ability(trigger.ability)
        .and_then(|child| super::schedule::step_links::schema(catalog, child))
    {
        return schema.program == program
            && super::schedule::turn_gate::has_kind(schema.boundary, trigger.event_kind)
            && trigger.source_policy == crate::state::SourceSnapshotPolicy::LastKnownAtTrigger
            && trigger.cancellation_cost.is_none()
            && trigger.predicate.is_none()
            && schema.valid(captured);
    }
    if catalog
        .ability(trigger.ability)
        .is_some_and(|ability| super::rebound::is_ability_for_catalog(catalog, ability))
    {
        return trigger.event_kind
            == super::schedule::schedule_event_kind(
                vizier_rules::ScheduleBoundaryKind::controller(vizier_rules::ScheduleStep::Upkeep),
            )
            && trigger.source_policy == crate::state::SourceSnapshotPolicy::LastKnownAtTrigger
            && trigger.predicate.is_none()
            && trigger.cancellation_cost.is_none()
            && matches!(captured, [TypedValue::Object(_)]);
    }
    let creation = catalog
        .ability(trigger.ability)
        .and_then(|child| vizier_content_magic::created_departure::producer(catalog, child));
    if creation.is_some()
        || catalog
            .program(program)
            .is_some_and(vizier_content_magic::created_departure::registers)
    {
        // The watched source occupies a separate slot after the receipt,
        // including for an empty receipt or a full-sized creation.
        let Some((TypedValue::Object(source), objects)) = captured.split_last() else {
            return false;
        };
        return creation == Some(program)
            && trigger.event_kind == super::schedule::CATALOG_EVENT_SCHEDULE
            && trigger.source_policy == crate::state::SourceSnapshotPolicy::LastKnownAtTrigger
            && trigger.predicate.is_none()
            && trigger.cancellation_cost.is_none()
            && super::schedule::arrivals::valid(objects)
            && !objects
                .iter()
                .any(|value| matches!(value, TypedValue::Object(member) if member == source));
    }
    if let Some(boundary) = catalog
        .program(program)
        .and_then(vizier_content_magic::delayed_arrivals::schedule)
    {
        return super::schedule::turn_gate::has_kind(boundary, trigger.event_kind)
            && trigger.source_policy == crate::state::SourceSnapshotPolicy::LastKnownAtTrigger
            && trigger.predicate.is_none()
            && trigger.cancellation_cost.is_none()
            && catalog.ability(trigger.ability).and_then(|child| {
                vizier_content_magic::delayed_arrivals::producer(catalog, child)
            }) == Some(program)
            && super::schedule::arrivals::valid_turn_registration(trigger.event_kind, captured);
    }
    // A waiting player is never admitted by the reference-only fallback.
    if trigger.event_kind == super::schedule::turn_gate::PLAYER_TURN_WAITS {
        return false;
    }
    if trigger.event_kind == super::schedule::GRANT_USE_SCHEDULE {
        // The card that the grant names, and the player that it permits.
        return matches!(captured, [TypedValue::Object(_), TypedValue::Player(_)])
            && trigger.source_policy == crate::state::SourceSnapshotPolicy::LastKnownAtTrigger
            && trigger.predicate.is_none()
            && trigger.cancellation_cost.is_none();
    }
    if let Some(payload) = catalog.ability(trigger.ability)
        && let Some(event_kind) = super::schedule::created_watch_kind(payload)
    {
        // A reveal from the opening hand creates the watcher, with the
        // opponent that it watches if each opponent has their own.
        let each_opponent = catalog
            .program(program)
            .and_then(vizier_content_magic::opening_reveal);
        // The one value is the object that a watcher of one object records.
        // A watcher whose body names a permanent of its creator keeps that
        // permanent, with its marker, after its other values.
        let names_a_permanent = payload
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|body| {
                vizier_content_magic::event_parameter(body, vizier_content_magic::EventRole::Object)
                    .is_some()
            });
        let kept = super::created_watchers::kept_values(captured).len();
        let own = &captured[..captured.len() - if names_a_permanent { kept } else { 0 }];
        return match each_opponent {
            Some(true) => matches!(own, [TypedValue::Player(_)]),
            Some(false) => own.is_empty(),
            // Or the number that its body reads.
            None => {
                matches!(own, [] | [TypedValue::Object(_)])
                    // The player whose casts it watches.
                    || matches!(own, [TypedValue::Player(_)])
                        && payload.trigger.as_ref().is_some_and(|trigger| {
                            trigger.event == vizier_content_magic::TriggerEventKind::SpellCast
                        })
                    || matches!(own, [TypedValue::Integer(_)])
                        && super::schedule::reads_number(catalog, payload.id)
            }
        } && trigger.event_kind == event_kind
            && trigger.source_policy == crate::state::SourceSnapshotPolicy::LastKnownAtTrigger
            && trigger.predicate.is_none()
            && trigger.cancellation_cost.is_none()
            && catalog
                .linked_ability_with_role(
                    payload.id,
                    vizier_content_magic::AbilityLinkRole::LinkedReference,
                )
                .and_then(|id| catalog.ability(id))
                .is_some_and(|producer| {
                    // A mode of a modal ability runs its own program.
                    producer.programs.resolution == Some(program)
                        || each_opponent.is_some() && producer.primary_program() == Some(program)
                        || producer.mode_choice.as_ref().is_some_and(|choice| {
                            choice.modes.iter().any(|mode| mode.program == program)
                        })
                });
    }
    if let Some(payload) = catalog.ability(trigger.ability)
        && vizier_content_magic::next_spell_copy::is_payload(catalog, payload)
    {
        return captured.is_empty()
            && trigger.event_kind == super::schedule::CATALOG_SPELL_CAST_SCHEDULE
            && trigger.source_policy == crate::state::SourceSnapshotPolicy::LastKnownAtTrigger
            && trigger.predicate.is_none()
            && trigger.cancellation_cost.is_none()
            && vizier_content_magic::next_spell_copy::paired_producer(catalog, payload)
                .is_some_and(|producer| producer.programs.resolution == Some(program));
    }
    if let Some(ability) = catalog.ability(trigger.ability)
        && let Some((producer, boundary, cost)) =
            super::trigger_capture_schema::registered::cancellable_schedule_for(ability, catalog)
    {
        return program == producer
            && super::schedule::turn_gate::has_kind(boundary, trigger.event_kind)
            && trigger
                .cancellation_cost
                .is_some_and(|value| value.get() == i64::from(cost))
            && trigger.source_policy == crate::state::SourceSnapshotPolicy::LastKnownAtTrigger
            && trigger.predicate.is_none()
            && matches!(captured, [TypedValue::Player(_)]);
    }
    if trigger.cancellation_cost.is_some() {
        return false;
    }
    if let Some(producer) = catalog.program(program) {
        use vizier_content_magic::{AbilityLinkRole, combat_destruction_followup};
        if combat_destruction_followup::is_observation(producer) {
            let source = catalog
                .linked_ability_with_role(trigger.ability, AbilityLinkRole::LinkedReference)
                .and_then(|id| catalog.ability(id));
            return trigger.event_kind == super::schedule::UNTIL_END_OF_COMBAT_SCHEDULE
                && trigger.source_policy == crate::state::SourceSnapshotPolicy::LastKnownAtTrigger
                && trigger.predicate.is_none()
                && source.is_some_and(|source| {
                    source.programs.resolution == Some(program)
                        && catalog.linked_ability_pair(source.id) == Some(trigger.ability)
                        && combat_destruction_followup::is_observer(catalog, source)
                })
                && matches!(captured, [TypedValue::Object(other), TypedValue::Object(combatant)] if other != combatant);
        }
        if combat_destruction_followup::is_destruction(producer) {
            let pair = catalog
                .linked_ability_with_role(trigger.ability, AbilityLinkRole::Pair)
                .and_then(|id| catalog.ability(id));
            return trigger.event_kind == super::schedule::NEXT_END_STEP_SCHEDULE
                && trigger.source_policy == crate::state::SourceSnapshotPolicy::LastKnownAtTrigger
                && trigger.predicate.is_none()
                && pair.is_some_and(|pair| pair.programs.resolution == Some(program))
                && catalog.ability(trigger.ability).is_some_and(|ability| {
                    combat_destruction_followup::is_reward(catalog, ability)
                })
                && matches!(captured, [TypedValue::Object(_)]);
        }
    }
    if super::schedule::registered_turn::is_ability(catalog, trigger.ability) {
        return super::schedule::registered_turn::disclosable(catalog, program, trigger, captured);
    }
    if catalog
        .program(program)
        .is_some_and(vizier_content_magic::damage_history_return::is_return_program)
    {
        let source = catalog.linked_ability_with_role(
            trigger.ability,
            vizier_content_magic::AbilityLinkRole::LinkedReference,
        );
        if trigger.source_policy != crate::state::SourceSnapshotPolicy::LastKnownAtTrigger
            || trigger.predicate.is_some()
            || trigger.cancellation_cost.is_some()
            || !source.is_some_and(|source| {
                catalog
                    .ability(source)
                    .is_some_and(|source| source.programs.resolution == Some(program))
                    && vizier_content_magic::damage_history_return::linked_sacrifice(
                        catalog, source,
                    ) == Some(trigger.ability)
            })
        {
            return false;
        }
    }
    if (catalog
        .program(program)
        .and_then(vizier_content_magic::aura_reanimation::enters_tapped)
        .is_some()
        || vizier_content_magic::aura_reanimation::return_for_sacrifice(catalog, trigger.ability)
            .is_some())
        && !super::aura_reanimation::registration_matches(catalog, program, trigger)
    {
        return false;
    }
    // Waiting-turn tags must belong to the producer's own boundary. The
    // generic reference-only capture fallback cannot prove that pairing.
    if matches!(
        trigger.event_kind,
        super::schedule::turn_gate::THAT_TURN_WAITS | super::schedule::turn_gate::NEXT_TURN_WAITS
    ) {
        return waiting_turn_disclosable(catalog, program, trigger, captured);
    }
    delayed_trigger_captures_disclosable(catalog, program, trigger.event_kind, captured)
}

/// Whether a registration that waits for a turn names its producer's boundary.
fn waiting_turn_disclosable<O: Ord, C>(
    catalog: &vizier_content_magic::DefinitionCatalog,
    program: vizier_content_magic::ProgramId,
    trigger: &crate::state::DelayedTriggerEffect,
    captured: &[TypedValue<O, C>],
) -> bool {
    let producer = catalog.program(program);
    let boundary = producer.and_then(|producer| scheduled::retained_boundary(producer, captured));
    let created = producer
        .is_some_and(super::trigger_capture_schema::created_tokens::schedules_created_tokens)
        && catalog.ability(trigger.ability).is_some_and(|child| {
            super::trigger_capture_schema::created_tokens::valid(child, catalog, captured)
                && catalog
                    .linked_ability_with_role(
                        child.id,
                        vizier_content_magic::AbilityLinkRole::LinkedReference,
                    )
                    .and_then(|id| catalog.ability(id))
                    .is_some_and(|parent| {
                        parent.programs.resolution == Some(program)
                            || parent.mode_choice.as_ref().is_some_and(|choice| {
                                choice.modes.iter().any(|mode| mode.program == program)
                            })
                    })
        });
    let boundary = boundary.or_else(|| {
        created
            .then(|| producer.and_then(vizier_content_magic::delayed_arrivals::created_schedule))
            .flatten()
    });
    boundary
        .is_some_and(|boundary| super::schedule::turn_gate::has_kind(boundary, trigger.event_kind))
}

/// A watcher of its own source retains that source last. It must not
/// be possible to retie the departure to a different object in a graph root.
pub(in crate::game) fn registration_source_matches<O: PartialEq, C>(
    catalog: &vizier_content_magic::DefinitionCatalog,
    program: vizier_content_magic::ProgramId,
    trigger: &crate::state::DelayedTriggerEffect,
    source: Option<&O>,
    captured: &[TypedValue<O, C>],
) -> bool {
    if catalog
        .ability(trigger.ability)
        .is_some_and(|ability| super::rebound::is_ability_for_catalog(catalog, ability))
    {
        return matches!(captured, [TypedValue::Object(card)] if source == Some(card));
    }
    let watches_source = catalog.program(program).is_some_and(|producer| {
        vizier_content_magic::created_departure::registers(producer)
            || vizier_content_magic::aura_reanimation::enters_tapped(producer).is_some()
    });
    !watches_source
        || matches!(captured.last(), Some(TypedValue::Object(watched)) if source == Some(watched))
}

#[test]
fn land_tap_color_accepts_only_the_empty_permission_layout() {
    let mut query = RuleQueryEffect {
        kind: RuleQueryKind::Permission,
        query: super::mana_activation_triggers::CHOOSE_LAND_TAP_COLOR,
        priority: 0,
        predicate: None,
    };
    assert!(query_captures_match(&query, &[] as &[TypedValue]));
    let captured: [TypedValue; 1] = [TypedValue::Integer(1_i64.into())];
    assert!(!query_captures_match(&query, &captured));
    query.priority = 1;
    assert!(query_layouts(&query).is_none());
    query.priority = 0;
    query.kind = RuleQueryKind::Restriction;
    assert!(query_layouts(&query).is_none());
}

#[cfg(test)]
#[path = "effect_capture_layout_tests.rs"]
mod tests;

#[path = "effect_capture_layout_chosen_pump.rs"]
mod chosen_pump;
