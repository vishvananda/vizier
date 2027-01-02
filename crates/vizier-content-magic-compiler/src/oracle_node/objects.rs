//! Owners of `ir::ObjectRef`, `ir::ObjectSet` and `ir::Recipients`.

use oracle_ir_grammar::model::ir;

use vizier_rules::{
    Capability, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, ObjectNumber, ObjectPredicate,
    ObjectStateFact, Operation, QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

use super::bindings::{Extent, Scope};
use super::context::{Lowered, Lowering, NodeCapability, RiderTarget};
use super::{filter, movement, players};

/// Return the owner, zone and predicate for cards of individual players.
/// A shared region or a set of spells has no such per-player card domain.
pub(super) fn player_cards(
    set: &ir::ObjectSet,
) -> Option<(&ir::PlayerSet, &ir::EventZone, &ir::ObjectFilter)> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Players { players, zone },
        kind: ir::ObjectKind::Card,
        filter,
    } = set
    else {
        return None;
    };
    Some((players, zone, filter))
}

/// The destinations of this turn's damage-qualified death events.
pub(super) fn source_damage_death_destinations(objects: &ir::ObjectSet) -> bool {
    matches!(objects, ir::ObjectSet::FromHistoryDestinations {
        event, window: ir::HistoryWindow::ThisTurn,
    } if super::turn_history::source_damage_death(event))
}

/// The immediate graveyard destination of the event, as a singleton query.
pub(super) fn graveyard_event_destination(objects: &ir::ObjectSet) -> bool {
    matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Query { objects, index: 0 })
        if matches!(objects.as_ref(), ir::ObjectSet::InZone { objects, zone: ir::EventZone::Graveyard }
            if matches!(objects.as_ref(), ir::ObjectSet::One(ir::ObjectRef::EventDestination))))
}

/// A controlled, colored creature set accepted by the block scheduler.
pub(super) fn controlled_colored_creatures(
    objects: &ir::ObjectSet,
) -> Option<crate::ObjectSetSelector> {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    let mut creature = false;
    let mut controlled = false;
    let mut color = None;
    for filter in filters {
        if matches!(filter, ir::ObjectFilter::CardType(CardType::Creature)) && !creature {
            creature = true;
        } else if matches!(
            filter,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        ) && !controlled
        {
            controlled = true;
        } else if let ir::ObjectFilter::Color(value) = filter
            && color.is_none()
        {
            color = super::vocabulary::color(&mut super::context::Lowering::default(), value)
                .ok()
                .flatten();
            color?;
        } else {
            return None;
        }
    }
    let color = color?;
    (creature && controlled).then(|| {
        crate::compiler_object_set::creature_selector(
            Some(color),
            Some(crate::EffectRecipient::AbilityController),
        )
    })
}

/// A selection guaranteed to contain only battlefield creatures.
pub(super) fn battlefield_creatures(objects: &ir::ObjectSet) -> bool {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return false;
    };
    matches!(filter, ir::ObjectFilter::CardType(CardType::Creature))
        || matches!(filter, ir::ObjectFilter::AllOf(parts) if parts.iter().any(|part| matches!(part, ir::ObjectFilter::CardType(CardType::Creature))))
}

/// The result identifying creatures actually dealt damage in one proposal.
pub(super) fn damaged_creatures(objects: &ir::ObjectSet) -> Option<u32> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    let ([
        ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
        ir::ObjectFilter::DamagedBy(result),
    ]
    | [
        ir::ObjectFilter::DamagedBy(result),
        ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
    ]) = filters.as_slice()
    else {
        return None;
    };
    Some(result.0)
}

/// Operands of a simultaneous move of a target and its controller-owned,
/// colored Auras. The target relation is retained for the movement owner.
pub(super) struct TargetAndOwnedAuras<'a> {
    pub target: &'a ir::ObjectRef,
    pub colors: Vec<crate::ManaColor>,
}

pub(super) fn target_and_owned_auras(objects: &ir::ObjectSet) -> Option<TargetAndOwnedAuras<'_>> {
    use ir::ObjectFilter as F;
    use oracle_ir_grammar::model::mtg_types::SubType;
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: F::AnyOf(branches),
    } = objects
    else {
        return None;
    };
    let ([F::SameObject(target), F::AllOf(auras)] | [F::AllOf(auras), F::SameObject(target)]) =
        branches.as_slice()
    else {
        return None;
    };
    if !matches!(
        target,
        ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    ) || auras.len() != 4
    {
        return None;
    }
    let mut aura = false;
    let mut owner = false;
    let mut attached = false;
    let mut colors = None;
    for term in auras {
        if matches!(term, F::Subtype(SubType::Aura)) && !aura {
            aura = true;
        } else if matches!(
            term,
            F::OwnedBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        ) && !owner
        {
            owner = true;
        } else if matches!(term, F::AttachedTo(host) if matches!(host.as_ref(), F::SameObject(ir::ObjectRef::Target { slot: ir::TargetSlot(0), index: 0 })))
            && !attached
        {
            attached = true;
        } else if matches!(term, F::Color(_)) && colors.is_none() {
            colors = super::vocabulary::color_alternatives(std::slice::from_ref(term));
        } else if let F::AnyOf(choices) = term
            && colors.is_none()
        {
            colors = super::vocabulary::color_alternatives(choices)
                .filter(|values| values.len() == choices.len());
        } else {
            return None;
        }
    }
    if aura && owner && attached {
        Some(TargetAndOwnedAuras {
            target,
            colors: colors?,
        })
    } else {
        None
    }
}

/// A draw replacement can refer to the observed card or the same top card.
pub(super) fn draw_replacement_object(
    objects: &ir::ObjectSet,
) -> Option<super::bindings::DrawObject> {
    use super::bindings::{DrawObject, DrawPlayer};
    if let ir::ObjectSet::Observed(id) = objects {
        return Some(DrawObject::Observed(id.0));
    }
    let ir::ObjectSet::Take {
        objects,
        count: ir::Expr::Constant(1),
        from: ir::SequenceEnd::Top,
    } = objects
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(player),
                zone: ir::EventZone::Library,
            },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Any,
    } = objects.as_ref()
    else {
        return None;
    };
    let player = if matches!(player, ir::PlayerRef::AbilityController) {
        DrawPlayer::Controller
    } else if matches!(player, ir::PlayerRef::EventSubject) {
        DrawPlayer::EventSubject
    } else {
        return None;
    };
    Some(DrawObject::LibraryTop(player))
}

pub(super) fn observed_creature_cards(objects: &ir::ObjectSet) -> Option<u32> {
    observed_type(objects, |kind| {
        matches!(
            kind,
            oracle_ir_grammar::model::mtg_types::CardType::Creature
        )
    })
}

pub(super) fn observed_type(
    objects: &ir::ObjectSet,
    expected: impl FnOnce(&oracle_ir_grammar::model::mtg_types::CardType) -> bool,
) -> Option<u32> {
    let ir::ObjectSet::Matching {
        objects,
        filter: ir::ObjectFilter::CardType(kind),
    } = objects
    else {
        return None;
    };
    if !expected(kind) {
        return None;
    }
    if let ir::ObjectSet::Observed(id) = objects.as_ref() {
        Some(id.0)
    } else {
        None
    }
}

/// Whether this reference names the object currently attached to the source.
pub(super) fn is_attached_to_source(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ir::ObjectRef::Source))
}

/// The trigger binds one discard. A replacement may have sent the
/// card elsewhere, so a graveyard query must check the new incarnation
/// at resolution (rules 400.7 and 701.9c).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DiscardedCard {
    /// The original graveyard-only exile program requires this exact event.
    Unfiltered,
    /// The observer also tests the card or the cause of the discard.
    Qualified,
}

/// The implicit-source action can read this relation with source LKI, even
/// when the attachment has left before the ability resolves.
pub(super) struct SourceAttachment;

/// The source's host and every Aura attached to that same host.
pub(super) fn host_and_attached_auras(objects: &ir::ObjectSet) -> bool {
    use oracle_ir_grammar::model::mtg_types::SubType;
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AnyOf(members),
    } = objects
    else {
        return false;
    };
    let host = |filter: &ir::ObjectFilter| {
        matches!(filter,
        ir::ObjectFilter::SameObject(ir::ObjectRef::AttachedToCurrentOrLastKnown(source))
            if matches!(source.as_ref(), ir::ObjectRef::Source))
    };
    let attached = |filter: &ir::ObjectFilter| {
        matches!(filter,
        ir::ObjectFilter::AllOf(parts) if parts.len() == 2
            && parts.iter().any(|part| matches!(part, ir::ObjectFilter::Subtype(SubType::Aura)))
            && parts.iter().any(|part| matches!(part, ir::ObjectFilter::AttachedTo(inner) if host(inner))))
    };
    members.len() == 2 && members.iter().any(host) && members.iter().any(attached)
}

pub(super) fn source_attachment(objects: &ir::ObjectSet) -> Option<SourceAttachment> {
    if let ir::ObjectSet::One(ir::ObjectRef::AttachedToCurrentOrLastKnown(source)) = objects
        && matches!(source.as_ref(), ir::ObjectRef::Source)
    {
        Some(SourceAttachment)
    } else {
        None
    }
}

/// A source-relative link reads only its own recorded arrivals. Neither a
/// zone-wide scan nor the presence of an arbitrary card in exile suffices.
pub(super) fn cards_exiled_with_source(objects: &ir::ObjectSet) -> bool {
    matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::ExiledWith(ir::ObjectRef::Source),
        }
    )
}

/// A single mandatory battlefield target can supply a persistent link.
pub(super) fn sole_permanent(scope: &Scope, objects: &ir::ObjectSet) -> bool {
    matches!(
        objects,
        ir::ObjectSet::One(ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        })
    ) && scope.bindings.single_permanent_target()
}

impl DiscardedCard {
    pub(super) fn in_graveyard(objects: &ir::ObjectSet) -> bool {
        let ir::ObjectSet::One(ir::ObjectRef::Query { objects, index: 0 }) = objects else {
            return false;
        };
        matches!(objects.as_ref(), ir::ObjectSet::InZone {
            objects, zone: ir::EventZone::Graveyard,
        } if matches!(objects.as_ref(), ir::ObjectSet::One(ir::ObjectRef::Discarded)))
    }
}

/// A source-specific targeting event binds its subject to this permanent.
/// Callers that require control must still request a controlled source.
pub(super) fn is_source(scope: &Scope, object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::Source)
        || (matches!(object, ir::ObjectRef::EventSubject)
            && (scope.subject_role.identifies_source() || scope.scheduled_source_subject))
        || (matches!(object, ir::ObjectRef::Damage(ir::DamageSubject::Source))
            && (scope.source_deals_damage || scope.scheduled_source_subject))
}

pub use super::object_refs::lower_object;

/// The objects an object set names. A set carries the most members it can
/// hold, which bounds the work of an effect on it.
pub enum Objects {
    One(Register),
    Set(Register, u16),
}

