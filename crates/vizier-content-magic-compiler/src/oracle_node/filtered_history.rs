//! One read of this turn's recorded events: "if a creature entered the
//! battlefield under your control this turn", "if you've cast another spell
//! this turn", "the number of tokens you created this turn", "if you attacked
//! with two or more creatures this turn" (rules 603.10a, 608.2h and 608.2i).
//!
//! An event names what happened and who did it, a predicate on the object as
//! the event recorded it, and a measure makes the number. One engine query
//! answers all three in one pass over the facts of the turn.

#![forbid(clippy::wildcard_enum_match_arm)]
use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, HistoryEvent, HistoryMoveQuery, HistoryReduction, HistoryZone,
    IntegerComparison, ObjectNumber, ObjectPredicate, Operation, ProposalKind, QueryKind, Register,
    ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::filter;

/// The events a history event names and the objects it admits.
struct Counted<'a> {
    event: HistoryEvent,
    objects: &'a ir::ObjectFilter,
    /// Who did it: the caster of a spell, the creator of a token or the
    /// player who sacrificed.
    actor: Option<ir::ObjectFilter>,
}

/// The number that `measure` makes from this turn's events that `event` names.
pub(super) fn count(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    event: &ir::EventSpec,
    measure: &ir::HistoryMeasure,
) -> Lowered<Register> {
    let Some(counted) = counted(event) else {
        return Err(lowering.refuse("Expr", expr, NodeCapability::Engine("record of this event")));
    };
    let Some(reduction) = reduction(measure) else {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("this measure of a recorded event"),
        ));
    };
    let casts = casts(counted.event);
    // A read can precede the commit of an earlier instruction of this
    // program, so no such instruction may make a counted move. No instruction
    // declares an attacker (rule 508.4).
    let counted_event = counted.event;
    if counted_event != HistoryEvent::Attack
        && !scope.emitter.reading_initial_state()
        && !scope.emitter.top_level().is_some_and(|earlier| {
            earlier.iter().all(|one| {
                // A draw or a discard casts no spell.
                moves_nothing(one, casts)
                    || (casts || draws_and_discards_apart(counted_event)) && draws_or_discards(one)
            })
        })
    {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("history read after an earlier instruction"),
        ));
    }
    let refused = |lowering: &mut Lowering, gap: &'static str| {
        lowering.refuse("Expr", expr, NodeCapability::Engine(gap))
    };
    emit(lowering, scope, &refused, counted, reduction, None)
}

/// The place of the spell in `spell` among this turn's casts of `spells` by
/// `by`, counted from one (rule 601.2i). Zero is a spell that is not one of
/// them. The order of the casts is a fact of the record, so a later cast does
/// not change it.
pub(super) fn cast_position(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (spells, by): (&ir::ObjectFilter, Option<&ir::PlayerSet>),
    spell: Register,
) -> Lowered<Register> {
    let counted = Counted {
        event: HistoryEvent::Move {
            from: None,
            to: Some(HistoryZone::Stack),
            except: None,
        },
        objects: spells,
        actor: by.map(|by| ir::ObjectFilter::ControlledBy(by.clone())),
    };
    let refused = |lowering: &mut Lowering, gap: &'static str| {
        lowering.refuse("ObjectFilter", spells, NodeCapability::Engine(gap))
    };
    emit(
        lowering,
        scope,
        &refused,
        counted,
        HistoryReduction::Position,
        Some(spell),
    )
}

/// "If it's the second creature spell you cast this turn": whether `filter`
/// is an ordinal of the casts of this turn and the spell in `spell` has it.
/// `None` is another filter.
pub(super) fn cast_ordinal_test(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
    spell: Register,
) -> Option<Lowered<Register>> {
    let ir::ObjectFilter::NthCast {
        ordinal: ir::Expr::Constant(ordinal @ 1..),
        spells,
        by,
        scope: ir::CastScope::Turn,
    } = filter
    else {
        return None;
    };
    Some(lowering.field("filter", |lowering| {
        let place = cast_position(lowering, scope, (spells, by.as_ref()), spell)?;
        let ordinal = scope.emitter.constant(*ordinal);
        let holds = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::CompareInt {
            out: holds,
            left: place,
            right: ordinal,
            comparison: IntegerComparison::Equal,
        });
        Ok(holds)
    }))
}

fn is_you(players: &ir::PlayerSet) -> bool {
    matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    )
}

