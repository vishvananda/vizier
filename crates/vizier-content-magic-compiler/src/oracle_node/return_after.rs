//! A temporary exile whose duration ends with an event.
//!
//! Rule 610.3: the exile and the return are one effect. The AST prints it as
//! a move and a return of what that move made. The engine keeps the exiled
//! card with the source's incarnation, and returns it when that incarnation
//! leaves (610.3c), or when an opponent becomes the monarch. If the source has
//! already left when this resolves, an exile that lasts while it remains does
//! not happen (610.3a and 610.3b).

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, IterationAuthority, LinkedExileProcedureKind, Operation, Register,
    ValueType,
};

use super::bindings::{Resolution, Scope, TargetGroup};
use super::context::{Lowered, Lowering, NodeCapability};
use super::{objects, operation};

#[path = "return_after_arrival.rs"]
mod arrival;
pub(super) use arrival::lower as arrival;

/// The event that ends a temporary exile.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Ends {
    SourceLeaves,
    OpponentBecomesMonarch,
}

/// The zone that the exiled objects leave, and so return to (610.3c).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    Battlefield,
    Hand,
    Graveyard,
}

fn ends(duration: &ir::Duration) -> Option<Ends> {
    if matches!(
        duration,
        ir::Duration::WhileOnBattlefield(ir::ObjectRef::Source)
    ) {
        return Some(Ends::SourceLeaves);
    }
    let ir::Duration::UntilEvent(event) = duration else {
        return None;
    };
    matches!(
        event.as_ref(),
        ir::EventSpec::Player {
            event: ir::PlayerEvent::BecomesMonarch,
            players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
            objects: None,
        }
    )
    .then_some(Ends::OpponentBecomesMonarch)
}

/// The objects of the temporary exile that starts `rest`, and what ends it.
/// The return must name exactly what this move put into exile.
pub(super) fn pair(rest: &[ir::Instruction]) -> Option<(&ir::ObjectSet, Ends)> {
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::Move {
                    objects,
                    destination:
                        ir::MovementDestination::Exile {
                            visibility: ir::ExileVisibility::FaceUp,
                            arrival,
                        },
                    qualifiers,
                },
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::ReturnAfter {
                    objects:
                        ir::ObjectSet::Transition {
                            result: moved,
                            phase: ir::ObjectPhase::After,
                        },
                    duration,
                },
            ..
        },
        ..,
    ] = rest
    else {
        return None;
    };
    (result.0 == moved.0
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && qualifiers.is_empty())
    .then_some(objects)
    .zip(ends(duration))
}

/// The engine plans the exile from the state before the ability's effects.
/// It is therefore the first change that the program makes. One announced
/// permanent that lasts while the source remains has its own procedure; every
/// other exile is a set of permanents, of hand cards or of graveyard cards.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    rest: &[ir::Instruction],
    objects: &ir::ObjectSet,
    ends: Ends,
) -> Lowered<()> {
    let mark = scope.emitter.mark();
    lower_exile(lowering, scope, rest, objects, ends)?;
    // A later instruction can count what this exiled (rule 608.2c).
    if let ir::Instruction::Effect { result, operation } = &rest[0] {
        super::performed::note(scope, result.0, operation, mark);
    }
    Ok(())
}