impl Objects {
    /// Emit the effect `emit` lowers for each object. For a set the
    /// effects are one simultaneous batch: an effect on a set acts on its
    /// members at once (rule 608.2h), and the batch costs one pass of
    /// trigger collection. `emit` receives a set member as the common
    /// target value.
    pub fn each(
        self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        emit: impl FnOnce(&mut Lowering, &mut Scope, Register) -> Lowered<()>,
    ) -> Lowered<()> {
        let (set, maximum) = match self {
            Self::One(object) => return emit(lowering, scope, object),
            Self::Set(set, maximum) => (set, maximum),
        };
        let item = scope.emitter.register(ValueType::Object);
        scope.emitter.open_block();
        let target = as_target(scope, item);
        let emitted = emit(lowering, scope, target);
        let operations = scope.emitter.close_block();
        emitted?;
        scope.emitter.push(Operation::Simultaneous {
            maximum,
            operations: vec![Operation::ForEach {
                collection: set,
                item,
                maximum,
                authority: IterationAuthority::FiniteCollection,
                operations,
            }],
        });
        Ok(())
    }

    pub fn is_set(&self) -> bool {
        matches!(self, Self::Set(..))
    }

    /// The objects as one set, with the most members it can have.
    pub fn into_set(self, scope: &mut Scope) -> (Register, u16) {
        let register = match self {
            Self::Set(set, maximum) => return (set, maximum),
            Self::One(register) => register,
        };
        let object = if register.value_type == ValueType::Target {
            let object = scope.emitter.register(ValueType::Object);
            scope.emitter.require(vizier_rules::Capability::StateQuery);
            scope.emitter.push(Operation::Query {
                out: object,
                kind: QueryKind::TargetObject,
                inputs: vec![register],
            });
            object
        } else {
            register
        };
        let set = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.push(Operation::AsObjectSet {
            out: set,
            input: object,
        });
        (set, 1)
    }
}

/// Apply an effect to the only member of a bounded optional set. No ordering
/// choice or simultaneous batch is needed when at most one object is present.
pub(super) fn each_optional(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: Register,
    emit: impl FnOnce(&mut Lowering, &mut Scope, Register) -> Lowered<()>,
) -> Lowered<()> {
    for_each_selected(lowering, scope, set, 1, emit)
}

/// "Those creatures" after an instruction on a set names the set that the
/// instruction took as it was applied (rule 608.2c).
pub(super) fn record_affected(scope: &mut Scope, objects: &Objects) {
    if let &Objects::Set(set, maximum) = objects
        && let Some(result) = scope.result.filter(|result| *result != u32::MAX)
    {
        scope.affected_sets.insert(result, (set, maximum));
    }
}

/// The deployed sacrifice action iterates a preselected set, directly
/// consuming one object per action. It cannot run inside Simultaneous.
pub(super) fn for_each_selected(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: Register,
    maximum: u16,
    emit: impl FnOnce(&mut Lowering, &mut Scope, Register) -> Lowered<()>,
) -> Lowered<()> {
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let target = as_target(scope, item);
    let emitted = emit(lowering, scope, target);
    let operations = scope.emitter.close_block();
    emitted?;
    scope.emitter.push(Operation::ForEach {
        collection: set,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    Ok(())
}

/// The two sets in a union of permanents and players are disjoint.
/// Select both before the effect and propose one simultaneous batch
/// (rules 120.4 and 608.2c). Other unions need duplicate elimination.
fn permanents_and_players<T: Copy>(
    lowering: &mut Lowering,
    scope: &mut Scope,
    permanents: &ir::ObjectSet,
    player_set: &ir::PlayerSet,
    prepare: impl FnOnce(&mut Lowering, &mut Scope) -> Lowered<T>,
    emit: impl Fn(&mut Scope, Register, T),
) -> Lowered<()> {
    let objects = lowering.field("recipients", |lowering| {
        lowering.field("Union", |lowering| {
            lower_objects(lowering, scope, permanents)
        })
    })?;
    let Objects::Set(objects, bound) = objects else {
        return Err(lowering.refuse(
            "ObjectSet",
            permanents,
            NodeCapability::Slot("recipient set"),
        ));
    };
    let visited = players::visited_players(lowering, scope, player_set)?;
    let order = players::turn_order(scope);
    let prepared = prepare(lowering, scope)?;
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let recipient = as_target(scope, item);
    emit(scope, recipient, prepared);
    let objects_loop = Operation::ForEach {
        collection: objects,
        item,
        maximum: bound,
        authority: IterationAuthority::FiniteCollection,
        operations: scope.emitter.close_block(),
    };
    scope.emitter.open_block();
    players::each_player_with_order(
        scope,
        visited,
        players::Timing::TurnOrder,
        Some(order),
        |scope, player| {
            let recipient = as_target(scope, player);
            emit(scope, recipient, prepared);
        },
    );
    let mut loops = vec![objects_loop];
    loops.extend(scope.emitter.close_block());
    scope.emitter.push(Operation::Simultaneous {
        maximum: bound + MAXIMUM_BOUNDED_ITEMS,
        operations: loops,
    });
    Ok(())
}

/// Damage and counters can affect one recipient, a group of objects or a
/// group of players. Bind the amount before entering either kind of loop.
/// Battlefield planeswalkers whose candidate identity is the historical recipient.
fn planeswalkers_damaged_by_source(objects: &ir::ObjectSet) -> bool {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects
    else {
        return false;
    };
    let ([
        ir::ObjectFilter::CardType(CardType::Planeswalker),
        ir::ObjectFilter::Condition(condition),
    ]
    | [
        ir::ObjectFilter::Condition(condition),
        ir::ObjectFilter::CardType(CardType::Planeswalker),
    ]) = filters.as_slice()
    else {
        return false;
    };
    matches!(
        super::turn_history::source_damage_this_game(condition),
        Some(ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(
            ir::ObjectRef::Candidate
        )))
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HistoricalRecipient {
    Opponents,
    Planeswalkers,
}

fn historical_recipient(recipient: &ir::Recipients) -> Option<HistoricalRecipient> {
    match recipient {
        ir::Recipients::Players(players) if players::opponents_damaged_by_source(players) => {
            Some(HistoricalRecipient::Opponents)
        }
        ir::Recipients::Objects(objects) if planeswalkers_damaged_by_source(objects) => {
            Some(HistoricalRecipient::Planeswalkers)
        }
        ir::Recipients::Players(_)
        | ir::Recipients::Objects(_)
        | ir::Recipients::Targets(_)
        | ir::Recipients::Union(_)
        | ir::Recipients::AttackedBy(_)
        | ir::Recipients::Target { .. }
        | ir::Recipients::Chosen
        | ir::Recipients::DamagedByEvent => None,
    }
}

/// "Each opponent and planeswalker it has dealt damage to" is one selection
/// over the damage record, not two sets.
pub(super) fn historical_damage_union(parts: &[ir::Recipients]) -> bool {
    let mut operands = parts.iter().map(historical_recipient);
    matches!(
        (operands.next(), operands.next(), operands.next()),
        (
            Some(Some(HistoricalRecipient::Opponents)),
            Some(Some(HistoricalRecipient::Planeswalkers)),
            None
        ) | (
            Some(Some(HistoricalRecipient::Planeswalkers)),
            Some(Some(HistoricalRecipient::Opponents)),
            None
        )
    )
}

pub fn each_recipient<T: Copy>(
    lowering: &mut Lowering,
    scope: &mut Scope,
    recipients: &ir::Recipients,
    prepare: impl FnOnce(&mut Lowering, &mut Scope) -> Lowered<T>,
    emit: impl Fn(&mut Scope, Register, T),
) -> Lowered<()> {
    // Each union member supplies a typed operand for this fixed selector.
    if let ir::Recipients::Union(parts) = recipients
        && historical_damage_union(parts)
    {
        let source = scope.source_object().ok_or_else(|| {
            lowering.refuse(
                "ObjectRef",
                &ir::ObjectRef::Source,
                NodeCapability::Binding("damage history source"),
            )
        })?;
        let controller = scope.controller();
        let targets = scope.emitter.register(ValueType::TargetSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.push(Operation::Select {
            out: targets,
            selector: SelectorKind::TargetsDamagedBySource,
            inputs: vec![source, controller],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        let prepared = prepare(lowering, scope)?;
        let item = scope.emitter.register(ValueType::Target);
        scope.emitter.open_block();
        emit(scope, item, prepared);
        let operations = scope.emitter.close_block();
        scope.emitter.push(Operation::Simultaneous {
            maximum: MAXIMUM_BOUNDED_ITEMS,
            operations: vec![Operation::ForEach {
                collection: targets,
                item,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations,
            }],
        });
        return Ok(());
    }
    if let ir::Recipients::Targets(slot) = recipients
        && let Some((targets, maximum)) = scope.bindings.any_targets(slot.0)
    {
        let prepared = prepare(lowering, scope)?;
        let item = scope.emitter.register(ValueType::Target);
        scope.emitter.open_block();
        emit(scope, item, prepared);
        let operations = scope.emitter.close_block();
        scope.emitter.push(Operation::Simultaneous {
            maximum,
            operations: vec![Operation::ForEach {
                collection: targets,
                item,
                maximum,
                authority: IterationAuthority::FiniteCollection,
                operations,
            }],
        });
        return Ok(());
    }
    if let ir::Recipients::Union(parts) = recipients
        && let [
            ir::Recipients::Objects(objects),
            ir::Recipients::Players(players),
        ]
        | [
            ir::Recipients::Players(players),
            ir::Recipients::Objects(objects),
        ] = parts.as_slice()
        && matches!(
            objects,
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                ..
            }
        )
    {
        return permanents_and_players(lowering, scope, objects, players, prepare, emit);
    }
    if let ir::Recipients::Players(players) = recipients
        && !matches!(players, ir::PlayerSet::One(..) | ir::PlayerSet::Targets(..))
    {
        let visited = lowering.field("recipients", |lowering| {
            lowering.field("Players", |lowering| {
                players::visited_players(lowering, scope, players)
            })
        });
        let prepared = prepare(lowering, scope);
        let (visited, prepared) = (visited?, prepared?);
        players::each_player(
            scope,
            visited,
            players::Timing::Simultaneous,
            |scope, player| {
                let recipient = as_target(scope, player);
                emit(scope, recipient, prepared);
            },
        );
        return Ok(());
    }
    let recipients = lowering.field("recipients", |lowering| {
        lower_recipients(lowering, scope, recipients)
    });
    let prepared = prepare(lowering, scope);
    let (recipients, prepared) = (recipients?, prepared?);
    recipients.each(lowering, scope, |_, scope, recipient| {
        emit(scope, recipient, prepared);
        Ok(())
    })
}

/// A target binding, individual object or set of objects.
pub(super) fn lower_recipients(
    lowering: &mut Lowering,
    scope: &mut Scope,
    recipients: &ir::Recipients,
) -> Lowered<Objects> {
    if let ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index: 0 })) =
        recipients
        && let Some(group) = scope.bindings.group(slot.0)
        && group.maximum == 1
        && group.permanent
    {
        // A singleton group has no member if its target became illegal.
        return Ok(Objects::Set(group.objects, 1));
    }
    if let ir::Recipients::Objects(ir::ObjectSet::One(object)) = recipients
        && let Some(set) = super::result_objects::one(scope, object)
    {
        return Ok(Objects::Set(set, 1));
    }
    if let ir::Recipients::Objects(objects) = recipients
        && !scope.emitter.body_is_empty()
        && let Some(source) = live_mode_source(lowering, scope, objects)
    {
        return source;
    }
    let group = match recipients {
        ir::Recipients::Targets(slot) | ir::Recipients::Objects(ir::ObjectSet::Targets(slot)) => {
            scope.bindings.group(slot.0)
        }
        // Each other set is the one that its own owner gives. A single
        // object stays a target value.
        ir::Recipients::Objects(objects) if !matches!(objects, ir::ObjectSet::One(_)) => {
            return lowering.field("Objects", |lowering| {
                lower_objects(lowering, scope, objects)
            });
        }
        ir::Recipients::Objects(..)
        | ir::Recipients::Target { .. }
        | ir::Recipients::Players(..)
        | ir::Recipients::Union(..)
        | ir::Recipients::AttackedBy(..)
        | ir::Recipients::Chosen
        | ir::Recipients::DamagedByEvent => None,
    };
    if let Some(group) = group {
        return Ok(Objects::Set(group.objects, group.maximum));
    }
    lower_single_recipient(lowering, scope, recipients).map(Objects::One)
}

/// A mode can still affect its controller if its permanent has left
/// (rules 113.7a and 608.2c). Check the original incarnation when this
/// instruction acts on it, without imposing a target on the whole program.
pub(super) fn live_mode_source(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Objects>> {
    (scope.triggered_mode
        && scope.extent == Extent::Step
        && scope.bindings.has_source()
        && scope.emitter.at_root()
        && lowering
            .zones
            .as_deref()
            .is_none_or(|zones| zones == [crate::AbilityZone::Battlefield])
        && matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source)))
    .then(|| in_named_zone(lowering, scope, objects, &ir::EventZone::Battlefield))
}

/// A receipt restricted to the incarnations that actually reached exile.
pub(super) fn exile_arrivals(objects: &ir::ObjectSet) -> Option<u32> {
    arrivals(objects, &ir::EventZone::Exile)
}

/// Only the new objects that reached the consumer's declared zone (400.7).
pub(super) fn arrivals(objects: &ir::ObjectSet, expected: &ir::EventZone) -> Option<u32> {
    let ir::ObjectSet::InZone { objects, zone } = objects else {
        return None;
    };
    if zone != expected {
        return None;
    }
    let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::After,
    } = objects.as_ref()
    else {
        return None;
    };
    Some(result.0)
}