/// Every cast of its caster but the first of this turn.
fn not_first(part: &ir::ObjectFilter) -> bool {
    let ir::ObjectFilter::Not(inner) = part else {
        return false;
    };
    matches!(
        inner.as_ref(),
        ir::ObjectFilter::NthCast {
            ordinal: ir::Expr::Constant(1),
            spells,
            by,
            scope: ir::CastScope::Turn,
        } if matches!(spells.as_ref(), ir::ObjectFilter::Any)
            && by.as_ref().is_none_or(is_you)
    )
}

const fn casts(event: HistoryEvent) -> bool {
    matches!(
        event,
        HistoryEvent::Move {
            to: Some(HistoryZone::Stack),
            ..
        }
    )
}

type Refusal<'a> = dyn Fn(&mut Lowering, &'static str) -> super::context::Refused + 'a;

/// The query of the events that `counted` names. A position takes the register
/// of its spell as the last input.
fn emit(
    lowering: &mut Lowering,
    scope: &mut Scope,
    refused: &Refusal<'_>,
    mut counted: Counted<'_>,
    reduction: HistoryReduction,
    spell: Option<Register>,
) -> Lowered<Register> {
    let casts = casts(counted.event);
    let mut parts = Vec::new();
    conjuncts(counted.objects, &mut parts);
    // "Other than the first": the casts of one player less their first.
    let without_first =
        casts && reduction == HistoryReduction::Count && parts.iter().any(|part| not_first(part));
    if without_first {
        parts.retain(|part| !not_first(part) && !matches!(part, ir::ObjectFilter::Any));
        let you = matches!(
            &counted.actor,
            Some(ir::ObjectFilter::ControlledBy(players)) if is_you(players)
        );
        if !parts.is_empty() || !you {
            return Err(refused(
                lowering,
                "spells beside the first of another count",
            ));
        }
    }
    let mut members = Vec::new();
    for part in parts {
        if casts
            && let Some((by, zone)) = cast(part)
            && let HistoryEvent::Move { from, .. } = &mut counted.event
        {
            *from = from.or(zone);
            members.extend(by.map(|by| ir::ObjectFilter::ControlledBy(by.clone())));
        } else if casts && scope.spell_unrecorded && another(part) {
            // The spell being cast has no record yet (rule 601.2i).
        } else if let Some(member) = member(counted.event, part) {
            members.push(member);
        }
    }
    members.extend(counted.actor.take());
    let objects = match members.len() {
        0 => ir::ObjectFilter::Any,
        1 => members.remove(0),
        _ => ir::ObjectFilter::AllOf(members),
    };
    let moves = HistoryMoveQuery {
        event: counted.event,
        reduction,
    };
    let lowered = lowering.field("event", |lowering| {
        filter::lower_reading(
            lowering,
            scope,
            filter::Reads {
                source: true,
                card_subtypes: true,
                zone: false,
                exile: false,
                names: false,
                computed: false,
                arrivals: false,
                stack: false,
                on_stack: false,
                spell_or_permanent: false,
                caster_is_controller: false,
                target: false,
                rule_numbers: false,
            },
            &objects,
        )
    })?;
    if let Some(predicate) = &lowered.predicate {
        if !moves.answers(predicate) {
            return Err(refused(
                lowering,
                "characteristic that a move does not record",
            ));
        }
        if !records_controller(moves) && reads_controller(predicate) {
            return Err(refused(
                lowering,
                "record of the controller of a moved card",
            ));
        }
        // An attacker has one record a turn, so it cannot count the times
        // that one creature attacked.
        if moves.event == HistoryEvent::Attack && names_one(predicate) {
            return Err(refused(lowering, "record of each attack of one creature"));
        }
    }
    // A resolving spell names itself by its stack object.
    let inputs = lowered
        .inputs
        .into_iter()
        .map(|input| {
            if input == filter::Input::Source
                && let Some(spell) = scope.spell_source_count()
            {
                filter::Input::Register(spell)
            } else {
                input
            }
        })
        .gather::<Vec<_>>();
    let mut inputs = filter::registers(lowering, scope, inputs)?;
    inputs.extend(spell);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::CountMoves {
        out,
        moves,
        predicate: lowered.predicate,
        inputs,
    });
    if !without_first {
        return Ok(out);
    }
    let one = scope.emitter.constant(1);
    let rest = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedSubtractFloorZero {
        out: rest,
        left: out,
        right: one,
    });
    Ok(rest)
}

