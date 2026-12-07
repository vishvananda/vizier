//! Graveyard moves from an announced target or the captured zone-change successor.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};
use vizier_rules::RegionKind;

use crate::{
    AbilityZone, CounterKind, EffectPrimitive, EffectSpec, PermanentType, TargetSpecPredicate,
    ZoneChangeReasonFilter, ZoneMoveDestination, ZoneMovePlacement, compiler_triggers,
};

use super::{
    Lowered, animations, aura, first_target, is_source_entry, lone_target_slot, permanents,
    single_operation, target_move, unannounced, zone_triggers,
};

#[path = "compiler_oracle_grammar_aura_reincarnation.rs"]
mod reincarnation;

pub(super) fn combat_damage_mutate_return(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{EventZone, ObjectFilter, ObjectKind, PlayerRef, PlayerSet, ZoneScope};
    let ir::Operation::Move {
        objects,
        destination: ir::MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !super::damage::source_combat_player(event)
        || !first_target(objects)
        || !qualifiers.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    let target = super::single_target(announcement)?;
    let ObjectFilter::AllOf(filters) = &target.filter else {
        return None;
    };
    if !super::target_domain(target, &ObjectKind::Card, EventZone::Graveyard)
        || filters.len() != 3
        || !filters
            .iter()
            .any(|filter| matches!(filter, ObjectFilter::CardType(CardType::Creature)))
        || !filters.iter().any(|filter| {
            matches!(
                filter,
                ObjectFilter::HasKeywordFamily(ir::KeywordFamily::Mutate)
            )
        })
        || !filters.iter().any(|filter| {
            matches!(
                filter,
                ObjectFilter::InZone(ZoneScope::Players {
                    zone: EventZone::Graveyard,
                    players: PlayerSet::One(PlayerRef::AbilityController),
                })
            )
        })
    {
        return None;
    }
    compiler_triggers::combat_damage_mutate_return()
}

pub(super) fn attached_historic_draw(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Condition, EventSpec, Expr, ObjectEvent, ObjectFilter as Filter, ObjectRef, Operation,
        PlayerRef, PlayerSet,
    };
    use oracle_ir_grammar::model::mtg_types::{CardType, SubType, SuperType};
    let EventSpec::Object {
        event: ObjectEvent::LeavesBattlefield,
        objects: Filter::SameObject(attached),
    } = event
    else {
        return None;
    };
    let Condition::ObjectMatches {
        object: ObjectRef::EventSubject,
        filter: Filter::AnyOf(filters),
    } = condition
    else {
        return None;
    };
    if !attached_to_source(attached)
        || filters.len() != 3
        || !unannounced(announcement)
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Artifact)))
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::Supertype(SuperType::Legendary)))
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::Subtype(SubType::Saga)))
        || !matches!(
            single_operation(body)?,
            Operation::Draw {
                players: PlayerSet::One(PlayerRef::AbilityController),
                amount: Expr::Constant(2),
            }
        )
    {
        return None;
    }
    // The historic predicate reads the departed object's last known characteristics.
    Some(compiler_triggers::attached_zone_draw::historic_departure_draw())
}