fn ordered_subsets(
    lowering: &mut Lowering,
    scope: &mut Scope,
    parts: &[ir::ObjectSet],
) -> Lowered<Option<Objects>> {
    if let [only] = parts {
        return lowering
            .field("Union", |lowering| lower_objects(lowering, scope, only))
            .map(Some);
    }
    // These selections share one ordered battlefield domain. Filtering
    // that same domain makes every input an ordered subset, so the
    // selector can remove duplicates without changing candidate order.
    if (2..=vizier_rules::MAXIMUM_OBJECT_SUBSETS).contains(&parts.len())
        && parts.iter().all(|part| {
            matches!(
                part,
                ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    kind: ir::ObjectKind::Permanent,
                    ..
                }
            )
        })
    {
        let domain = select_region(
            lowering,
            scope,
            Region::Battlefield,
            filter::Filter::default(),
        )?;
        let mut inputs = vec![domain];
        for part in parts {
            let ir::ObjectSet::Zone {
                scope: zone,
                kind,
                filter,
            } = part
            else {
                unreachable!("checked battlefield domains")
            };
            let predicate = zone_filter(lowering, scope, zone, kind, filter)?;
            inputs.push(select_matching(
                lowering,
                scope,
                domain,
                MAXIMUM_BOUNDED_ITEMS,
                predicate,
            )?);
        }
        let out = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.push(Operation::Select {
            out,
            selector: SelectorKind::UnionOfOrderedObjectSubsets,
            inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        return Ok(Some(Objects::Set(out, MAXIMUM_BOUNDED_ITEMS)));
    }
    Ok(None)
}

fn selected_objects(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Objects>> {
    if let ir::ObjectSet::Union(parts) = objects
        && let Some(set) = ordered_subsets(lowering, scope, parts).transpose()
    {
        return Some(set);
    }
    if let Some(joint) = super::each_player_choice::joint_objects(lowering, scope, objects) {
        return Some(joint);
    }
    if let Some(selected) = legal_target_identity_union(lowering, scope, objects) {
        return Some(selected);
    }
    if let Some(pair) = super::shared_objects::source_and_target(scope, objects) {
        return Some(Ok(Objects::Set(
            in_region(scope, pair, 2, RegionKind::Battlefield),
            2,
        )));
    }
    if let Some(shared) = super::shared_objects::select(scope, objects) {
        return Some(Ok(shared));
    }
    None
}

/// Whether the set is the cards that an instruction moved, described by a
/// filter or by the graveyard that they reached.
fn names_moved_cards(objects: &ir::ObjectSet) -> bool {
    let (source, described) = if let ir::ObjectSet::Matching { objects, .. } = objects {
        (objects.as_ref(), true)
    } else {
        (objects, false)
    };
    let (source, placed) = if let ir::ObjectSet::InZone {
        objects,
        zone: ir::EventZone::Graveyard,
    } = source
    {
        (objects.as_ref(), true)
    } else {
        (source, false)
    };
    (described || placed)
        && matches!(
            source,
            ir::ObjectSet::Transition {
                phase: ir::ObjectPhase::After,
                ..
            }
        )
}

/// The objects that an earlier move of this program put into their new zone.
pub(super) fn move_arrivals(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    result: u32,
) -> Lowered<Objects> {
    if let Some((set, bound)) = scope.transitions_after.get(&result).copied() {
        return Ok(Objects::Set(set, bound));
    }
    if scope.transition_producers.contains(&result)
        && let Some(set) = scope.emitter.bind_move_arrivals(result)
    {
        scope
            .transitions_after
            .insert(result, (set, MAXIMUM_BOUNDED_ITEMS));
        return Ok(Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
    }
    if let Some(arrivals) = super::move_results::arrivals(lowering, scope, objects, result) {
        return arrivals.map(|set| Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
    }
    // A move onto the battlefield that states no receipt still put there
    // what entered during the instruction.
    if matches!(objects, ir::ObjectSet::Transition { .. })
        && super::receipt::arrivals(scope, result).is_none()
        && let Some(set) = super::performed::entries(scope, result)
    {
        return Ok(Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
    }
    // A set that names a zone or a filter has its own owner.
    if matches!(
        objects,
        ir::ObjectSet::Transition {
            phase: ir::ObjectPhase::After,
            ..
        }
    ) && let Some(arrivals) = super::receipt::arrivals(scope, result)
        .or_else(|| super::receipt::found_arrivals(scope, result))
    {
        return Ok(Objects::Set(arrivals.set, MAXIMUM_BOUNDED_ITEMS));
    }
    // A discard records its public cards in their new zones (rule 701.9c).
    if let Some(cards) = super::receipt::members(lowering, scope, objects) {
        return cards.map(|set| Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
    }
    // The instruction states no receipt of its own, but its zone changes
    // are recorded as they are performed.
    if matches!(
        objects,
        ir::ObjectSet::Transition {
            phase: ir::ObjectPhase::After,
            ..
        }
    ) && let Some(set) = super::recorded_moves::arrivals(scope, result, None)
    {
        return Ok(Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
    }
    // Rule 400.7j finds a moved object only in a public zone, and the
    // program has no record of the other moves.
    let gap = if scope.outer_moves.contains(&result) {
        "delayed trigger of the cards of an earlier move"
    } else if super::receipt::moved_hidden(scope, result) {
        "move arrivals in a hand, a library or face down"
    } else {
        "move arrivals of an instruction that states no receipt"
    };
    Err(lowering.refuse("ObjectSet", objects, NodeCapability::Engine(gap)))
}

/// The objects of an earlier instruction as they were before it.
fn set_before(scope: &mut Scope, objects: &ir::ObjectSet) -> Option<Register> {
    if let ir::ObjectSet::TransitionWhere {
        phase: ir::ObjectPhase::Before,
        ..
    } = objects
    {
        // A loop over the permanents that a destruction put into a graveyard
        // reads each one as it last existed (rule 608.2h).
        super::receipt::graveyard_set(scope, objects, false)
    } else if let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::Before,
    } = objects
    {
        // A tap or an untap leaves its permanents the same objects, so a
        // later instruction can act on "those creatures".
        super::receipt::tapped_set(scope, result.0)
    } else {
        None
    }
}

/// Whether an event body may name the target in this slot.
fn may_name(lowering: &Lowering, slot: u16) -> bool {
    matches!(lowering.rider_target, RiderTarget::Open)
        || lowering.rider_target == RiderTarget::Named(slot)
}

/// The value of an event body that holds the target it names.
fn name_rider_target(lowering: &mut Lowering, scope: &mut Scope, slot: u16) -> Register {
    lowering.rider_target = RiderTarget::Named(slot);
    *scope
        .rider_target
        .get_or_insert_with(|| scope.emitter.parameter(ValueType::Target))
}

/// "Destroy that creature" in an event body, where it is a target of the
/// ability that created the effect. `None` is another object or another body.
pub(super) fn rider_target(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Register> {
    let ir::ObjectSet::One(ir::ObjectRef::Target { slot, index: 0 }) = objects else {
        return None;
    };
    may_name(lowering, slot.0).then(|| name_rider_target(lowering, scope, slot.0))
}

/// The cards that an earlier instruction holds where they are now: found by a
/// search, put into a graveyard "this way", or on top of a library.
fn held_cards(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Objects>> {
    // "Those cards", the cards that a search of this program found and that
    // no instruction moved yet: they are still in the library (rule 701.23a).
    if let ir::ObjectSet::InZone {
        objects: inner,
        zone: ir::EventZone::Library,
    } = objects
        && super::search::found_in_library(scope, inner)
    {
        return Some(lower_objects(lowering, scope, inner));
    }
    if let Some(arrived) = super::recorded_moves::put_into_graveyard(scope, objects) {
        return Some(Ok(Objects::Set(arrived, MAXIMUM_BOUNDED_ITEMS)));
    }
    if let Some(top) = super::take::lower(lowering, scope, objects) {
        return Some(top);
    }
    // "If a land card is revealed this way": the top cards that match.
    let ir::ObjectSet::Matching {
        objects: pool,
        filter: predicate,
    } = objects
    else {
        return None;
    };
    super::take::segment(pool)?;
    let (cards, bound) =
        match lowering.field("objects", |lowering| lower_objects(lowering, scope, pool)) {
            Ok(Objects::Set(cards, bound)) => (cards, bound),
            Ok(Objects::One(_)) => return None,
            Err(error) => return Some(Err(error)),
        };
    Some(
        lowering
            .field("filter", |lowering| {
                filter::lower_filter(lowering, scope, predicate)
            })
            .and_then(|test| select_matching(lowering, scope, cards, bound, test))
            .map(|set| Objects::Set(set, bound)),
    )
}

/// One object, the objects of a zone that satisfy a filter, or the legal
/// targets of a group.
pub fn lower_objects(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<Objects> {
    // The first link may use source LKI; the second is the current host of
    // that object. A relation selection naturally represents a missing host.
    if let ir::ObjectSet::One(ir::ObjectRef::AttachedTo(attachment)) = objects
        && let ir::ObjectRef::AttachedToCurrentOrLastKnown(source) = attachment.as_ref()
        && matches!(source.as_ref(), ir::ObjectRef::Source)
    {
        return select_attached_host(lowering, scope, attachment);
    }
    if let ir::ObjectSet::Unpaid(payment) = objects
        && let Some(&tag) = scope.unpaid_sets.get(&payment.0)
    {
        let set = super::receipt::load(scope, tag, vizier_rules::ValueType::ObjectSet);
        return Ok(Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
    }
    if let ir::ObjectSet::Created(receipt) = objects {
        return super::tokens::created::set(lowering, scope, objects, receipt.0);
    }
    if let Some(exiled) = super::movement::face_down::exiled_card(scope, objects) {
        return lower_objects(lowering, scope, &exiled);
    }
    if let ir::ObjectSet::Prepared(binding) = objects
        && let Some(prepared) = scope.prepared_set.as_mut()
        && prepared.binding == binding.0
    {
        prepared.read = true;
        return Ok(Objects::Set(prepared.set, prepared.maximum));
    }
    if let Some(cards) = super::exile_record::read(lowering, scope, objects) {
        return cards.map(|set| Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
    }
    if let Some(members) = super::event_members::acted(lowering, scope, objects) {
        return members;
    }
    if let ir::ObjectSet::One(object) = objects
        && !scope.paid.is_empty()
        && let Some(set) = super::paid::one(scope, object)
    {
        return Ok(Objects::Set(set, 1));
    }
    if let Some(paid) = super::paid::acted(lowering, scope, objects) {
        return paid.map(|set| Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
    }
    if let Some(cards) = super::card_sets::read(lowering, scope, objects) {
        return cards.map(|set| Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
    }
    if let Some(card) = super::move_results::milled_card_in_graveyard(scope, objects) {
        return Ok(Objects::Set(card, 1));
    }
    if let Some(pick) = super::chance::drawn(scope, objects) {
        return Ok(Objects::Set(pick.objects, pick.maximum));
    }
    if let Some(group) = selected_objects(lowering, scope, objects) {
        return group;
    }
    if let Some(attached) = super::attachment::of_source(lowering, scope, objects) {
        return attached;
    }
    if let Some(banded) = super::filter::banded_set(lowering, scope, objects) {
        return banded;
    }
    if let Some(controlled) = super::targeted_players::controlled(lowering, scope, objects) {
        return controlled;
    }
    if let Some(related) = super::combat_objects::source(lowering, scope, objects) {
        return related;
    }
    if let Some(winners) = super::voting::winners(scope, objects) {
        return Ok(Objects::Set(winners, MAXIMUM_BOUNDED_ITEMS));
    }
    if let ir::ObjectSet::LibraryTops(players) = objects {
        return super::library_tops::lower(lowering, scope, objects, players);
    }
    if matches!(objects, ir::ObjectSet::Difference { .. }) {
        return super::difference::lower(lowering, scope, objects);
    }
    if let Some(held) = super::scan::matches(scope, objects) {
        return Ok(Objects::Set(held, MAXIMUM_BOUNDED_ITEMS));
    }
    if let Some(set) = set_before(scope, objects) {
        return Ok(Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
    }
    if let ir::ObjectSet::TransitionWhere { .. } = objects
        && let Some((result, Some(_))) = super::move_results::arrival_source(objects)
        && let Some(arrived) = super::move_results::arrivals(lowering, scope, objects, result)
    {
        return arrived.map(|set| Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
    }
    if let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::After,
    } = objects
    {
        return move_arrivals(lowering, scope, objects, result.0);
    }
    if let ir::ObjectSet::InZone {
        objects: inner,
        zone,
    } = objects
        && (matches!(zone, ir::EventZone::Exile) || matches!(zone, ir::EventZone::Battlefield))
    {
        return in_named_zone(lowering, scope, inner, zone);
    }
    if let Some(found) = held_cards(lowering, scope, objects) {
        return found;
    }
    if let ir::ObjectSet::Matching {
        objects: pool,
        filter: predicate,
    } = objects
        && matches!(
            pool.as_ref(),
            ir::ObjectSet::Zone {
                kind: ir::ObjectKind::Permanent,
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                ..
            }
            // "If the token isn't a creature": as the token is now.
            | ir::ObjectSet::Created(_)
        )
    {
        return matching_permanents(lowering, scope, pool, predicate);
    }
    // "One of them from your graveyard": the described members of the event.
    if let Some(members) = super::event_members::described(lowering, scope, objects) {
        return members;
    }
    // Match only the committed successor incarnations that remain in their
    // explicitly named shared zone. A bare transition can instead need last
    // known characteristics after that incarnation leaves, so it is refused.
    if let ir::ObjectSet::Matching {
        objects: inner,
        filter,
    } = objects
        && let ir::ObjectSet::InZone {
            objects: transition,
            zone,
        } = inner.as_ref()
        && (matches!(zone, ir::EventZone::Exile) || matches!(zone, ir::EventZone::Battlefield))
        && matches!(
            transition.as_ref(),
            ir::ObjectSet::Transition {
                phase: ir::ObjectPhase::After,
                ..
            }
        )
        && matches!(
            filter,
            ir::ObjectFilter::Any | ir::ObjectFilter::CardType(_) | ir::ObjectFilter::Subtype(_)
        )
    {
        let filter = lowering.field("filter", |lowering| {
            filter::lower_filter(lowering, scope, filter)
        })?;
        let Objects::Set(set, bound) =
            lowering.field("objects", |lowering| lower_objects(lowering, scope, inner))?
        else {
            return Err(lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Slot("transition set"),
            ));
        };
        let out = select_matching(lowering, scope, set, bound, filter)?;
        return Ok(Objects::Set(out, bound));
    }
    if let ir::ObjectSet::Targets(slot) = objects
        && let Some(group) = scope.bindings.group(slot.0)
    {
        return Ok(Objects::Set(group.objects, group.maximum));
    }
    // Reuse the subjects captured when the continuous effect began (611.2c).
    if let ir::ObjectSet::Affected(result) = objects {
        if !scope.affected_sets.contains_key(&result.0)
            && let Some(set) = super::performed::countered(scope, result.0)
        {
            return Ok(Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
        }
        return scope
            .affected_sets
            .get(&result.0)
            .map(|&(set, maximum)| Objects::Set(set, maximum))
            .ok_or_else(|| {
                lowering.refuse(
                    "ObjectSet",
                    objects,
                    NodeCapability::Engine(
                        "record of the objects that an earlier instruction affected",
                    ),
                )
            });
    }
    if let Some(matched) = super::chosen_matching::lower(lowering, scope, objects) {
        return matched;
    }
    // "The rest" of a choice: what it offered and nobody took.
    if let ir::ObjectSet::Unselected(result) = objects
        && let Some(&(chosen, _)) = scope.selections.get(&result.0)
        && let Some(offered) = super::choose_domain::offered(scope, result.0)
    {
        let rest = super::choose_domain::without(scope, offered, chosen);
        return Ok(Objects::Set(rest, MAXIMUM_BOUNDED_ITEMS));
    }
    // Rule 608.2d: a recorded choice names the same captured identities as
    // its selection. Other recorded result kinds have no selection binding.
    if let ir::ObjectSet::Unselected(result) = objects
        && let Some(other) = scope.piles.other(result.0)
    {
        return Ok(Objects::Set(other, MAXIMUM_BOUNDED_ITEMS));
    }
    if let Some((chosen, maximum)) = super::references::chosen_cards(scope, objects) {
        return Ok(Objects::Set(chosen, maximum));
    }
    if let ir::ObjectSet::Selected(result) | ir::ObjectSet::Recorded(result) = objects {
        return recorded_choice(lowering, scope, objects, result.0);
    }
    if let ir::ObjectSet::Zone {
        scope: zone,
        kind,
        filter,
    } = objects
    {
        return lower_zone_set(lowering, scope, zone, kind, filter);
    }
    if let Some(matched) = super::move_results::matching(lowering, scope, objects) {
        return matched;
    }
    // "If you discard a land card this way, put it onto the battlefield":
    // the described cards of a discard in their new zone (rule 400.7j).
    if names_moved_cards(objects)
        && let Some(cards) = super::receipt::members(lowering, scope, objects)
    {
        return cards.map(|set| Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
    }
    if let Some(recorded) = super::recorded_moves::lower(lowering, scope, objects) {
        return recorded;
    }
    if let ir::ObjectSet::One(object) = objects
        && let Some(set) = super::result_objects::one(scope, object)
    {
        return Ok(Objects::Set(set, 1));
    }
    if let Some(united) = super::union_sets::united(lowering, scope, objects) {
        return united;
    }
    lower_single_object(lowering, scope, objects).map(Objects::One)
}

/// The objects that a recorded choice took, or those that an earlier
/// instruction acted on (rules 608.2c and 608.2d).
fn recorded_choice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    result: u32,
) -> Lowered<Objects> {
    if let Some(&(set, maximum)) = scope.named_sets.get(&result) {
        return Ok(Objects::Set(set, maximum));
    }
    let gap = match scope.selections.get(&result) {
        Some(&(set, maximum)) if !super::search::found_cards_moved(scope, result) => {
            return Ok(Objects::Set(set, maximum));
        }
        Some(_) => "selection of found cards after they moved",
        None => {
            // "Those permanents": what a continuous effect or a keyword
            // action took as it was applied (rules 608.2c and 611.2c).
            if matches!(objects, ir::ObjectSet::Recorded(_))
                && let Some(&(set, maximum)) = scope.affected_sets.get(&result)
            {
                return Ok(Objects::Set(set, maximum));
            }
            if let Some(recorded) = super::recorded_moves::acted(lowering, scope, result) {
                return recorded;
            }
            "selection that no choice of this program records"
        }
    };
    Err(lowering.refuse("ObjectSet", objects, NodeCapability::Engine(gap)))
}

/// The members of a set that are in exile or on the battlefield.
fn in_named_zone(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inner: &ir::ObjectSet,
    zone: &ir::EventZone,
) -> Lowered<Objects> {
    // Read a source as an object, not as a whole-program target: it may
    // have left its zone while the ability was waiting to resolve. The
    // region filter then yields an empty set and later effects still run.
    let (set, bound) = if let ir::ObjectSet::One(object @ ir::ObjectRef::Source) = inner {
        let source = scope.source_object().ok_or_else(|| {
            lowering.refuse(
                "ObjectRef",
                object,
                NodeCapability::Engine("the source as an object in this frame"),
            )
        })?;
        let singleton = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.push(Operation::AsObjectSet {
            out: singleton,
            input: source,
        });
        (singleton, 1)
    } else {
        let outer = scope.zone_restriction.replace(zone.clone());
        let inner = lower_objects(lowering, scope, inner);
        scope.zone_restriction = outer;
        match inner? {
            Objects::Set(set, bound) => (set, bound),
            // "That card, if it is still in exile": one object is a set of
            // one, which the zone can leave empty.
            Objects::One(one) => (super::union_sets::one_member(scope, one), 1),
        }
    };
    let kind = if matches!(zone, ir::EventZone::Exile) {
        RegionKind::Exile
    } else {
        RegionKind::Battlefield
    };
    Ok(Objects::Set(in_region(scope, set, bound, kind), bound))
}

/// The permanents of a pool that a test matches as they are now.
fn matching_permanents(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pool: &ir::ObjectSet,
    predicate: &ir::ObjectFilter,
) -> Lowered<Objects> {
    let Objects::Set(all, bound) =
        lowering.field("objects", |lowering| lower_objects(lowering, scope, pool))?
    else {
        return Err(lowering.refuse(
            "ObjectSet",
            pool,
            NodeCapability::Slot("matching permanent set"),
        ));
    };
    let test = lowering.field("filter", |lowering| {
        filter::lower_performed(lowering, scope, predicate)
    })?;
    Ok(Objects::Set(
        select_matching(lowering, scope, all, bound, test)?,
        bound,
    ))
}

/// The objects of a zone that satisfy a filter, with the two relations that
/// the whole set decides: tokens of the source and the least power.
fn lower_zone_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    zone: &ir::ZoneScope,
    kind: &ir::ObjectKind,
    filter: &ir::ObjectFilter,
) -> Lowered<Objects> {
    // The creation relation compares object incarnations, including the
    // departed source of a leaves-the-battlefield trigger. The runtime
    // selector admits only token substrates created by that incarnation.
    if matches!(zone, ir::ZoneScope::Shared(ir::EventZone::Battlefield))
        && matches!(kind, ir::ObjectKind::Permanent)
        && super::filter::tokens_created_with_source(filter)
    {
        return Ok(created_tokens::select(scope));
    }
    if matches!(zone, ir::ZoneScope::Shared(ir::EventZone::Battlefield))
        && matches!(kind, ir::ObjectKind::Permanent)
        && let Some(pool) = least_power_domain(filter)
    {
        // Keep every tie. A later filter (e.g. indestructible) can
        // narrow that set but cannot change the minimum.
        let Objects::Set(candidates, bound) = lower_objects(lowering, scope, pool)? else {
            unreachable!("battlefield set")
        };
        let out = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.push(Operation::Select {
            out,
            selector: SelectorKind::ObjectsInSetWithLeastPower,
            inputs: vec![candidates],
            maximum: bound,
        });
        return Ok(Objects::Set(out, bound));
    }
    lowering
        .field("Zone", |lowering| {
            zone_objects(lowering, scope, zone, kind, filter)
        })
        .map(|set| Objects::Set(set, MAXIMUM_BOUNDED_ITEMS))
}

/// Decide at announcement which target readers need independent legal sets.
/// A scalar reader in such a body must refuse without a scalar binding.
pub(super) fn needs_legal_groups(program: &ir::Program) -> bool {
    program.instructions.iter().any(|instruction| {
        let ir::Instruction::Effect { operation, .. } = instruction else {
            return false;
        };
        let (ir::Operation::Destroy { objects, .. } | ir::Operation::Move { objects, .. }) =
            operation
        else {
            return false;
        };
        let ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: ir::ObjectFilter::AnyOf(parts),
        } = objects
        else {
            return false;
        };
        parts.len() >= 2
            && parts.iter().all(|part| {
                matches!(
                    part,
                    ir::ObjectFilter::SameObject(ir::ObjectRef::Target { index: 0, .. })
                )
            })
    })
}

/// A disjunction of singleton target identities denotes a set, not a
/// sequence of effects. Each input must be the legal set for that exact
/// target group; a scalar target validation cannot represent partial legality.
fn legal_target_identity_union(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Objects>> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AnyOf(parts),
    } = objects
    else {
        return None;
    };
    if parts.len() < 2
        || parts.len() > vizier_rules::MAXIMUM_OBJECT_SUBSETS
        || !parts.iter().all(|part| {
            matches!(
                part,
                ir::ObjectFilter::SameObject(ir::ObjectRef::Target { .. })
            )
        })
    {
        return None;
    }
    let mut groups = Vec::with_capacity(parts.len());
    for part in parts {
        let ir::ObjectFilter::SameObject(ir::ObjectRef::Target { slot, index }) = part else {
            return None;
        };
        if *index != 0 {
            return Some(Err(lowering.refuse(
                "ObjectRef",
                part,
                NodeCapability::Slot("singleton target identity"),
            )));
        }
        if let Some(group) = scope.bindings.group(slot.0) {
            if !group.permanent || group.maximum != 1 {
                return Some(Err(lowering.refuse(
                    "ObjectRef",
                    part,
                    NodeCapability::Slot("singleton permanent target"),
                )));
            }
            groups.push(group.objects);
            continue;
        }
        // A target that is bound on its own is the one member of the group
        // that its slot announces.
        let position = scope.bindings.announced_group(slot.0).filter(|_| {
            scope
                .bindings
                .sole_target(slot.0)
                .is_some_and(|target| target.permanent)
        });
        let Some(position) = position else {
            return Some(Err(lowering.refuse(
                "ObjectRef",
                part,
                NodeCapability::Engine("a union of targets that are bound one at a time"),
            )));
        };
        let position = Some(u32::from(position));
        groups.push(super::targets::group_objects(scope, position, 1).1);
    }
    // Each input is a singleton, hence ordered with respect to the domain.
    // Intersect again at the point of use so an earlier instruction may
    // have moved an object since the legal sets were captured.
    let mut inputs = Vec::with_capacity(groups.len() + 1);
    let region = movement::resolve_region(scope, RegionKind::Battlefield, None);
    let domain = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: domain,
        selector: SelectorKind::ObjectsInRegion,
        inputs: vec![region],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    inputs.push(domain);
    for group in groups {
        inputs.push(in_region(scope, group, 1, RegionKind::Battlefield));
    }
    let selected = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out: selected,
        selector: SelectorKind::UnionOfOrderedObjectSubsets,
        inputs,
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    Some(Ok(Objects::Set(selected, MAXIMUM_BOUNDED_ITEMS)))
}

/// "Damage from a red source is prevented this way": in the body of a
/// prevention that names one source, the sources of that damage are the one
/// that the body reads as "that source" (rule 615.5).
fn replaced_dealer(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Register> {
    if !lowering.replaced_source
        || !matches!(objects, ir::ObjectSet::Damage(ir::DamageSubject::Source))
    {
        return None;
    }
    let dealer = super::receipt_value::dealer(lowering, scope);
    let set = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::AsObjectSet {
        out: set,
        input: dealer,
    });
    Some(set)
}

/// Rule 608.2h. Only a read can consume last-known objects. Never expose
/// them as live recipients of a later tap, move or destruction.
pub(super) fn counted_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<Register> {
    let outer = std::mem::replace(&mut scope.past_read, true);
    let set = past_set(lowering, scope, objects);
    scope.past_read = outer;
    set
}

fn past_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<Register> {
    if let Some(members) = super::event_members::all(lowering, scope, objects) {
        return Ok(members);
    }
    if let Some(attached) = super::attachment::of_source(lowering, scope, objects) {
        return attached.map(|set| match set {
            Objects::Set(set, _) => set,
            Objects::One(object) => object,
        });
    }
    if let Some(cards) = super::card_sets::read(lowering, scope, objects) {
        return cards;
    }
    if let Some(pick) = super::chance::drawn(scope, objects) {
        return Ok(pick.objects);
    }
    if let Some(departed) = super::recorded_moves::departures(scope, objects) {
        return Ok(departed);
    }
    if let Some(all) = super::any_zone::lower(lowering, scope, objects) {
        return all;
    }
    let (source, predicate) = if let ir::ObjectSet::Matching { objects, filter } = objects {
        (objects.as_ref(), Some(filter))
    } else {
        (objects, None)
    };
    if let Some(dealer) = replaced_dealer(lowering, scope, source) {
        let Some(predicate) = predicate else {
            return Ok(dealer);
        };
        // The body follows the prevention at once, so the source is the
        // object that dealt the damage.
        let filter = lowering.field("filter", |lowering| {
            filter::lower_filter(lowering, scope, predicate)
        })?;
        return select_matching(lowering, scope, dealer, 1, filter);
    }
    if let Some(paid) = super::payment_input::set(scope, source) {
        let Some(predicate) = predicate else {
            return Ok(paid);
        };
        let filter = lowering.field("filter", |lowering| {
            filter::last_known(lowering, scope, predicate)
        })?;
        return select_matching(lowering, scope, paid, MAXIMUM_BOUNDED_ITEMS, filter);
    }
    if let Some(filter) = predicate
        && let Some(set) = super::payment_input::matching(scope, source, filter)
    {
        return Ok(set);
    }
    if let Some(moved) = super::repeat_process::moved(lowering, scope, objects) {
        return moved;
    }
    if let Some(tested) = super::scan::tested(lowering, scope, objects) {
        return tested;
    }
    if let Some(filter) = predicate
        && let Some(set) = super::move_results::counted(lowering, scope, source, filter)
    {
        return set;
    }
    if let Some(sent) = super::recorded_moves::sent(lowering, scope, objects) {
        return sent;
    }
    if lowering.stack_activation
        && let Some(predicate) = predicate
        && let Some(set) = super::payment_input::random_discard(scope, source, predicate)
    {
        let filter = lowering.field("filter", |lowering| {
            filter::lower_filter(lowering, scope, predicate)
        })?;
        return select_matching(lowering, scope, set, 1, filter);
    }
    if lowering.random_discard_cost
        && matches!(
            source,
            ir::ObjectSet::CostObjects {
                payment: ir::PaymentRef::Activation,
                ..
            }
        )
    {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("card of a random discard cost"),
        ));
    }
    if let Some(set) = super::receipt::graveyard_set(scope, source, predicate.is_none()) {
        let Some(predicate) = predicate else {
            return Ok(set);
        };
        let filter = lowering.field("filter", |lowering| {
            filter::last_known(lowering, scope, predicate)
        })?;
        return select_matching(lowering, scope, set, MAXIMUM_BOUNDED_ITEMS, filter);
    }
    // The permanents that an exile took are read as they were before it
    // (rule 608.2h). No card replaces its own arrival in exile.
    let exiled = if let ir::ObjectSet::TransitionWhere {
        result,
        phase: ir::ObjectPhase::Before,
        from: Some(ir::EventZone::Battlefield) | None,
        to: Some(ir::EventZone::Exile),
    } = source
    {
        super::receipt::exiled(scope, result.0).then_some(result.0)
    } else {
        None
    };
    let before = if let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::Before,
    } = source
    {
        Some(result.0)
    } else {
        exiled
    };
    if let Some(result) = before {
        let noted = scope.destroyed.filter(|set| set.result == result);
        let (objects, maximum) = match noted {
            Some(set) => (set.objects, set.maximum),
            None => (
                super::receipt::departed(scope, result)
                    .or_else(|| super::performed::departed(scope, result, None))
                    .ok_or_else(|| {
                        let gap = NodeCapability::Engine(
                            "record of the objects that this instruction changed",
                        );
                        lowering.refuse("ObjectSet", source, gap)
                    })?,
                MAXIMUM_BOUNDED_ITEMS,
            ),
        };
        let Some(predicate) = predicate else {
            return Ok(objects);
        };
        let filter = lowering.field("filter", |lowering| {
            filter::last_known(lowering, scope, predicate)
        })?;
        return select_matching(lowering, scope, objects, maximum, filter);
    }
    if let Some(counted) = super::recorded_moves::counted(lowering, scope, objects) {
        return counted;
    }
    // "For each creature dealt damage this way": the test reads each one as
    // it is now, before state-based actions (rule 704.3).
    if let (ir::ObjectSet::Recorded(result), Some(filter)) = (source, predicate)
        && let Some(damaged) = super::performed::damaged(scope, result.0)
    {
        let filter = lowering.field("filter", |lowering| {
            filter::lower_filter(lowering, scope, filter)
        })?;
        return select_matching(lowering, scope, damaged, MAXIMUM_BOUNDED_ITEMS, filter);
    }
    let Objects::Set(set, _) = super::zone_groups::counted_objects(lowering, scope, objects)?
    else {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("set read of one object in this place"),
        ));
    };
    Ok(set)
}

/// Private inspection keeps the owner separate from the viewer. No
/// public set of the inspected cards is created (rules 401.2 and 402.3).
pub(super) enum Inspection {
    Hand(Register),
    LibraryTop(Register, u16),
}

pub(super) fn inspect_zone(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<Inspection> {
    if let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(owner),
                zone: ir::EventZone::Hand,
            },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Any,
    } = objects
    {
        return players::lower_player(lowering, scope, owner).map(Inspection::Hand);
    }
    if matches!(objects, ir::ObjectSet::Take { .. }) {
        let (owner, count) = library_prefix(lowering, objects)?;
        return Ok(Inspection::LibraryTop(
            players::lower_player(lowering, scope, owner)?,
            count,
        ));
    }
    Err(lowering.refuse(
        "ObjectSet",
        objects,
        NodeCapability::Engine("private look at these objects"),
    ))
}

/// The owner and size of an unfiltered top segment (rule 401.1).
pub(super) fn library_prefix<'a>(
    lowering: &mut Lowering,
    set: &'a ir::ObjectSet,
) -> Lowered<(&'a ir::PlayerRef, u16)> {
    prefix(set).map_err(|reason| lowering.refuse("ObjectSet", set, reason))
}

pub(super) fn prefix(set: &ir::ObjectSet) -> Result<(&ir::PlayerRef, u16), NodeCapability> {
    let ir::ObjectSet::Take {
        objects,
        count: ir::Expr::Constant(count),
        from: ir::SequenceEnd::Top,
    } = set
    else {
        return Err(NodeCapability::Engine(
            "cards of a sequence other than a fixed number from the top",
        ));
    };
    let player = super::library_counts::owner(objects)?;
    let Some(maximum) = u16::try_from(*count)
        .ok()
        .filter(|n| (1..=MAXIMUM_BOUNDED_ITEMS).contains(n))
    else {
        return Err(NodeCapability::Engine(
            "literal top count outside the bounded range",
        ));
    };
    Ok((player, maximum))
}

/// Classify a controller's top-library count without losing announced X.
pub(super) fn alternate_top_count(
    set: &ir::ObjectSet,
) -> Option<super::bindings::AlternateTopCount> {
    use super::bindings::AlternateTopCount;
    if let Ok((ir::PlayerRef::AbilityController, count)) = prefix(set) {
        return Some(AlternateTopCount::Fixed(count));
    }
    if let ir::ObjectSet::Take {
        objects,
        count: ir::Expr::AnnouncedX,
        from: ir::SequenceEnd::Top,
    } = set
        && matches!(
            objects.as_ref(),
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    zone: ir::EventZone::Library
                },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::Any
            }
        )
    {
        return Some(AlternateTopCount::AnnouncedX);
    }
    None
}

/// A bounded prefix of one library (rules 401.1 and 609.3). The
/// selector returns only the cards present when the instruction runs.
pub(super) fn take_library_top(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::ObjectSet,
) -> Lowered<(Objects, Register)> {
    let (player, count) = super::library_counts::split(lowering, set)?;
    // A later instruction must see the committed library order. A
    // multi-step producer needs an arrival receipt and a commit boundary.
    // The moves of all visits of a player loop are one event.
    if scope.extent != Extent::Whole
        && !super::take::own_zone_of_a_visit(scope, player)
        && !super::library_top::reads_committed(scope)
    {
        return Err(lowering.refuse(
            "ObjectSet",
            set,
            NodeCapability::Engine("library move sequence across steps"),
        ));
    }
    let owner = lowering.field("objects", |lowering| {
        lowering.field("scope", |lowering| {
            lowering.field("players", |lowering| {
                players::lower_player(lowering, scope, player)
            })
        })
    })?;
    let library = movement::resolve_region(scope, RegionKind::Library, Some(owner));
    let maximum = count.bound();
    let amount = match count {
        super::library_counts::TopCount::Fixed(count) => scope.emitter.constant(i64::from(count)),
        super::library_counts::TopCount::Computed(count) => lowering
            .field("count", |lowering| {
                super::values::nonnegative(lowering, scope, count)
            })?,
    };
    let cards = top_cards(scope, library, amount, maximum);
    Ok((Objects::Set(cards, maximum), owner))
}

pub(super) fn top_cards(
    scope: &mut Scope,
    library: Register,
    count: Register,
    maximum: u16,
) -> Register {
    scope.emitter.require(Capability::CandidateSelection);
    let cards = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out: cards,
        selector: SelectorKind::TopObjectsInRegion,
        inputs: vec![library, count],
        maximum,
    });
    cards
}