fn lower_exile(
    lowering: &mut Lowering,
    scope: &mut Scope,
    rest: &[ir::Instruction],
    objects: &ir::ObjectSet,
    ends: Ends,
) -> Lowered<()> {
    let instruction = &rest[0];
    let announced = matches!(
        objects,
        ir::ObjectSet::One(ir::ObjectRef::Target { slot, index })
            if scope
                .bindings
                .target(slot.0, *index)
                .is_some_and(|target| target.permanent)
    );
    let origin = origin(scope, objects);
    let exiles = match ends {
        Ends::SourceLeaves => origin.is_some(),
        // No card of a hand or of a graveyard waits for a monarch.
        Ends::OpponentBecomesMonarch => origin == Some(Origin::Battlefield),
    };
    if !exiles {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("temporary exile of objects that may not be permanents"),
        ));
    }
    if !matches!(
        scope.resolution,
        Resolution::Triggered | Resolution::Activated
    ) || scope.loop_player.is_some()
        || !scope.emitter.only_reads_or_chooses()
    {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("temporary exile planned after another change"),
        ));
    }
    if ends == Ends::SourceLeaves
        && let Some(group) = group(scope, objects)
    {
        each(scope, group);
        return Ok(());
    }
    if ends == Ends::OpponentBecomesMonarch || !announced {
        return set(lowering, scope, objects, ends);
    }
    let target = objects::lower_single_object(lowering, scope, objects)?;
    if let [ir::Instruction::Effect { result, .. }, _, later @ ..] = rest {
        super::play_grant::note_temporary_exile(scope, result.0, target, later);
    }
    exile(scope, target);
    scope.emitter.mark_straight_departure(target);
    Ok(())
}