pub(super) fn return_after_attached_land_leaves(
    event: &ir::EventSpec,
    body: &ir::Program,
    host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{Condition, EventSpec, EventZone, Instruction, ObjectFilter, PlayerRef, PlayerSet};
    let EventSpec::ZoneChange {
        from: Some(EventZone::Battlefield),
        to: EventZone::Graveyard,
        objects: ObjectFilter::SameObject(attached),
    } = event
    else {
        return None;
    };
    if !attached_to_source(attached) {
        return None;
    }
    let [
        Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object,
                    filter:
                        ObjectFilter::InZone(ir::ZoneScope::Players {
                            players: PlayerSet::One(PlayerRef::AbilityController),
                            zone: EventZone::Graveyard,
                        }),
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() || !aura_after_host(object) {
        return None;
    }
    let [
        Instruction::Optional {
            body,
            decider: PlayerRef::AbilityController,
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    let ir::Operation::Move {
        objects: ir::ObjectSet::One(object),
        destination: ir::MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = single_operation(body)?
    else {
        return None;
    };
    if !aura_after_host(object)
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !qualifiers.is_empty()
    {
        return None;
    }
    compiler_triggers::attached_zone_change_return::land_return(
        animations::basic_land_host(host?)?.to_owned(),
    )
}

pub(super) fn return_aura_after_attached_creature_leaves(
    event: &ir::EventSpec,
    body: &ir::Program,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{
        BattlefieldArrival, EntryController, EventSpec, MovementDestination, ObjectEvent,
        ObjectFilter, ObjectRef, ObjectSet, Operation, PlayerRef,
    };
    let EventSpec::Object {
        event: ObjectEvent::LeavesBattlefield,
        objects: ObjectFilter::SameObject(attached),
    } = event
    else {
        return None;
    };
    if !matches!(aura_host, Some(aura::Host::Creature)) || !attached_to_source(attached) {
        return None;
    }
    let Operation::Move {
        objects: ObjectSet::One(aura),
        destination:
            MovementDestination::Battlefield {
                controller: EntryController::Player(PlayerRef::ControllerOf(host)),
                arrival:
                    BattlefieldArrival {
                        controller: None,
                        counters,
                        states,
                        tapped: false,
                    },
            },
        qualifiers,
    } = single_operation(body)?
    else {
        return None;
    };
    (matches!(host.as_ref(), ObjectRef::EventSubject)
        && aura_after_host(aura)
        && counters.is_empty()
        && states.is_empty()
        && qualifiers.is_empty())
    .then(compiler_triggers::attached_controller_return::return_attached_creature)
}

#[test]
fn departure_return_requires_the_original_aura_and_event_controller() {
    use ir::{EventSpec, ObjectEvent, ObjectFilter, ObjectRef, PlayerRef};
    let event = EventSpec::Object {
        event: ObjectEvent::LeavesBattlefield,
        objects: ObjectFilter::SameObject(ObjectRef::AttachedTo(Box::new(ObjectRef::Source))),
    };
    let arrival = |aura| ObjectRef::AuraAfterEnchantedLeft {
        aura: Box::new(aura),
        host: Box::new(ObjectRef::EventSubject),
    };
    let lower = |object, controller| {
        let body = ir::Program {
            instructions: vec![ir::Instruction::Effect {
                result: ir::ResultId(u32::MAX),
                operation: ir::Operation::Move {
                    objects: ir::ObjectSet::One(object),
                    destination: ir::MovementDestination::Battlefield {
                        controller: ir::EntryController::Player(controller),
                        arrival: ir::BattlefieldArrival::default(),
                    },
                    qualifiers: Vec::new(),
                },
            }],
        };
        return_aura_after_attached_creature_leaves(&event, &body, Some(aura::Host::Creature))
    };
    let event_controller = || PlayerRef::ControllerOf(Box::new(ObjectRef::EventSubject));
    assert!(lower(arrival(ObjectRef::Source), event_controller()).is_some());
    assert!(lower(arrival(arrival(ObjectRef::Source)), event_controller()).is_none());
    assert!(lower(arrival(ObjectRef::Source), PlayerRef::AbilityController).is_none());
}

pub(super) fn return_after_attached_creature_dies(
    event: &ir::EventSpec,
    body: &ir::Program,
    host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{EventSpec, EventZone, ObjectFilter, ObjectSet, Operation};
    let EventSpec::ZoneChange {
        from: Some(EventZone::Battlefield),
        to: EventZone::Graveyard,
        objects: ObjectFilter::SameObject(attached),
    } = event
    else {
        return None;
    };
    if !host?.creature() || !attached_to_source(attached) {
        return None;
    }
    if matches!(host, Some(aura::Host::Creature))
        && let Some(lowered) = reincarnation::lower(body)
    {
        return Some(lowered);
    }
    if shared_type_return(body) {
        return Some(compiler_triggers::attached_creature_type_return::shared_type_return());
    }
    let Operation::Move {
        objects: ObjectSet::One(aura),
        destination: ir::MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = single_operation(body)?
    else {
        return None;
    };
    (aura_after_host(aura)
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && qualifiers.is_empty())
    .then(compiler_triggers::attached_zone_change_return::creature_return)
}

fn shared_type_return(body: &ir::Program) -> bool {
    use ir::ObjectFilter::{CardType as Type, Shares};

    use ir::{
        Condition, DistinctProperty, EntryController, EventZone, Instruction, ObjectFilter,
        ObjectRef, ObjectSet, Operation, PlayerRef::AbilityController, PlayerSet::One,
    };
    use oracle_ir_grammar::model::mtg_types::CardType;
    let [
        Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object: aura,
                    filter:
                        ObjectFilter::InZone(ir::ZoneScope::Players {
                            zone: EventZone::Graveyard,
                            players: One(AbilityController),
                        }),
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let [
        Instruction::Optional {
            decider: AbilityController,
            body,
        },
    ] = then.instructions.as_slice()
    else {
        return false;
    };
    let Some(Operation::Move {
        objects: ObjectSet::One(source),
        destination:
            ir::MovementDestination::Battlefield {
                controller: EntryController::Player(AbilityController),
                arrival,
            },
        qualifiers,
    }) = single_operation(body)
    else {
        return false;
    };
    let [ir::BattlefieldState::AttachedToChosen(ObjectFilter::AllOf(filters))] =
        arrival.states.as_slice()
    else {
        return false;
    };
    let same_type = |filter: &ObjectFilter| {
        matches!(
            filter,
            Shares {
                property: DistinctProperty::CreatureTypes,
                with: ObjectRef::EventSubject,
            }
        )
    };
    otherwise.instructions.is_empty()
        && aura_after_host(aura)
        && aura_after_host(source)
        && arrival.controller.is_none()
        && !arrival.tapped
        && arrival.counters.is_empty()
        && qualifiers.is_empty()
        && matches!(filters.as_slice(),
            [Type(CardType::Creature), sharing] | [sharing, Type(CardType::Creature)] if same_type(sharing))
}

pub(super) fn attached_horror_return(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
    host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{EventSpec, EventZone, ObjectFilter, ObjectRef, ObjectSet, Operation};
    use oracle_ir_grammar::model::mtg_types::SubType;
    let EventSpec::ZoneChange {
        from: Some(EventZone::Battlefield),
        to: EventZone::Graveyard,
        objects: ObjectFilter::SameObject(attached),
    } = event
    else {
        return None;
    };
    let Operation::Move {
        objects: ObjectSet::One(source),
        destination: ir::MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = single_operation(body)?
    else {
        return None;
    };
    (host?.creature()
        && unannounced(announcement)
        && attached_to_source(attached)
        && matches!(
            condition,
            ir::Condition::ObjectMatches {
                object: ObjectRef::EventSubject,
                filter: ObjectFilter::Subtype(SubType::Horror)
            }
        )
        && aura_after_host(source)
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && qualifiers.is_empty())
    .then(compiler_triggers::attached_horror_return::horror_return)
}

fn aura_after_host(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AuraAfterEnchantedLeft { aura, host }
        if matches!(aura.as_ref(), ir::ObjectRef::Source)
            && matches!(host.as_ref(), ir::ObjectRef::EventSubject))
}

pub(super) fn entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    if !is_source_entry(event) {
        return None;
    }
    let target = lone_target_slot(announcement)?;
    if let Some(lowered) = attachment_group(target, operation, aura_host) {
        return Some(lowered);
    }
    let ir::Operation::Move {
        objects,
        destination: ir::MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = operation
    else {
        return None;
    };
    if target.players.is_some()
        || !qualifiers.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    let filter = target_move::controller_graveyard_filter(target)?;
    let (target, syntax, mechanic) = match &target.count {
        ir::Count::Exactly(ir::Expr::Constant(1)) if first_target(objects) => (
            crate::ability_spec::one(spell_types(filter)?),
            "trigger.source_enters_return_spell_card",
            "zone.source_enters_return_spell_card",
        ),
        ir::Count::UpTo(ir::Expr::Constant(2))
            if matches!(objects, ir::ObjectSet::Targets(ir::TargetSlot(0)))
                && matches!(filter, ir::ObjectFilter::CardType(CardType::Creature)) =>
        {
            let mut group =
                crate::ability_spec::one(TargetSpecPredicate::SourceControllerZoneCards {
                    zone: AbilityZone::Graveyard,
                    card_types: vec![PermanentType::Creature],
                });
            group.minimum = 0;
            group.maximum = 2;
            (
                group,
                "trigger.source_enters_bounded_graveyard_return",
                "zone.move_two_targets_owner_hand",
            )
        }
        _ => return None,
    };
    Some((
        compiler_triggers::entry_spell_return::move_target_to_owner_hand(target),
        syntax,
        mechanic,
    ))
}

fn attachment_group(
    target: &ir::TargetSpec,
    operation: &ir::Operation,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    let ir::Operation::Move {
        objects: ir::ObjectSet::Targets(ir::TargetSlot(0)),
        destination:
            ir::MovementDestination::Battlefield {
                controller: ir::EntryController::Player(ir::PlayerRef::AbilityController),
                arrival,
            },
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !aura_host.is_some_and(aura::Host::creature)
        || target.players.is_some()
        || !matches!(target.count, ir::Count::AnyNumber)
        || !qualifiers.is_empty()
        || arrival.controller.is_some()
        || arrival.tapped
        || !arrival.counters.is_empty()
        || !matches!(arrival.states.as_slice(), [ir::BattlefieldState::AttachedTo(ir::ObjectRef::AttachedToCurrentOrLastKnown(source))]
            if matches!(source.as_ref(), ir::ObjectRef::Source))
        || !aura_equipment_union(target_move::controller_graveyard_filter(target)?)
    {
        return None;
    }
    Some(
        compiler_triggers::entry_aura_equipment_return::entry_return(
            TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype {
                zone: AbilityZone::Graveyard,
                subtypes: vec!["Aura".to_owned(), "Equipment".to_owned()],
            },
        ),
    )
}

pub(super) fn aura_equipment_union(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter::{AnyOf, Subtype};
    matches!(filter, AnyOf(types) if matches!(types.as_slice(),
        [Subtype(SubType::Aura), Subtype(SubType::Equipment)] | [Subtype(SubType::Equipment), Subtype(SubType::Aura)]))
}

pub(super) fn spell_types(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    let filters = match filter {
        ir::ObjectFilter::AnyOf(filters) => filters.as_slice(),
        filter => std::slice::from_ref(filter),
    };
    let mut card_types = filters
        .iter()
        .map(|filter| match filter {
            ir::ObjectFilter::CardType(CardType::Instant) => Some("Instant".to_owned()),
            ir::ObjectFilter::CardType(CardType::Sorcery) => Some("Sorcery".to_owned()),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    card_types.sort_unstable();
    card_types.dedup();
    (!card_types.is_empty()).then_some(TargetSpecPredicate::SourceControllerZoneCardTypes {
        zone: AbilityZone::Graveyard,
        card_types,
    })
}

pub(super) fn optional_bounded_return(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Comparison::LessOrEqual, Expr::Constant, ObjectFilter, Property::ManaValue};
    if !is_source_entry(event) {
        return None;
    }
    let target = super::single_target(announcement)?;
    if !super::target_domain(target, &ir::ObjectKind::Card, ir::EventZone::Graveyard) {
        return None;
    }
    let ir::Operation::Move {
        objects,
        destination: ir::MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = optional_move(body)?
    else {
        return None;
    };
    if !first_target(objects)
        || !qualifiers.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    let ObjectFilter::AllOf(filters) = &target.filter else {
        return None;
    };
    if filters.len() != 3 || !filters.iter().any(controller_graveyard) {
        return None;
    }
    let kind = filters.iter().find_map(target_move::type_filter)?;
    let bound = filters.iter().find_map(|filter| match filter {
        ObjectFilter::Property {
            property: ManaValue,
            test:
                ir::NumberTest::Compare {
                    comparison: LessOrEqual,
                    value: Constant(bound),
                },
        } => u32::try_from(*bound).ok(),
        _ => None,
    })?;
    compiler_triggers::source_entry_return::bounded_optional_return(kind, bound)
}

pub(super) fn spell_cast_return(ability: &ir::Ability) -> Option<Lowered> {
    use ir::{
        EventSpec, MovementDestination, ObjectFilter, ObjectRef, PlayerRef::AbilityController,
        PlayerSet::One,
    };
    let ir::Ability::Triggered {
        event:
            EventSpec::Spell {
                event: ir::SpellEvent::Cast,
                players: One(AbilityController),
                spells: ObjectFilter::SameObject(ObjectRef::Source),
            },
        announcement,
        body,
        intervening_if: None,
        limits: ir::TriggerLimits {
            total: None,
            per_turn: None,
        },
    } = ability
    else {
        return None;
    };
    let target = super::single_target(announcement)?;
    let ir::Operation::Move {
        objects,
        destination:
            MovementDestination::Battlefield {
                controller: ir::EntryController::Player(AbilityController),
                arrival,
            },
        qualifiers,
    } = optional_move(body)?
    else {
        return None;
    };
    if !first_target(objects)
        || !qualifiers.is_empty()
        || arrival.controller.is_some()
        || arrival.tapped
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    let ObjectFilter::AllOf(filters) = &target.filter else {
        return None;
    };
    if !super::target_domain(target, &ir::ObjectKind::Card, ir::EventZone::Graveyard)
        || filters.len() != 3
        || !filters.iter().any(controller_graveyard)
        || !filters
            .iter()
            .any(|filter| matches!(filter, ObjectFilter::CardType(CardType::Creature)))
    {
        return None;
    }
    let types = filters.iter().find_map(|filter| match filter {
        ObjectFilter::AnyOf(types) => Some(types.as_slice()),
        _ => None,
    })?;
    if types.len() < 2 {
        return None;
    }
    let types = types
        .iter()
        .map(|filter| match filter {
            ObjectFilter::Subtype(kind) => Some(super::tokens::creature_subtype(kind)?.to_owned()),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    compiler_triggers::source_entry_return::spell_return::optional_return(types)
}

pub(super) fn discard_draw(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        EventSpec, EventZone, Expr::Constant, Instruction, ObjectFilter, ObjectRef,
        PlayerRef::AbilityController, PlayerSet::One,
    };
    let EventSpec::ZoneChange {
        from: Some(EventZone::Graveyard),
        to: EventZone::Battlefield,
        objects: ObjectFilter::AllOf(filters),
    } = event
    else {
        return None;
    };
    if !super::unannounced(announcement)
        || filters.len() != 2
        || !filters
            .iter()
            .any(|filter| matches!(filter, ObjectFilter::SameObject(ObjectRef::Source)))
        || !filters
            .iter()
            .any(|filter| matches!(filter, ObjectFilter::OwnedBy(One(AbilityController))))
    {
        return None;
    }
    let [
        Instruction::Effect {
            result,
            operation:
                ir::Operation::PayCost {
                    player: AbilityController,
                    optional: true,
                    cost,
                },
        },
        Instruction::If {
            condition: ir::Condition::PaymentChosen(chosen),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if result.0 != chosen.0
        || !matches!(cost.parts.as_slice(), [ir::CostPart::DiscardHand])
        || !otherwise.instructions.is_empty()
    {
        return None;
    }
    let Some(ir::Operation::Draw {
        players: One(AbilityController),
        amount: Constant(count),
    }) = super::single_operation(then)
    else {
        return None;
    };
    compiler_triggers::source_entry_return::graveyard_discard_draw(*count)
}

fn controller_graveyard(filter: &ir::ObjectFilter) -> bool {
    matches!(
        filter,
        ir::ObjectFilter::InZone(ir::ZoneScope::Players {
            zone: ir::EventZone::Graveyard,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        })
    )
}

fn optional_move(body: &ir::Program) -> Option<&ir::Operation> {
    let [
        ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    super::single_operation(body)
}

pub(super) fn event_destination(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    source_type: Option<PermanentType>,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{EventSpec, EventZone, MovementDestination, ObjectFilter, PlayerRef, PlayerSet};
    let destination = move_event_destination(operation, &ir::EventZone::Graveyard)?;
    if let (
        EventSpec::ZoneChange {
            from: Some(EventZone::Battlefield),
            to: EventZone::Graveyard,
            objects: ObjectFilter::AllOf(filters),
        },
        MovementDestination::OwnersHand(arrival),
    ) = (event, destination)
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
    {
        let owned = |filter: &ObjectFilter| {
            matches!(
                filter,
                ObjectFilter::OwnedBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        };
        let kind = match filters.as_slice() {
            [first, second] if owned(first) => target_move::type_filter(second),
            [first, second] if owned(second) => target_move::type_filter(first),
            _ => None,
        };
        if let Some(kind) = kind {
            return Some(compiler_triggers::graveyard_return::owned_permanent_to_hand(kind));
        }
    }
    let subject = zone_triggers::death_subject(event)?;
    if matches!(subject, ir::ObjectRef::Source) {
        return source_return(destination, source_type, aura_host);
    }
    if !attached_to_source(subject) {
        return None;
    }
    attached_return(destination, aura_host?)
}

pub(super) fn move_event_destination<'a>(
    operation: &'a ir::Operation,
    moved_to: &ir::EventZone,
) -> Option<&'a ir::MovementDestination> {
    let ir::Operation::Move {
        objects: ir::ObjectSet::One(ir::ObjectRef::Query { objects, index: 0 }),
        destination,
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !qualifiers.is_empty()
        || !matches!(objects.as_ref(), ir::ObjectSet::InZone { objects, zone }
        if zone == moved_to && matches!(objects.as_ref(), ir::ObjectSet::One(ir::ObjectRef::EventDestination)))
    {
        return None;
    }
    Some(destination)
}

fn source_return(
    destination: &ir::MovementDestination,
    source_type: Option<PermanentType>,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    let (destination, syntax, mechanic) = match destination {
        ir::MovementDestination::OwnersHand(arrival)
            if aura_host.is_some() && arrival.counters.is_empty() && arrival.states.is_empty() =>
        {
            (
                ZoneMoveDestination::OwnerHand,
                "trigger.source_aura_graveyard_return",
                "zone.source_aura_graveyard_return",
            )
        }
        ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival,
        } if source_type == Some(PermanentType::Creature)
            && arrival.counters.is_empty()
            && arrival.states.is_empty() =>
        {
            (
                ZoneMoveDestination::SharedRegion {
                    region: RegionKind::Exile,
                    placement: ZoneMovePlacement::Top,
                },
                "trigger.source_dies_exile",
                "zone.source_death_exile",
            )
        }
        _ => return None,
    };
    Some((
        compiler_triggers::source_death_trigger_ast(EffectSpec::Primitive(
            EffectPrimitive::MoveResolutionObject {
                object: 0,
                destination,
                entry: None,
            },
        )),
        syntax,
        mechanic,
    ))
}

fn attached_to_source(reference: &ir::ObjectRef) -> bool {
    matches!(reference, ir::ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ir::ObjectRef::Source))
}

pub(in crate::compiler) fn combined_attached_return(
    first: &ir::Ability,
    second: Option<&ir::Ability>,
    aura_host: Option<aura::Host>,
    printed_clause: Option<&str>,
) -> Option<Lowered> {
    use ir::EventZone::{Exile, Graveyard};

    if matches!(aura_host?, aura::Host::Player) {
        return None;
    }
    // The source span proves that two matching semantic nodes share a printed
    // trigger. Independently printed triggers keep their individual programs.
    let (lead, _) = printed_clause?.split_once(", ")?;
    if !lead.starts_with("When enchanted ") || !lead.ends_with(" dies or is put into exile") {
        return None;
    }
    match (
        attached_return_branch(first)?,
        attached_return_branch(second?)?,
    ) {
        (Graveyard, Exile) | (Exile, Graveyard) => Some(
            compiler_triggers::attached_permanent_death_return::return_from_graveyard_or_exile(0),
        ),
        _ => None,
    }
}

fn attached_return_branch(mut ability: &ir::Ability) -> Option<&ir::EventZone> {
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    let ir::Ability::Triggered {
        event:
            ir::EventSpec::ZoneChange {
                from: Some(ir::EventZone::Battlefield),
                to,
                objects: ir::ObjectFilter::SameObject(object),
            },
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    if !attached_to_source(object) || !unannounced(announcement) {
        return None;
    }
    let ir::MovementDestination::Battlefield {
        controller: ir::EntryController::Player(ir::PlayerRef::AbilityController),
        arrival,
    } = move_event_destination(single_operation(body)?, to)?
    else {
        return None;
    };
    (arrival.controller.is_none()
        && !arrival.tapped
        && arrival.counters.is_empty()
        && arrival.states.is_empty())
    .then_some(to)
}

fn attached_return(destination: &ir::MovementDestination, host: aura::Host) -> Option<Lowered> {
    use crate::compiler_triggers::{
        attached_creature_death_return, attached_object_return::attached_zone_change_return,
    };
    use ir::MovementDestination::{Battlefield, OwnersHand};
    let (ast, syntax) = match (host, destination) {
        (host, OwnersHand(arrival)) if arrival.counters.is_empty() && arrival.states.is_empty() => {
            let (kind, syntax) = match host {
                aura::Host::Creature | aura::Host::ControlledCreature => (
                    PermanentType::Creature,
                    "trigger.attached_creature_returned_to_owner_hand",
                ),
                aura::Host::Land | aura::Host::ControlledLand | aura::Host::ControlledBasicLand => {
                    (
                        PermanentType::Land,
                        "trigger.attached_land_dies_returned_to_owner_hand",
                    )
                }
                aura::Host::Artifact | aura::Host::ControlledArtifact => (
                    PermanentType::Artifact,
                    "trigger.attached_artifact_put_into_graveyard_returned_to_owner_hand",
                ),
                _ => return None,
            };
            (
                attached_zone_change_return(
                    vec![kind],
                    ZoneChangeReasonFilter::Any,
                    ZoneMoveDestination::OwnerHand,
                ),
                syntax,
            )
        }
        (
            host,
            Battlefield {
                controller,
                arrival,
            },
        ) if host.creature()
            && arrival.controller.is_none()
            && !arrival.tapped
            && arrival.states.is_empty() =>
        {
            match (controller, arrival.counters.as_slice()) {
                (ir::EntryController::Owner, []) => (
                    attached_creature_death_return::trigger(
                        ZoneMoveDestination::OwnerRegion {
                            region: RegionKind::Battlefield,
                            placement: ZoneMovePlacement::Top,
                        },
                        None,
                    ),
                    "trigger.attached_creature_returned_to_owner_battlefield",
                ),
                (ir::EntryController::Player(ir::PlayerRef::AbilityController), []) => (
                    attached_zone_change_return(
                        vec![PermanentType::Creature],
                        ZoneChangeReasonFilter::Any,
                        ZoneMoveDestination::SourceControllerBattlefield,
                    ),
                    "trigger.attached_creature_dies_returned_under_source_control",
                ),
                (
                    ir::EntryController::Player(ir::PlayerRef::AbilityController),
                    [(kind, ir::Expr::Constant(1))],
                ) if permanents::counter(kind) == Some(CounterKind::PlusOnePlusOne) => (
                    attached_creature_death_return::trigger(
                        ZoneMoveDestination::SourceControllerBattlefield,
                        Some((CounterKind::PlusOnePlusOne, 1)),
                    ),
                    "trigger.attached_creature_returned_with_counter_under_source_control",
                ),
                _ => return None,
            }
        }
        _ => return None,
    };
    Some((ast, syntax, syntax))
}