/// Every card of one graveyard (CR 404.1).
pub(super) fn whole_graveyard(
    lowering: &mut Lowering,
    scope: &mut Scope,
    owner: Register,
) -> Lowered<Register> {
    let selected = graveyard_filter(lowering, scope, &ir::ObjectFilter::Any)?;
    select_region(lowering, scope, Region::Graveyard(owner), selected)
}

/// Only characteristics that describe the actual card in this region.
/// A battlefield controller, tapped state or last known power is not
/// a characteristic of a card in a graveyard.
pub(super) fn graveyard_filter(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
) -> Lowered<filter::Filter> {
    // The program selects the cards, so it can supply the object whose name
    // they share and its source, and ask how each card arrived this turn.
    let reads = filter::Reads {
        names: true,
        source: true,
        arrivals: true,
        card_subtypes: true,
        computed: true,
        ..filter::Reads::default()
    };
    let lowered = filter::lower_reading(lowering, scope, reads, filter)?;
    // A static value is computed with the characteristics, and its query
    // reads what layers 1 to 5 settle. A program reads every fact of a
    // card.
    let every_fact = !scope.static_value;
    if let Some(predicate) = &lowered.predicate {
        // Power and toughness are read from a card that the description
        // also requires to be a creature card (rule 208.1).
        let creature_numbers =
            every_fact && super::card_choice::holds_on_cards(predicate, false, |_| true);
        let mut valid = true;
        predicate.visit(&mut |atom| {
            valid &= in_every_graveyard_query(atom)
                || every_fact && on_a_graveyard_card(atom)
                || !every_fact && settled_on_a_card(atom)
                || creature_numbers
                    && matches!(
                        atom,
                        ObjectPredicate::Compare {
                            number: ObjectNumber::Power
                                | ObjectNumber::Toughness
                                | ObjectNumber::PowerPlusToughness,
                            ..
                        }
                    );
        });
        if !valid {
            return Err(lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Engine("fact that a graveyard card does not hold"),
            ));
        }
    }
    Ok(lowered)
}