/// "The damage dealt to it this turn": all the damage dealt to one permanent,
/// by any source and of any kind (rule 120.3). The permanent is an announced
/// one, or one that left, whose identity its record keeps (rule 608.2h).
pub(super) fn damage_taken(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    damage: &ir::DamageEvent,
) -> Lowered<Register> {
    let ir::DamageEvent {
        kind: ir::DamageKind::Any,
        source_kind: ir::ObjectKind::Any,
        sources: ir::ObjectFilter::Any,
        recipients: ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(object)),
        grouping: ir::DamageGrouping::SourceRecipient,
        subject: ir::DamageSubject::Recipient,
    } = damage
    else {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("damage record of these sources or recipients"),
        ));
    };
    if !scope.emitter.reading_initial_state() {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("history read after an earlier instruction"),
        ));
    }
    // "It" of a trigger on the departure of the source is the source.
    let object = if scope.event_is_source && matches!(object, ir::ObjectRef::EventSubject) {
        &ir::ObjectRef::Source
    } else {
        object
    };
    let named = if let ir::ObjectRef::Target { slot, index } = object {
        let target = scope
            .bindings
            .target(slot.0, *index)
            .filter(|target| target.permanent)
            .map(|target| target.register)
            .ok_or_else(|| {
                lowering.refuse(
                    "ObjectRef",
                    object,
                    NodeCapability::Engine("history of a target that is no permanent"),
                )
            })?;
        let named = scope.emitter.register(ValueType::Object);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out: named,
            kind: QueryKind::TargetObject,
            inputs: vec![target],
        });
        named
    } else if matches!(object, ir::ObjectRef::Source | ir::ObjectRef::EventSubject) {
        super::object_refs::known(lowering, scope, object)?
    } else {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("damage record of these sources or recipients"),
        ));
    };
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CountMoves {
        out,
        moves: HistoryMoveQuery {
            event: HistoryEvent::DamageTaken,
            reduction: HistoryReduction::Amount,
        },
        predicate: Some(ObjectPredicate::SameObject(0)),
        inputs: vec![named],
    });
    Ok(out)
}

/// The number the measure makes from the recorded events.
fn reduction(measure: &ir::HistoryMeasure) -> Option<HistoryReduction> {
    match measure {
        ir::HistoryMeasure::Occurrences => Some(HistoryReduction::Count),
        ir::HistoryMeasure::Property(property, aggregation) => {
            let number = number(property)?;
            match aggregation {
                ir::Aggregation::Sum => Some(HistoryReduction::Total(number)),
                ir::Aggregation::Maximum => Some(HistoryReduction::Greatest(number)),
                ir::Aggregation::Minimum => None,
            }
        }
        ir::HistoryMeasure::Distinct(property) => {
            matches!(property, ir::DistinctProperty::CardTypes)
                .then_some(HistoryReduction::CardTypes)
        }
        ir::HistoryMeasure::TotalAmount
        | ir::HistoryMeasure::DistinctSources
        | ir::HistoryMeasure::MostFromOneSource
        | ir::HistoryMeasure::DistinctCauses => None,
    }
}

/// The characteristics that a recorded event keeps as numbers.
fn number(property: &ir::Property) -> Option<ObjectNumber> {
    match property {
        ir::Property::Power => Some(ObjectNumber::Power),
        ir::Property::Toughness => Some(ObjectNumber::Toughness),
        ir::Property::ManaValue => Some(ObjectNumber::ManaValue),
        ir::Property::ColorCount => Some(ObjectNumber::ColorCount),
        ir::Property::SpellX
        | ir::Property::BasePower
        | ir::Property::BaseToughness
        | ir::Property::Loyalty
        | ir::Property::Intensity
        | ir::Property::TotalPowerAndToughness
        | ir::Property::CreatureTypeCount
        | ir::Property::CardTypeCount
        | ir::Property::ColorSymbolCount
        | ir::Property::ExiledCount
        | ir::Property::CrewCount
        | ir::Property::SubtypeCount
        | ir::Property::SupertypeCount
        | ir::Property::ToxicValue
        | ir::Property::BushidoValue
        | ir::Property::RegenerationsThisTurn
        | ir::Property::GenericManaInCost
        | ir::Property::ManaColorsCouldProduce
        | ir::Property::CounterCount => None,
    }
}