/// Every object of a set, exiled by one procedure.
fn set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    ends: Ends,
) -> Lowered<()> {
    let (members, maximum) =
        if let Some((players, filter)) = super::object_domain::graveyard(objects) {
            let cards = objects::graveyard_cards(lowering, scope, players, filter)?;
            (cards, vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        } else {
            objects::lower_objects(lowering, scope, objects)?.into_set(scope)
        };
    scope.emitter.require(Capability::ZoneMoveProposal);
    let action = match ends {
        Ends::SourceLeaves => ActionKind::ManageLinkedExileSet,
        Ends::OpponentBecomesMonarch => ActionKind::ManageMonarchExile,
    };
    operation::apply(scope, action, vec![members], maximum);
    Ok(())
}

/// The one zone that holds every object that the set names: the battlefield,
/// a hand or a graveyard. A set that may hold other objects has none.
pub(super) fn origin(scope: &Scope, objects: &ir::ObjectSet) -> Option<Origin> {
    use ir::{EventZone, ObjectSet, ZoneScope};

    match objects {
        ObjectSet::Zone { scope: zones, .. } => {
            let zone = if let ZoneScope::Shared(zone) = zones {
                zone
            } else if let ZoneScope::Players { zone, .. } = zones {
                zone
            } else {
                return None;
            };
            if *zone == EventZone::Battlefield {
                Some(Origin::Battlefield)
            } else if *zone == EventZone::Hand {
                Some(Origin::Hand)
            } else if *zone == EventZone::Graveyard {
                Some(Origin::Graveyard)
            } else {
                None
            }
        }
        ObjectSet::Union(sets) => {
            let mut origins = sets.iter().map(|set| origin(scope, set));
            let first = origins.next()??;
            origins.all(|other| other == Some(first)).then_some(first)
        }
        ObjectSet::Difference { objects, .. } | ObjectSet::Matching { objects, .. } => {
            origin(scope, objects)
        }
        ObjectSet::Targets(slot) => {
            if scope
                .bindings
                .group(slot.0)
                .is_some_and(|group| group.permanent)
            {
                Some(Origin::Battlefield)
            } else {
                scope
                    .bindings
                    .graveyard_groups
                    .contains_key(&slot.0)
                    .then_some(Origin::Graveyard)
            }
        }
        ObjectSet::One(object) => {
            if permanent(scope, object) {
                Some(Origin::Battlefield)
            } else if let ir::ObjectRef::Target { slot, .. } = object {
                scope
                    .bindings
                    .graveyard_groups
                    .contains_key(&slot.0)
                    .then_some(Origin::Graveyard)
            } else {
                None
            }
        }
        // A choice, such as "any number of creatures" or a card of a hand.
        ObjectSet::Selected(result) => {
            if scope.chosen_results.contains(&result.0) {
                Some(Origin::Battlefield)
            } else {
                scope.selection_origins.get(&result.0).copied()
            }
        }
        ObjectSet::Observed(..)
        | ObjectSet::Damage(..)
        | ObjectSet::Take { .. }
        | ObjectSet::Transition { .. }
        | ObjectSet::TransitionWhere { .. }
        | ObjectSet::InZone { .. }
        | ObjectSet::Created(..)
        | ObjectSet::CostObjects { .. }
        | ObjectSet::DamageSources(..)
        | ObjectSet::Affected(..)
        | ObjectSet::EventGroup
        | ObjectSet::LibraryTops(..)
        | ObjectSet::Unselected(..)
        | ObjectSet::MovedBy { .. }
        | ObjectSet::Copies(..)
        | ObjectSet::Unpaid(..)
        | ObjectSet::Primitive { .. }
        | ObjectSet::Recorded(..)
        | ObjectSet::AnyZone(..)
        | ObjectSet::OutsideTheGame(..)
        | ObjectSet::Earlier { .. }
        | ObjectSet::Scoped
        | ObjectSet::OracleCopies { .. }
        | ObjectSet::SplicedOnto(..)
        | ObjectSet::TargetsOf(..)
        | ObjectSet::FromHistory { .. }
        | ObjectSet::Prepared(..)
        | ObjectSet::CreationLinkedCards(..)
        | ObjectSet::FromHistoryDestinations { .. }
        | ObjectSet::SacrificedAsEntered(..)
        | ObjectSet::FightParticipants(..)
        | ObjectSet::TargetsFor { .. }
        | ObjectSet::EventGroupDeparture
        | ObjectSet::ExileUntilMatches { .. }
        | ObjectSet::ChosenModeTargets
        | ObjectSet::EventDepartureAuras
        | ObjectSet::CounterRecipients(..)
        | ObjectSet::Blighted(..)
        | ObjectSet::ClashWinningCard
        | ObjectSet::OutsideGiftedCard
        | ObjectSet::PhysicalContacts { .. }
        | ObjectSet::EntryPhysicalContacts => None,
    }
}

/// An announced permanent, a creature of a block, or the creature that a
/// combat or damage event names.
fn permanent(scope: &Scope, object: &ir::ObjectRef) -> bool {
    use super::event_subject::Role;

    if let ir::ObjectRef::Target { slot, index } = object {
        return scope
            .bindings
            .target(slot.0, *index)
            .is_some_and(|target| target.permanent);
    }
    matches!(object, ir::ObjectRef::BlockPair(..))
        || (matches!(object, ir::ObjectRef::EventSubject)
            && matches!(
                scope.subject_role,
                Role::Attacker
                    | Role::AttachedAttacker
                    | Role::AttachedCombat
                    | Role::DamageDealer
                    | Role::AttachedCombatDealer
                    | Role::BlockingSource
            ))
}

/// A group of up to one announced permanent.
fn group(scope: &Scope, objects: &ir::ObjectSet) -> Option<TargetGroup> {
    let slot = if let ir::ObjectSet::Targets(slot) = objects {
        slot.0
    } else if let ir::ObjectSet::One(ir::ObjectRef::Target { slot, index: 0 }) = objects {
        slot.0
    } else {
        return None;
    };
    scope
        .bindings
        .group(slot)
        .filter(|group| group.permanent && group.maximum == 1)
}

fn each(scope: &mut Scope, group: TargetGroup) {
    let item = scope.emitter.register(ValueType::Target);
    scope.emitter.open_block();
    exile(scope, item);
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: group.targets,
        item,
        maximum: group.maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
}

fn exile(scope: &mut Scope, target: Register) {
    let mode = scope.emitter.constant(i64::from(
        LinkedExileProcedureKind::WhileSourceRemains.tag(),
    ));
    scope.emitter.require(Capability::ZoneMoveProposal);
    operation::apply(scope, ActionKind::ManageLinkedExile, vec![target, mode], 1);
}