fn in_every_graveyard_query(atom: &ObjectPredicate) -> bool {
    matches!(
        atom,
        ObjectPredicate::All(_)
            | ObjectPredicate::Any(_)
            | ObjectPredicate::Not(_)
            | ObjectPredicate::CardTypes(_)
            | ObjectPredicate::Supertype(_)
            | ObjectPredicate::Subtype(_)
            | ObjectPredicate::CardName(_)
            | ObjectPredicate::CountsAsNamed(_)
            | ObjectPredicate::KeywordFamily(_)
            | ObjectPredicate::Shares { .. }
            | ObjectPredicate::InSet { .. }
    )
}

/// The facts of a card that layers 1 to 5 settle and that a static value
/// reads beside the common ones: its colors, mana value and identity.
fn settled_on_a_card(atom: &ObjectPredicate) -> bool {
    matches!(
        atom,
        ObjectPredicate::Colors(_)
            | ObjectPredicate::Colorless
            | ObjectPredicate::SameObject(_)
            | ObjectPredicate::Compare {
                number: ObjectNumber::ManaValue | ObjectNumber::ColorCount,
                ..
            }
    )
}

/// The facts of a card in any zone, and how it arrived this turn. A card
/// that is not a creature card has no power to compare with a bound.
fn on_a_graveyard_card(atom: &ObjectPredicate) -> bool {
    if let ObjectPredicate::State(fact) = atom {
        return matches!(
            fact,
            ObjectStateFact::PutIntoGraveyardThisTurn
                | ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn
                | ObjectStateFact::MilledThisTurn
                | ObjectStateFact::DiscardedThisTurn
                | ObjectStateFact::PutIntoGraveyardFromLibraryThisTurn
                | ObjectStateFact::HasAdventure
        );
    }
    if let ObjectPredicate::CompareInput { number, .. } = atom {
        return matches!(number, ObjectNumber::ManaValue | ObjectNumber::ColorCount);
    }
    super::card_choice::on_a_card(atom)
}