/// Whether the predicate asks for one named object rather than excluding it.
fn names_one(predicate: &ObjectPredicate) -> bool {
    if let ObjectPredicate::All(members) | ObjectPredicate::Any(members) = predicate {
        return members.iter().any(names_one);
    }
    matches!(predicate, ObjectPredicate::SameObject(_))
}

/// Whether the instruction is a read, or an effect that records no move the
/// count reads. No proposal casts a spell. Damage, life, counters and tapping
/// move no object; a replaced draw can move cards (rule 614.6).
pub(super) fn moves_nothing(operation: &Operation, casts: bool) -> bool {
    if let Operation::ProposeEvent { kind, .. } | Operation::ProposeEventWithResult { kind, .. } =
        operation
    {
        return casts
            || matches!(
                kind,
                ProposalKind::Damage
                    | ProposalKind::LifeChange
                    | ProposalKind::CounterChange
                    | ProposalKind::TapState
            );
    }
    if let Operation::ApplyAction { kind, .. } = operation {
        return *kind == ActionKind::CreateContinuousEffect
            || casts && matches!(kind, ActionKind::DestroyObject | ActionKind::DestroyObjects);
    }
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        return then_operations
            .iter()
            .chain(else_operations)
            .all(|one| moves_nothing(one, casts));
    }
    matches!(
        operation,
        Operation::ConstInt { .. }
            | Operation::ConstBool { .. }
            | Operation::ConstDuration { .. }
            | Operation::ConstSubtype { .. }
            | Operation::LoadCapture { .. }
            | Operation::Capture { .. }
            | Operation::Query { .. }
            | Operation::ResolveRegion { .. }
            | Operation::Select { .. }
            | Operation::SelectMatching { .. }
            | Operation::CountMoves { .. }
            | Operation::AggregateObjects { .. }
            | Operation::AsObjectSet { .. }
            | Operation::AsTarget { .. }
            | Operation::ValidateTarget { .. }
            | Operation::CheckedSubtractFloorZero { .. }
            | Operation::CheckedAdd { .. }
            | Operation::CheckedSubtract { .. }
            | Operation::CheckedMultiply { .. }
            | Operation::CheckedDivide { .. }
            | Operation::CheckedNegate { .. }
            | Operation::IntegerFunction { .. }
            | Operation::CompareInt { .. }
    )
}

/// Whether no draw and no discard makes an event that `counted` counts. Each
/// takes a card between a library, a hand and a graveyard or exile, so it
/// casts no spell and puts nothing onto the battlefield.
fn draws_and_discards_apart(counted: HistoryEvent) -> bool {
    match counted {
        HistoryEvent::Move { to, .. } => {
            matches!(to, Some(HistoryZone::Stack | HistoryZone::Battlefield))
        }
        HistoryEvent::Creation
        | HistoryEvent::Attack
        | HistoryEvent::DamageTaken
        | HistoryEvent::Sacrifice => true,
    }
}

/// An instruction that only draws, discards or asks. One pass over the
/// instructions.
fn draws_or_discards(operation: &Operation) -> bool {
    if let Operation::ProposeEvent { kind, .. } | Operation::ProposeEventWithResult { kind, .. } =
        operation
    {
        return matches!(kind, ProposalKind::Draw | ProposalKind::Discard);
    }
    if let Operation::ApplyAction { kind, .. } = operation {
        return matches!(
            *kind,
            ActionKind::MayDrawCards
                | ActionKind::DrawThenDiscardChosen
                | ActionKind::DiscardHand
                | ActionKind::DiscardHands
                | ActionKind::DiscardChosen
                | ActionKind::DiscardRandom
        );
    }
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        return then_operations
            .iter()
            .chain(else_operations)
            .all(|one| moves_nothing(one, true) || draws_or_discards(one));
    }
    matches!(operation, Operation::Choose { .. })
}