/// Use the same predicate for one graveyard or all graveyards (CR 404.1).
pub(super) fn graveyard_cards(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    filter: &ir::ObjectFilter,
) -> Lowered<Register> {
    let selected = lowering.field("filter", |lowering| {
        graveyard_filter(lowering, scope, filter)
    })?;
    let owner = if matches!(players, ir::PlayerSet::All) {
        None
    } else {
        Some(lowering.field("scope", |lowering| {
            players::lower_single_player(lowering, scope, players)
        })?)
    };
    let region = owner.map_or(Region::AllGraveyards, Region::Graveyard);
    select_region(lowering, scope, region, selected)
}

/// Lower the same battlefield domain for a selection or a direct count.
pub(super) fn zone_filter(
    lowering: &mut Lowering,
    scope: &mut Scope,
    zone: &ir::ZoneScope,
    kind: &ir::ObjectKind,
    filter: &ir::ObjectFilter,
) -> Lowered<filter::Filter> {
    let controllers = match zone {
        ir::ZoneScope::Shared(ir::EventZone::Battlefield) => Ok(None),
        ir::ZoneScope::Players {
            zone: ir::EventZone::Battlefield,
            players,
        } => Ok(Some(players)),
        ir::ZoneScope::Shared(_) | ir::ZoneScope::Players { .. } => {
            Err(lowering.field("scope", |lowering| {
                lowering.refuse(
                    "ZoneScope",
                    zone,
                    NodeCapability::Engine("objects of another zone for this instruction"),
                )
            }))
        }
    };
    // Outside the battlefield the zone is the reason, not the kind of object.
    let kind = match kind {
        ir::ObjectKind::Permanent | ir::ObjectKind::Any => Ok(()),
        ir::ObjectKind::Spell | ir::ObjectKind::Card | ir::ObjectKind::Ability => {
            if controllers.is_ok() {
                Err(lowering.field("kind", |lowering| {
                    lowering.refuse(
                        "ObjectKind",
                        kind,
                        NodeCapability::Engine("cards or spells among battlefield permanents"),
                    )
                }))
            } else {
                Ok(())
            }
        }
    };
    let reads = filter::Reads {
        zone: false,
        exile: false,
        source: true,
        names: true,
        card_subtypes: false,
        live_permanents: true,
        computed: true,
        arrivals: false,
        stack: false,
        on_stack: false,
        spell_or_permanent: false,
        spell_target: false,
        controlled_target: false,
        caster_is_controller: false,
        target: false,
        rule_numbers: false,
        rule_bounds: false,
        attached: false,
    };
    let filter = filter::lower_scoped_filter(lowering, scope, controllers?, reads, filter);
    kind?;
    filter
}

/// A controller aggregate already filters the battlefield by controller
/// and, for a typed count, by card type. No other restriction may be lost.
pub(super) fn aggregate_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    required_type: Option<crate::PermanentType>,
) -> Lowered<Register> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("number of one player over this set"),
        )
    };
    let ir::ObjectSet::Zone {
        scope: zone,
        kind,
        filter,
    } = objects
    else {
        return Err(refuse(lowering));
    };
    if scope.loop_player.is_some() || scope.acting_player.is_some() {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Slot("nested aggregate"),
        ));
    }
    let selection = zone_filter(lowering, scope, zone, kind, filter)?;
    let Some(predicate) = selection.predicate else {
        return Err(refuse(lowering));
    };
    let controller = ObjectPredicate::ControlledBy(0);
    if let Some(kind) = required_type {
        let card_type = ObjectPredicate::CardTypes(kind.runtime_bit());
        let ObjectPredicate::All(members) = predicate else {
            return Err(refuse(lowering));
        };
        if members.len() != 2 || !members.contains(&controller) || !members.contains(&card_type) {
            return Err(refuse(lowering));
        }
    } else if predicate != controller {
        return Err(refuse(lowering));
    }
    let inputs = filter::registers(lowering, scope, selection.inputs)?;
    let [player] = inputs.as_slice() else {
        return Err(refuse(lowering));
    };
    Ok(*player)
}

pub(super) fn in_region(
    scope: &mut Scope,
    set: Register,
    maximum: u16,
    kind: RegionKind,
) -> Register {
    let region = movement::resolve_region(scope, kind, None);
    in_resolved_region(scope, set, maximum, region)
}

/// Intersect the bounded input with the region without enumerating its cards.
pub(super) fn in_resolved_region(
    scope: &mut Scope,
    set: Register,
    maximum: u16,
    region: Register,
) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectsInSetInRegion,
        inputs: vec![set, region],
        maximum,
    });
    out
}

/// Only a conjunct may narrow the candidate set. Moving a membership
/// test outside a negation or disjunction would lose legal objects.
fn membership(filter: &ir::ObjectFilter) -> Option<(&ir::ObjectSet, ir::ObjectFilter)> {
    use ir::ObjectFilter::{AllOf, Any, InSet};
    let AllOf(filters) = filter else {
        return if let InSet(set) = filter {
            Some((set, Any))
        } else {
            None
        };
    };
    let (index, set) = filters.iter().enumerate().find_map(|(i, part)| {
        if let InSet(set) = part {
            Some((i, set))
        } else {
            None
        }
    })?;
    let mut rest = filters.clone();
    rest.remove(index);
    let rest = match rest.as_slice() {
        [] => Any,
        [only] => only.clone(),
        _ => AllOf(rest),
    };
    Some((set, rest))
}

/// The permanents on the battlefield that satisfy a filter, in one bounded
/// set. A player-scoped battlefield names the permanents those players
/// control.
fn zone_objects(
    lowering: &mut Lowering,
    scope: &mut Scope,
    zone: &ir::ZoneScope,
    kind: &ir::ObjectKind,
    filter: &ir::ObjectFilter,
) -> Lowered<Register> {
    if let Some(selected) =
        super::combat_objects::defender_permanents(lowering, scope, zone, kind, filter)
    {
        return selected;
    }
    // The deployed printing selector consumes an already selected set. Peel
    // one positive conjunct here; disjunctions and negations remain refused.
    if let ir::ObjectFilter::AllOf(parts) = filter
        && let Some(index) = parts
            .iter()
            .position(|part| matches!(part, ir::ObjectFilter::NameFirstPrintedIn(..)))
    {
        let expansion = super::vocabulary::original_expansion(&parts[index]).ok_or_else(|| {
            lowering.refuse(
                "ObjectFilter",
                &parts[index],
                NodeCapability::Engine("no expansion code for this first printing"),
            )
        })?;
        let raw = i64::try_from(expansion.raw()).map_err(|_| {
            lowering.refuse(
                "ObjectFilter",
                &parts[index],
                NodeCapability::Engine("no expansion code for this first printing"),
            )
        })?;
        let mut rest = parts.clone();
        rest.remove(index);
        let rest = ir::ObjectFilter::AllOf(rest);
        let selected = zone_objects(lowering, scope, zone, kind, &rest)?;
        let code = scope.emitter.constant(raw);
        let out = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.push(Operation::Select {
            out,
            selector: SelectorKind::ObjectsInSetWithOriginalExpansion,
            inputs: vec![selected, code],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        return Ok(out);
    }
    // A group of damage proposals returns no result. The filter below then
    // reads the damaged permanents from the running total.
    if let Some((result, rest)) = super::damage_results::dealt(filter)
        && let Some(damaged) = super::damage_results::damaged(scope, result)
    {
        let filter = zone_filter(lowering, scope, zone, kind, &rest)?;
        let present = in_region(
            scope,
            damaged,
            MAXIMUM_BOUNDED_ITEMS,
            RegionKind::Battlefield,
        );
        return select_matching(lowering, scope, present, MAXIMUM_BOUNDED_ITEMS, filter);
    }
    // Membership restricts the candidate set itself. Keep the identities
    // selected at the start of resolution and recheck the zone and all
    // remaining predicates at the instruction that uses them (608.2b–c).
    if let Some((set, rest)) = membership(filter) {
        let filter = zone_filter(lowering, scope, zone, kind, &rest)?;
        let (set, maximum) = lower_objects(lowering, scope, set)?.into_set(scope);
        let present = in_region(scope, set, maximum, RegionKind::Battlefield);
        return select_matching(lowering, scope, present, maximum, filter);
    }
    let history = super::object_history::tapped_for_event_subject(filter);
    let subject = if history.is_some() {
        Some(
            scope
                .bindings
                .departed_subject(&mut scope.emitter)
                .ok_or_else(|| {
                    lowering.refuse(
                        "ObjectFilter",
                        filter,
                        NodeCapability::Engine(
                            "no record of the objects tapped for a subject that did not leave",
                        ),
                    )
                })?,
        )
    } else {
        None
    };
    let filter = zone_filter(lowering, scope, zone, kind, history.unwrap_or(filter))?;
    let selected = select_region(lowering, scope, Region::Battlefield, filter)?;
    let Some(subject) = subject else {
        return Ok(selected);
    };
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectsInSetTappedForAbilityThisTurn,
        inputs: vec![selected, subject],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Region {
    Battlefield,
    Graveyard(Register),
    Hand(Register),
    Library(Register),
    AllGraveyards,
    /// The graveyards of a set of players.
    GraveyardsOf(Register),
    AllHands,
    Exile,
    Command,
}

pub(super) fn select_region(
    lowering: &mut Lowering,
    scope: &mut Scope,
    region: Region,
    filter: filter::Filter,
) -> Lowered<Register> {
    let (selector, source) = match region {
        Region::Battlefield => (
            SelectorKind::ObjectsInRegion,
            movement::resolve_region(scope, RegionKind::Battlefield, None),
        ),
        Region::Graveyard(owner) => (
            SelectorKind::ObjectsInRegion,
            movement::resolve_region(scope, RegionKind::Graveyard, Some(owner)),
        ),
        Region::Hand(owner) => (
            SelectorKind::ObjectsInRegion,
            movement::resolve_region(scope, RegionKind::Hand, Some(owner)),
        ),
        Region::Library(owner) => (
            SelectorKind::ObjectsInRegion,
            movement::resolve_region(scope, RegionKind::Library, Some(owner)),
        ),
        Region::Exile => (
            SelectorKind::ObjectsInRegion,
            movement::resolve_region(scope, RegionKind::Exile, None),
        ),
        Region::Command => (
            SelectorKind::ObjectsInRegion,
            movement::resolve_region(scope, RegionKind::Command, None),
        ),
        Region::GraveyardsOf(players) => {
            scope.emitter.require(Capability::RegionQuery);
            (SelectorKind::ObjectsInGraveyardsOfPlayers, players)
        }
        Region::AllGraveyards => {
            scope.emitter.require(Capability::RegionQuery);
            (
                SelectorKind::ObjectsInGraveyardsOfPlayers,
                players::turn_order(scope),
            )
        }
        Region::AllHands => {
            scope.emitter.require(Capability::RegionQuery);
            (
                SelectorKind::ObjectsInHandsOfPlayers,
                players::turn_order(scope),
            )
        }
    };
    let candidates = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: candidates,
        selector,
        inputs: vec![source],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    select_matching(lowering, scope, candidates, MAXIMUM_BOUNDED_ITEMS, filter)
}

pub(super) fn select_matching(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: Register,
    maximum: u16,
    filter: filter::Filter,
) -> Lowered<Register> {
    let Some(predicate) = filter.predicate else {
        return Ok(objects);
    };
    let inputs = filter::registers(lowering, scope, filter.inputs)?;
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::SelectMatching {
        out,
        objects,
        predicate,
        inputs,
        maximum,
    });
    Ok(out)
}

/// An object set that names exactly one object.
pub fn lower_single_object(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<Register> {
    if let ir::ObjectSet::One(object) = objects {
        return lowering.field("One", |lowering| lower_object(lowering, scope, object));
    }
    if let ir::ObjectSet::Targets(slot) = objects {
        if let Some(target) = scope.bindings.sole_target(slot.0) {
            return Ok(target.register);
        }
        // "Up to one target" is a set of at most one.
        if let Some(group) = scope.bindings.group(slot.0)
            && group.maximum == 1
        {
            return Ok(super::object_refs::sole(scope, group.objects));
        }
    }
    // A slot that announces a group holds a set. Without one, the refused
    // announcement left no target to read.
    let gap = if let ir::ObjectSet::Targets(slot) = objects
        && scope.bindings.group(slot.0).is_some()
    {
        NodeCapability::Engine("one action on a group of announced targets")
    } else {
        super::object_domain::gap(objects)
    };
    Err(lowering.refuse("ObjectSet", objects, gap))
}

/// One damage recipient, as the common target value a damage proposal reads.
pub fn lower_single_recipient(
    lowering: &mut Lowering,
    scope: &mut Scope,
    recipients: &ir::Recipients,
) -> Lowered<Register> {
    let register = match recipients {
        ir::Recipients::Target { slot, index } => scope
            .bindings
            .target(slot.0, *index)
            .map(|target| target.register)
            .or_else(|| super::fixed_group::member(scope, slot.0, *index))
            .ok_or_else(|| {
                let gap = NodeCapability::Engine("a target that this frame does not hold");
                lowering.refuse("Recipients", recipients, gap)
            }),
        ir::Recipients::Targets(slot)
        | ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index: 0 }))
            if may_name(lowering, slot.0) =>
        {
            Ok(name_rider_target(lowering, scope, slot.0))
        }
        ir::Recipients::Targets(slot) => match scope.bindings.sole_target(slot.0) {
            Some(target) => Ok(target.register),
            None => match scope
                .bindings
                .group(slot.0)
                .filter(|group| group.maximum == 1)
            {
                Some(group) => Ok(super::object_refs::sole(scope, group.objects)),
                None => Err(lowering.refuse(
                    "Recipients",
                    recipients,
                    NodeCapability::Engine("one recipient from a group of targets"),
                )),
            },
        },
        ir::Recipients::Players(players) => lowering.field("Players", |lowering| {
            players::lower_single_player(lowering, scope, players)
        }),
        ir::Recipients::Objects(objects) => lowering.field("Objects", |lowering| {
            lower_single_object(lowering, scope, objects)
        }),
        ir::Recipients::AttackedBy(attacker) => lowering.field("AttackedBy", |lowering| {
            attacked_recipient(lowering, scope, attacker)
        }),
        ir::Recipients::Union(..) => {
            let gap = NodeCapability::Engine("one effect on a union of recipients");
            Err(lowering.refuse("Recipients", recipients, gap))
        }
        ir::Recipients::Chosen => Err(lowering.refuse(
            "Recipients",
            recipients,
            NodeCapability::Engine("recipient chosen on resolution"),
        )),
        ir::Recipients::DamagedByEvent => Err(lowering.refuse(
            "Recipients",
            recipients,
            NodeCapability::Engine("permanent or player that the event damaged"),
        )),
    }?;
    Ok(as_target(scope, register))
}