fn counted(event: &ir::EventSpec) -> Option<Counted<'_>> {
    if let ir::EventSpec::ZoneChange { objects, from, to } = event {
        let from = match from {
            Some(from) => Some(zone(from)?),
            None => None,
        };
        let to = zone(to)?;
        return admitted(from, to, objects).then_some(Counted {
            event: HistoryEvent::Move {
                from,
                to: Some(to),
                except: None,
            },
            objects,
            actor: None,
        });
    }
    if let ir::EventSpec::ZoneChangeFromElsewhere {
        objects,
        except,
        to,
    } = event
    {
        let [except] = except.as_slice() else {
            return None;
        };
        let (except, to) = (zone(except)?, zone(to)?);
        return (except != to && admitted(None, to, objects)).then_some(Counted {
            event: HistoryEvent::Move {
                from: None,
                to: Some(to),
                except: Some(except),
            },
            objects,
            actor: None,
        });
    }
    if let ir::EventSpec::Object { event, objects } = event {
        let departure = |from| HistoryEvent::Move {
            from: Some(from),
            to: None,
            except: None,
        };
        let event = if matches!(event, ir::ObjectEvent::LeavesBattlefield) {
            departure(HistoryZone::Battlefield)
        } else if matches!(event, ir::ObjectEvent::LeavesGraveyard) {
            departure(HistoryZone::Graveyard)
        } else if matches!(event, ir::ObjectEvent::Attacks) {
            HistoryEvent::Attack
        } else {
            return None;
        };
        return Some(Counted {
            event,
            objects,
            actor: None,
        });
    }
    // The creator of a token is its owner (rule 111.2).
    if let ir::EventSpec::Player {
        event: ir::PlayerEvent::CreatesToken,
        players,
        objects,
    } = event
    {
        return Some(Counted {
            event: HistoryEvent::Creation,
            objects: objects.as_ref().unwrap_or(&ir::ObjectFilter::Any),
            actor: (!matches!(players, ir::PlayerSet::All))
                .then(|| ir::ObjectFilter::OwnedBy(players.clone())),
        });
    }
    // Only its controller sacrifices a permanent (rule 701.21a).
    if let ir::EventSpec::Player {
        event: ir::PlayerEvent::Sacrifices,
        players,
        objects,
    } = event
    {
        return Some(Counted {
            event: HistoryEvent::Sacrifice,
            objects: objects.as_ref().unwrap_or(&ir::ObjectFilter::Any),
            actor: (!matches!(players, ir::PlayerSet::All))
                .then(|| ir::ObjectFilter::ControlledBy(players.clone())),
        });
    }
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players,
        spells,
    } = event
    else {
        return None;
    };
    Some(Counted {
        event: HistoryEvent::Move {
            from: None,
            to: Some(HistoryZone::Stack),
            except: None,
        },
        objects: spells,
        actor: (!matches!(players, ir::PlayerSet::All))
            .then(|| ir::ObjectFilter::ControlledBy(players.clone())),
    })
}

const fn zone(zone: &ir::EventZone) -> Option<HistoryZone> {
    match zone {
        ir::EventZone::Battlefield => Some(HistoryZone::Battlefield),
        ir::EventZone::Graveyard => Some(HistoryZone::Graveyard),
        ir::EventZone::Hand => Some(HistoryZone::Hand),
        ir::EventZone::Library => Some(HistoryZone::Library),
        ir::EventZone::Exile => Some(HistoryZone::Exile),
        ir::EventZone::Stack => Some(HistoryZone::Stack),
        ir::EventZone::Command
        | ir::EventZone::Ante
        | ir::EventZone::Outside
        | ir::EventZone::PlanarDeck => None,
    }
}

/// Whether the facts answer this zone change. A move to a hand or a library is
/// public only as a departure from the battlefield or a graveyard. An exile
/// from no named zone records no token that left the battlefield, so it counts
/// only cards.
fn admitted(from: Option<HistoryZone>, to: HistoryZone, objects: &ir::ObjectFilter) -> bool {
    let Some(from) = from else {
        return matches!(to, HistoryZone::Battlefield | HistoryZone::Graveyard)
            || to == HistoryZone::Exile && cards_only(objects);
    };
    if from == to {
        return false;
    }
    matches!(
        to,
        HistoryZone::Battlefield | HistoryZone::Graveyard | HistoryZone::Exile
    ) || matches!(from, HistoryZone::Battlefield | HistoryZone::Graveyard)
        && matches!(to, HistoryZone::Hand | HistoryZone::Library)
}

fn conjuncts<'a>(filter: &'a ir::ObjectFilter, parts: &mut Vec<&'a ir::ObjectFilter>) {
    if let ir::ObjectFilter::AllOf(members) = filter {
        for member in members {
            conjuncts(member, parts);
        }
    } else {
        parts.push(filter);
    }
}