/// "The player or planeswalker it's attacking" (rules 508.4 and 608.2h). The
/// register holds no value when the attacker attacks neither, and the
/// instruction that reads it does nothing for that recipient.
fn attacked_recipient(
    lowering: &mut Lowering,
    scope: &mut Scope,
    attacker: &ir::ObjectRef,
) -> Lowered<Register> {
    let attacker = super::object_refs::known(lowering, scope, attacker)?;
    let out = scope.emitter.register(ValueType::Target);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: vizier_rules::QueryKind::AttackedRecipient,
        inputs: vec![attacker],
    });
    Ok(out)
}

/// Convert a player or object register into the common target value.
pub fn as_target(scope: &mut Scope, input: Register) -> Register {
    if input.value_type == ValueType::Target {
        return input;
    }
    let out = scope.emitter.register(ValueType::Target);
    scope.emitter.push(Operation::AsTarget { out, input });
    out
}

/// The only member after a choice or move (400.7). An earlier
/// incarnation or a reference into a different result cannot alias it.
pub(crate) fn after_singleton(object: &ir::ObjectRef, result: u32) -> bool {
    matches!(object, ir::ObjectRef::Result {
        result: produced, index: 0, phase: ir::ObjectPhase::After
    } if produced.0 == result)
}

/// The outer type and the aggregate's domain must describe exactly the
/// same pool. Comparing power to a minimum in another set is a join.
fn least_power_domain(filter: &ir::ObjectFilter) -> Option<&ir::ObjectSet> {
    use ir::ObjectFilter as F;
    use oracle_ir_grammar::model::mtg_types::CardType::Creature;
    let F::AllOf(parts) = filter else { return None };
    let ([F::CardType(Creature), property] | [property, F::CardType(Creature)]) = parts.as_slice()
    else {
        return None;
    };
    let F::Property {
        property: ir::Property::Power,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value:
                    ir::Expr::Aggregate {
                        aggregation: ir::Aggregation::Minimum,
                        property: ir::Property::Power,
                        objects,
                    },
            },
    } = property
    else {
        return None;
    };
    matches!(
        objects.as_ref(),
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: F::CardType(Creature),
        }
    )
    .then_some(objects.as_ref())
}

#[cfg(test)]
#[path = "objects_target_identity_tests.rs"]
mod target_identity_tests;

#[test]
fn original_printing_filter_refuses_unsupported_or_negated_printings() {
    for filter in [
        serde_json::json!({"kind":"AllOf","args":[{"kind":"NameFirstPrintedIn","args":"Homelands"}]}),
        serde_json::json!({"kind":"Not","args":{"kind":"NameFirstPrintedIn","args":"Antiquities"}}),
    ] {
        let set: ir::ObjectSet = serde_json::from_value(serde_json::json!({"kind":"Zone","args":{
            "scope":{"Shared":"Battlefield"}, "kind":"Permanent", "filter":filter
        }}))
        .unwrap();
        assert!(lower_objects(&mut Lowering::default(), &mut Scope::default(), &set).is_err());
    }
}

/// The deployed active-player characteristic count has exactly these
/// operands: nontoken permanents of the source's chosen color, controlled
/// by the player whose turn it is.
pub(super) fn active_player_chosen_color_nontokens(objects: &ir::ObjectSet) -> bool {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects
    else {
        return false;
    };
    filters.len() == 3
        && filters.iter().any(|filter| matches!(filter, ir::ObjectFilter::Chosen(ir::ValueKind::Color)))
        && filters.iter().any(|filter| matches!(filter, ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::EventSubject))))
        && filters.iter().any(|filter| matches!(filter, ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::Token)))
}
/// The exact Aura incarnation associated with the departed event subject.
#[derive(Clone, Copy)]
pub(super) struct DepartedHostAura;

pub(super) fn departed_host_aura(objects: &ir::ObjectSet) -> Option<DepartedHostAura> {
    if let ir::ObjectSet::One(ir::ObjectRef::AuraAfterEnchantedLeft { aura, host }) = objects
        && matches!(aura.as_ref(), ir::ObjectRef::Source)
        && matches!(host.as_ref(), ir::ObjectRef::EventSubject)
    {
        Some(DepartedHostAura)
    } else {
        None
    }
}
/// The choice that `objects` names as "the chosen card": the set that it
/// selected, or the one object that it states as its result. A choice moves
/// nothing, so that result is the object as it was chosen (CR 400.7).
pub(super) fn chosen_result(objects: &ir::ObjectSet) -> Option<u32> {
    if let ir::ObjectSet::One(ir::ObjectRef::Result {
        result,
        phase: ir::ObjectPhase::After,
        index: 0,
    }) = objects
    {
        return Some(result.0);
    }
    selected_result(objects)
}

/// A later instruction can consume only the exact set selected earlier.
pub(super) fn selected_result(objects: &ir::ObjectSet) -> Option<u32> {
    if let ir::ObjectSet::Selected(result) = objects {
        Some(result.0)
    } else {
        None
    }
}

fn select_attached_host(
    lowering: &mut Lowering,
    scope: &mut Scope,
    attachment: &ir::ObjectRef,
) -> Lowered<Objects> {
    // The triggered resolution binds this target to the Aura's current
    // or last-known host. It must be live for the outer relation.
    if scope.resolution != super::bindings::Resolution::Triggered
        || scope.extent != Extent::Whole
        || !scope.bindings.has_source()
        || scope.bindings.announces()
    {
        return Err(lowering.refuse(
            "ObjectRef",
            attachment,
            NodeCapability::Binding("live source attachment"),
        ));
    }
    let live_host = scope.emitter.parameter(ValueType::Target);
    let host = scope.emitter.register(ValueType::Object);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: host,
        kind: vizier_rules::QueryKind::TargetObject,
        inputs: vec![live_host],
    });
    let relation = scope
        .emitter
        .constant(vizier_rules::ObjectRelationKind::Attachment.runtime_tag());
    let selected = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: selected,
        selector: SelectorKind::RelatedObjectsOfObject,
        inputs: vec![host, relation],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    scope.uses_attached_object = true;
    Ok(Objects::Set(selected, MAXIMUM_BOUNDED_ITEMS))
}

#[cfg(test)]
#[path = "objects_source_damage_history_tests.rs"]
mod source_damage_history_tests;

mod attack_sets;
pub(super) use attack_sets::{
    active_player_creatures, declaration_nonattackers, global_attack_history_selection,
    registered_turn_nonattackers,
};

/// Read the predicate for cards in the ability controller's hand.
pub(super) fn controller_hand_filter(objects: &ir::ObjectSet) -> Option<&ir::ObjectFilter> {
    if let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Card,
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                zone: ir::EventZone::Hand,
            },
        filter,
    } = objects
    {
        Some(filter)
    } else {
        None
    }
}

/// A count of objects in the after-state of a particular transition.
pub(super) fn entry_exile_receipt(expr: &ir::Expr, creature: bool) -> Option<u32> {
    let ir::Expr::CountObjects(objects) = expr else {
        return None;
    };
    let ir::ObjectSet::Matching { objects, filter } = objects.as_ref() else {
        return None;
    };
    let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::After,
    } = objects.as_ref()
    else {
        return None;
    };
    let exile = |filter: &ir::ObjectFilter| {
        matches!(
            filter,
            ir::ObjectFilter::InZone(ir::ZoneScope::Shared(ir::EventZone::Exile))
        )
    };
    let valid = if creature {
        if let ir::ObjectFilter::AllOf(filters) = filter {
            filters.len() == 2
                && filters.iter().any(exile)
                && filters.iter().any(|f| {
                    matches!(
                        f,
                        ir::ObjectFilter::CardType(
                            oracle_ir_grammar::model::mtg_types::CardType::Creature
                        )
                    )
                })
        } else {
            false
        }
    } else {
        exile(filter)
    };
    valid.then_some(result.0)
}

#[cfg(test)]
#[path = "objects_returned_card_receipt_tests.rs"]
mod returned_card_receipt_tests;

/// Controller's top X cards, before a private observation.
pub(super) fn controller_top_x(objects: &ir::ObjectSet) -> bool {
    matches!(objects, ir::ObjectSet::Take { objects, count: ir::Expr::AnnouncedX, from: ir::SequenceEnd::Top }
        if matches!(objects.as_ref(), ir::ObjectSet::Zone { kind: ir::ObjectKind::Card, filter: ir::ObjectFilter::Any, scope: ir::ZoneScope::Players { players: ir::PlayerSet::One(ir::PlayerRef::AbilityController), zone: ir::EventZone::Library } }))
}

pub(super) fn observed_in_library(objects: &ir::ObjectSet) -> Option<u32> {
    if let ir::ObjectSet::InZone {
        objects,
        zone: ir::EventZone::Library,
    } = objects
        && let ir::ObjectSet::Observed(result) = objects.as_ref()
    {
        return Some(result.0);
    }
    None
}

pub(super) fn observed_library_remainder(objects: &ir::ObjectSet) -> Option<(u32, u32)> {
    let ir::ObjectSet::InZone {
        objects,
        zone: ir::EventZone::Library,
    } = objects
    else {
        return None;
    };
    let ir::ObjectSet::Difference { objects, excluding } = objects.as_ref() else {
        return None;
    };
    let ir::ObjectSet::Observed(observed) = objects.as_ref() else {
        return None;
    };
    let excluded = if let ir::ObjectSet::Union(parts) = excluding.as_ref() {
        let [only] = parts.as_slice() else {
            return None;
        };
        only
    } else {
        excluding.as_ref()
    };
    let ir::ObjectSet::Selected(selected) = excluded else {
        return None;
    };
    Some((observed.0, selected.0))
}

#[cfg(test)]
#[path = "objects_declaration_nonattacker_tests.rs"]
mod declaration_nonattacker_tests;

#[path = "spent_x_choice.rs"]
mod spent_x_choice;
pub(super) use spent_x_choice::spent_x_creature_choice;
#[path = "created_tokens.rs"]
mod created_tokens;

/// Resolve the independent candidate-set operand of an enchantment choice.
pub(super) fn enchantable_creatures(objects: &ir::ObjectSet) -> bool {
    objects
        .battlefield_filter()
        .is_some_and(super::filter::enchantable_creature)
}

/// An arrival reference is tied to a specific move receipt and zone.
pub(super) fn battlefield_arrival(object: &ir::ObjectRef) -> Option<u32> {
    if let ir::ObjectRef::MoveArrivalAt {
        result,
        zone: ir::EventZone::Battlefield,
    } = object
    {
        Some(result.0)
    } else {
        None
    }
}

/// One object, or one target, as a set.
pub(super) fn singleton(scope: &mut Scope, object: Register) -> Option<Register> {
    let object = if object.value_type == ValueType::Target {
        scope.emitter.require(Capability::StateQuery);
        let out = scope.emitter.register(ValueType::Object);
        scope.emitter.read_property(
            object,
            Operation::Query {
                out,
                kind: QueryKind::TargetObject,
                inputs: vec![object],
            },
        );
        out
    } else if object.value_type == ValueType::Object {
        object
    } else {
        return None;
    };
    let set = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::AsObjectSet {
        out: set,
        input: object,
    });
    Some(set)
}