/// Whether the filter admits no token.
fn cards_only(objects: &ir::ObjectFilter) -> bool {
    let mut parts = Vec::new();
    conjuncts(objects, &mut parts);
    parts.into_iter().any(|part| {
        matches!(part, ir::ObjectFilter::IsCard)
            || matches!(part, ir::ObjectFilter::Not(inner)
                if matches!(inner.as_ref(), ir::ObjectFilter::Token))
    })
}

/// The zones that the objects of an event left and entered.
const fn zones(event: HistoryEvent) -> (Option<HistoryZone>, Option<HistoryZone>) {
    match event {
        HistoryEvent::Move { from, to, .. } => (from, to),
        HistoryEvent::Creation => (None, Some(HistoryZone::Battlefield)),
        HistoryEvent::DamageTaken => (None, None),
        // A replaced sacrifice can arrive elsewhere than a graveyard.
        HistoryEvent::Sacrifice => (Some(HistoryZone::Battlefield), None),
        HistoryEvent::Attack => (
            Some(HistoryZone::Battlefield),
            Some(HistoryZone::Battlefield),
        ),
    }
}

/// The conjunct the predicate keeps. A zone the moves already name says whose
/// card or permanent it was; a card is not a token (rule 108.2b).
fn member(event: HistoryEvent, part: &ir::ObjectFilter) -> Option<ir::ObjectFilter> {
    let (from, to) = zones(event);
    if matches!(part, ir::ObjectFilter::Any) {
        return None;
    }
    if matches!(part, ir::ObjectFilter::IsCard) && to != Some(HistoryZone::Stack) {
        return Some(ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::Token)));
    }
    let names = |zone: HistoryZone| from == Some(zone) || to == Some(zone);
    if let ir::ObjectFilter::InZone(scope) = part {
        if let ir::ZoneScope::Shared(ir::EventZone::Graveyard) = scope
            && names(HistoryZone::Graveyard)
        {
            return None;
        }
        if let ir::ZoneScope::Players {
            zone: ir::EventZone::Graveyard,
            players,
        } = scope
            && names(HistoryZone::Graveyard)
        {
            return Some(ir::ObjectFilter::OwnedBy(players.clone()));
        }
        if let ir::ZoneScope::Players {
            zone: ir::EventZone::Battlefield,
            players,
        } = scope
            && names(HistoryZone::Battlefield)
        {
            return Some(ir::ObjectFilter::ControlledBy(players.clone()));
        }
    }
    Some(part.clone())
}

/// "Spells you've cast" and "cast from your hand": who cast it, who controls
/// the spell (rule 112.2), and the zone it was cast from. A record names no
/// hand but the caster's own, so no other zone scope is read.
fn cast(part: &ir::ObjectFilter) -> Option<(Option<&ir::PlayerSet>, Option<HistoryZone>)> {
    let ir::ObjectFilter::Cast { by, from } = part else {
        return None;
    };
    let zone = match from {
        None => None,
        Some(ir::ZoneScope::Players {
            zone: ir::EventZone::Hand,
            players: ir::PlayerSet::One(ir::PlayerRef::CasterOf(caster)),
        }) if matches!(caster.as_ref(), ir::ObjectRef::Candidate) => Some(HistoryZone::Hand),
        Some(ir::ZoneScope::Players { .. } | ir::ZoneScope::Shared(_)) => return None,
    };
    let by = by.as_ref().filter(|by| !matches!(by, ir::PlayerSet::All));
    Some((by, zone))
}

/// "Another", read against the spell's own source.
fn another(part: &ir::ObjectFilter) -> bool {
    let ir::ObjectFilter::Not(inner) = part else {
        return false;
    };
    matches!(
        inner.as_ref(),
        ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
    )
}

/// Only a permanent or a spell has a controller to record (rule 108.4).
fn records_controller(moves: HistoryMoveQuery) -> bool {
    let (from, to) = zones(moves.event);
    if moves.looks_back() {
        from == Some(HistoryZone::Battlefield)
    } else {
        matches!(to, Some(HistoryZone::Battlefield | HistoryZone::Stack))
    }
}

fn reads_controller(predicate: &ObjectPredicate) -> bool {
    let mut reads = false;
    predicate.visit(&mut |atom| {
        reads |= matches!(
            atom,
            ObjectPredicate::ControlledBy(_) | ObjectPredicate::ControlledByOpponentOf(_)
        );
    });
    reads
}
