//! One characteristic of one object (rules 105.2, 202.3, 208 and 608.2h).
//!
//! Power, toughness, mana value and the number of colors share one binding of
//! the object. A departed object is read as it last existed (rule 113.7a), and
//! a later object of the same card is never read (rule 400.7). Each value needs
//! a constant number of reads.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, CounterKind, MAXIMUM_BOUNDED_ITEMS, ObjectNumber, ObjectReduction, Operation,
    QueryKind, Register, ValueType,
};

use super::super::bindings::{Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::event_subject::{ObservedPermanent, Role};

#[derive(Clone, Copy)]
enum Read {
    Power,
    Toughness,
    ManaValue,
    ColorCount,
    /// The power and toughness before counters and other modifications
    /// (rule 208.4b).
    BasePower,
    BaseToughness,
    /// No property of the grammar: a history of the casts of one card.
    CommandZoneCasts,
    /// The total toxic value of a permanent (rule 702.164b).
    ToxicValue,
}

impl Read {
    /// The property, or the name of the operand that no read supplies.
    fn of(property: &ir::Property) -> Result<Self, &'static str> {
        use ir::Property as P;
        // Each name is the number that the engine does not read.
        Err(match property {
            P::Power => return Ok(Self::Power),
            P::Toughness => return Ok(Self::Toughness),
            P::ManaValue => return Ok(Self::ManaValue),
            P::ColorCount => return Ok(Self::ColorCount),
            P::ToxicValue => return Ok(Self::ToxicValue),
            P::BasePower => return Ok(Self::BasePower),
            P::BaseToughness => return Ok(Self::BaseToughness),
            P::SpellX => "announced X of an object",
            P::Loyalty => "loyalty",
            P::Intensity => "intensity",
            P::TotalPowerAndToughness => "total power and toughness",
            P::CreatureTypeCount => "creature type count",
            P::CardTypeCount => "card type count",
            P::ColorSymbolCount => "color symbol count",
            P::ExiledCount => "linked exiled card count",
            P::CrewCount => "crew history",
            P::SubtypeCount => "subtype count",
            P::SupertypeCount => "supertype count",
            P::BushidoValue => "bushido value",
            P::RegenerationsThisTurn => "regeneration history",
            P::GenericManaInCost => "generic mana in a cost",
            P::ManaColorsCouldProduce => "producible mana colors",
            P::CounterCount => "counter count",
        })
    }

    fn number(self) -> ObjectNumber {
        match self {
            Self::Power => ObjectNumber::Power,
            Self::Toughness => ObjectNumber::Toughness,
            Self::ManaValue => ObjectNumber::ManaValue,
            Self::ColorCount => ObjectNumber::ColorCount,
            Self::BasePower => ObjectNumber::BasePower,
            Self::BaseToughness => ObjectNumber::BaseToughness,
            Self::CommandZoneCasts => ObjectNumber::CommandZoneCasts,
            Self::ToxicValue => ObjectNumber::ToxicValue,
        }
    }

    /// The direct query of an announced target or of an object reference.
    /// The number of colors has none.
    fn query(self, announced: bool) -> Option<QueryKind> {
        match self {
            Self::Power if announced => Some(QueryKind::TargetPower),
            Self::Power => Some(QueryKind::ObjectPower),
            Self::Toughness if announced => Some(QueryKind::TargetToughness),
            Self::Toughness => Some(QueryKind::ObjectToughness),
            Self::ManaValue if announced => Some(QueryKind::TargetManaValue),
            Self::ManaValue => Some(QueryKind::ObjectManaValue),
            Self::ColorCount
            | Self::BasePower
            | Self::BaseToughness
            | Self::CommandZoneCasts
            | Self::ToxicValue => None,
        }
    }
}

/// Lower `property` of `object` into an integer register.
pub(in crate::oracle_node) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    object: &ir::ObjectRef,
    property: &ir::Property,
) -> Lowered<Register> {
    if let ir::Property::Loyalty = property {
        return loyalty(lowering, scope, expr, object);
    } else if let ir::Property::SpellX = property {
        return own_x(lowering, scope, expr, object);
    } else if let ir::Property::TotalPowerAndToughness = property {
        return total(lowering, scope, expr, object);
    } else if let ir::Property::Intensity = property {
        return super::super::intensity::read(lowering, scope, expr, object);
    }
    let read = Read::of(property)
        .map_err(|operand| lowering.refuse("Expr", expr, NodeCapability::Engine(operand)))?;
    let input = if matches!(property, ir::Property::ManaValue)
        && super::super::library_top::controller_top_query(object)
        && let Some(card) = scope.paid_revealed_top
    {
        card
    } else if matches!(property, ir::Property::ManaValue)
        && let Some(card) = super::super::payment_input::random_discard_card(scope, object)
    {
        card
    } else {
        bind(lowering, scope, expr, object, read)?
    };
    // A static value reads under the static guard contract, which states
    // mana value and color count only as aggregates of an object set.
    let aggregate = match read {
        Read::ColorCount
        | Read::BasePower
        | Read::BaseToughness
        | Read::CommandZoneCasts
        | Read::ToxicValue => Some(read.number()),
        Read::ManaValue => scope.static_value.then_some(ObjectNumber::ManaValue),
        Read::Power | Read::Toughness => None,
    };
    // A set of at most one object is read as the sum over that set.
    let aggregate = if input.value_type == ValueType::ObjectSet {
        Some(read.number())
    } else {
        aggregate
    };
    let Some(number) = aggregate else {
        let announced = input.value_type == ValueType::Target;
        let Some(kind) = read.query(announced) else {
            return Err(lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("number of colors or base value of a referenced object"),
            ));
        };
        scope.emitter.require(Capability::StateQuery);
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.read_property(
            input,
            Operation::Query {
                out,
                kind,
                inputs: vec![input],
            },
        );
        return Ok(out);
    };
    // An object aggregate is independent of any loop member.
    if scope.loop_player.is_some() || scope.acting_player.is_some() {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("object value inside a player loop"),
        ));
    }
    // "The exiled card" of a linked ability is every card of the record when
    // the ability that exiled them ran more than once (rule 607.3).
    // A stated X is their sum too; that it has no value with no card is a
    // mark on the stated number.
    let linked = !scope.static_value
        && (scope.stated_x || !scope.emitter.reads_only())
        && matches!(
            object,
            ir::ObjectRef::Query { objects, index: 0 }
                if super::super::exile_record::names(objects)
        );
    Ok(aggregate_one(scope, input, number, linked))
}

/// "The number of times it's been cast from the command zone this game": the
/// history of the casts of one card, by whoever cast it. `None` is another
/// expression.
pub(in crate::oracle_node) fn command_casts_of(expr: &ir::Expr) -> Option<&ir::ObjectRef> {
    let ir::Expr::EventHistory {
        event,
        measure: ir::HistoryMeasure::Occurrences,
        window: ir::HistoryWindow::ThisGame,
        ..
    } = expr
    else {
        return None;
    };
    let ir::EventSpec::Filtered {
        event,
        condition:
            ir::Condition::WasCastFrom {
                object: ir::ObjectRef::EventSubject,
                zone: ir::EventZone::Command,
            },
    } = event.as_ref()
    else {
        return None;
    };
    if let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: ir::PlayerSet::All,
        spells: ir::ObjectFilter::SameCard(object),
    } = event.as_ref()
    {
        Some(object)
    } else {
        None
    }
}

/// Lower the casts from the command zone of one card into an integer register.
pub(in crate::oracle_node) fn command_casts(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    let read = Read::CommandZoneCasts;
    let input = bind(lowering, scope, expr, object, read)?;
    Ok(aggregate_one(scope, input, read.number(), false))
}

/// A number of the one card named by a reveal, a walk or an exile.
/// The set holds at most one card, and no card gives 0.
pub(in crate::oracle_node) fn of_named_card(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    property: &ir::Property,
    card: Register,
) -> Lowered<Register> {
    let read = Read::of(property)
        .map_err(|operand| lowering.refuse("Expr", expr, NodeCapability::Engine(operand)))?;
    Ok(aggregate_one(scope, card, read.number(), false))
}

/// The power or the mana value of the card that the casting cost revealed. A
/// card that left the hand answers with its last known information (rule
/// 608.2h). An earlier instruction that can reveal another card refuses.
pub(in crate::oracle_node) fn revealed(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    property: &ir::Property,
) -> Lowered<Register> {
    let unrevealed = scope.emitter.top_level().is_some_and(|earlier| {
        earlier
            .iter()
            .all(|one| super::super::filtered_history::moves_nothing(one, false))
    });
    let kind = match Read::of(property) {
        Ok(read @ (Read::Power | Read::Toughness | Read::ManaValue)) => read.query(false),
        Ok(
            Read::ColorCount
            | Read::BasePower
            | Read::BaseToughness
            | Read::CommandZoneCasts
            | Read::ToxicValue,
        )
        | Err(_) => None,
    };
    let (true, Some(kind)) = (unrevealed, kind) else {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("read of the revealed card after an earlier instruction"),
        ));
    };
    let Some(input) = super::super::payment_input::revealed(scope) else {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("record of the revealed cost object"),
        ));
    };
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.read_property(
        input,
        Operation::Query {
            out,
            kind,
            inputs: vec![input],
        },
    );
    Ok(out)
}

/// The loyalty of a permanent is the number of its loyalty counters (rule
/// 306.5c). A card elsewhere has a printed loyalty, which no query reads.
fn loyalty(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    let on_battlefield = if let ir::ObjectRef::Target { slot, index } = object {
        scope
            .bindings
            .target(slot.0, *index)
            .is_some_and(|target| target.permanent)
    } else if let ir::ObjectRef::Source = object {
        // An activated ability that reads its own loyalty is of a permanent.
        scope.resolution == Resolution::Activated && !scope.static_value
    } else {
        false
    };
    if !on_battlefield {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("loyalty of an object that may not be a permanent"),
        ));
    }
    let recipients = ir::Recipients::Objects(ir::ObjectSet::One(object.clone()));
    super::counter_count::lower(
        lowering,
        scope,
        expr,
        &recipients,
        Some(CounterKind::Loyalty),
    )
}

/// How often a permanent mutated (rule 702.140). A departed permanent answers
/// as it last existed (rule 608.2h). A static value has no such read.
pub(super) fn times_mutated(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    // A permanent is bound where its mana value is read.
    let input = bind(lowering, scope, expr, object, Read::ManaValue)?;
    if scope.static_value || input.value_type != ValueType::Object {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("times that this object mutated"),
        ));
    }
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.read_property(
        input,
        Operation::Query {
            out,
            kind: QueryKind::ObjectTimesMutated,
            inputs: vec![input],
        },
    );
    Ok(out)
}

/// The X of a spell is the X that it announced (rules 107.3a and 107.3i).
/// The resolving spell reads its own announcement. A trigger or an effect
/// reads a spell that it observed or targets, also after it left the stack
/// (rule 608.2h). The source's own X is also the X that its permanent keeps
/// from the spell (rules 107.3m and 400.7d).
fn own_x(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    let announced = (matches!(object, ir::ObjectRef::Source)
        && scope.resolution == Resolution::Spell)
        .then(|| scope.announced_x())
        .flatten();
    if let Some(announced) = announced {
        return Ok(announced);
    }
    let cast = scope.subject_role;
    // "When you cast this spell": the source is the spell that the event
    // observed (rule 707.10).
    let own_cast = cast == Role::OwnCast && matches!(object, ir::ObjectRef::Source);
    let object = if own_cast {
        &ir::ObjectRef::EventSubject
    } else {
        object
    };
    let spell = matches!(object, ir::ObjectRef::Source)
        || !scope.static_value
            && (matches!(object, ir::ObjectRef::EventSubject)
                && (cast == Role::OwnCast || cast.observes_spell())
                || matches!(object, ir::ObjectRef::Target { slot, index }
                if scope.bindings.target(slot.0, *index).is_some_and(|target| {
                    scope.bindings.spell_targets.contains(&target.register)
                })));
    if !spell {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("announced X of an object"),
        ));
    }
    // A spell is bound where its mana value is read.
    let input = bind(lowering, scope, expr, object, Read::ManaValue)?;
    scope.emitter.require(Capability::StateQuery);
    let mut reads = Vec::with_capacity(2);
    let spell = if let ValueType::Target = input.value_type {
        let held = scope.emitter.register(ValueType::Object);
        reads.push(Operation::Query {
            out: held,
            kind: QueryKind::TargetObject,
            inputs: vec![input],
        });
        held
    } else if let ValueType::Object = input.value_type {
        input
    } else {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("announced X of a set of spells"),
        ));
    };
    let out = scope.emitter.register(ValueType::Int);
    reads.push(Operation::Query {
        out,
        kind: QueryKind::SpellAnnouncedX,
        inputs: vec![spell],
    });
    scope.emitter.read_properties(input, reads);
    Ok(out)
}

/// Power plus toughness, each read from the same object.
fn total(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    let left = lower(lowering, scope, expr, object, &ir::Property::Power)?;
    let right = lower(lowering, scope, expr, object, &ir::Property::Toughness)?;
    let out = scope.emitter.register(ValueType::Int);
    scope
        .emitter
        .push(Operation::CheckedAdd { out, left, right });
    Ok(out)
}

/// The number of one object, as the sum over a set of that object alone.
fn aggregate_one(scope: &mut Scope, input: Register, number: ObjectNumber, many: bool) -> Register {
    scope.emitter.require(Capability::StateQuery);
    let mut reads = Vec::with_capacity(3);
    let object = if input.value_type == ValueType::Target {
        let out = scope.emitter.register(ValueType::Object);
        reads.push(Operation::Query {
            out,
            kind: QueryKind::TargetObject,
            inputs: vec![input],
        });
        out
    } else {
        input
    };
    let objects = if object.value_type == ValueType::ObjectSet {
        object
    } else {
        let out = scope.emitter.register(ValueType::ObjectSet);
        reads.push(Operation::AsObjectSet { out, input: object });
        out
    };
    // An exiled melded or merged permanent is more than one card there.
    let maximum = if scope.moved_permanents.is_empty() && !many {
        1
    } else {
        MAXIMUM_BOUNDED_ITEMS
    };
    let out = scope.emitter.register(ValueType::Int);
    reads.push(Operation::AggregateObjects {
        out,
        objects,
        measure: vizier_rules::ObjectMeasure::Number(number),
        reduction: ObjectReduction::Sum,
        maximum,
    });
    scope.emitter.read_properties(input, reads);
    out
}

/// The announced target or the object reference that `object` names.
fn bind(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    object: &ir::ObjectRef,
    read: Read,
) -> Lowered<Register> {
    use ir::ObjectRef as O;
    if let Some(bearers) = super::super::ring_bearer::set(lowering, scope, object) {
        return bearers;
    }
    match object {
        O::Source => scope
            .bindings
            .source_characteristics(&mut scope.emitter)
            .ok_or_else(|| {
                lowering.refuse(
                    "ObjectRef",
                    object,
                    NodeCapability::Engine("the source as an object in this frame"),
                )
            }),
        O::Target { slot, index } => targeted(lowering, scope, object, (slot.0, *index), read),
        // "Whenever this creature becomes the target of a spell, ... its
        // power": the subject is the source.
        O::EventSubject if scope.subject_role.identifies_source() => {
            bind(lowering, scope, expr, &ir::ObjectRef::Source, read)
        }
        O::EventSubject => event_subject(scope, read).ok_or_else(|| {
            lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("no record of the event subject value in this frame"),
            )
        }),
        O::Damage(_) if super::super::objects::is_source(scope, object) => {
            bind(lowering, scope, expr, &ir::ObjectRef::Source, read)
        }
        O::Damage(_) => super::super::object_refs::event_object(scope, object).ok_or_else(|| {
            lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("no operand for this object of the damage event"),
            )
        }),
        O::Query { objects, index } => referenced(lowering, scope, object)
            .or_else(|| {
                // "The exiled card" of a linked ability is each card of the
                // record, and a number about it is their sum (rule 607.3).
                (*index == 0 && super::super::exile_record::names(objects))
                    .then(|| super::super::exile_record::read(lowering, scope, objects))
                    .flatten()
            })
            .unwrap_or_else(|| Err(lowering.refuse("Expr", expr, unbound_query(object)))),
        O::Result {
            result,
            phase,
            index,
        } => referenced(lowering, scope, object).unwrap_or_else(|| {
            matches!((phase, index), (ir::ObjectPhase::After, 0))
                .then(|| scope.hidden_moves.get(&result.0).copied())
                .flatten()
                .ok_or_else(|| {
                    lowering.refuse(
                        "Expr",
                        expr,
                        super::super::object_refs::gap_in(scope, object),
                    )
                })
        }),
        O::Recorded { result, by: None } if scope.recorded_payment == Some(result.0) => {
            super::super::paid::recorded_one(lowering, scope, object, result.0)
        }
        O::Recorded { .. } => referenced(lowering, scope, object).unwrap_or_else(|| {
            let gap = super::super::object_refs::gap_in(scope, object);
            Err(lowering.refuse("Expr", expr, gap))
        }),
        O::AttachedTo(attachment) => attached_host(lowering, scope, object, attachment, read),
        // The host that the source last had, if a cost moved the source.
        O::AttachedToCurrentOrLastKnown(attachment) if !scope.static_value => {
            super::super::attachment::attached_host(lowering, scope, object, attachment)
        }
        O::BlockPair(_) => super::super::object_refs::known(lowering, scope, object),
        // Each affected object needs its own value (rule 701.10b), which
        // only the creation of its own effect reads.
        O::Affected => scope.affected_item.ok_or_else(|| {
            lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("value of each affected object"),
            )
        }),
        O::LastLinkedExile { source, filter }
            if matches!(source.as_ref(), ir::ObjectRef::Source) =>
        {
            super::super::exile_record::last(lowering, scope, object, filter)
        }
        O::Primitive { .. }
        | O::AbilityHolder
        | O::Discarded
        | O::Candidate
        | O::EventDestination
        | O::Chosen
        | O::Bound(_)
        | O::EventStackObject
        | O::RecipientObject { .. }
        | O::EventOther
        | O::MadeHere
        | O::ChosenBy { .. }
        | O::GrantingObject
        | O::PairedWith(_)
        | O::SoleTargetOf(_)
        | O::Earlier { .. }
        | O::SourceOf(_)
        | O::Scoped
        | O::RingBearer(_)
        | O::HauntedBy(_)
        | O::NthChosen { .. }
        | O::TheOther { .. }
        | O::AtEnd { .. }
        | O::AuraAfterEnchantedLeft { .. }
        | O::MoveArrivalAt { .. }
        | O::MoveArrivalFrom { .. }
        | O::AttachedToCurrentOrLastKnown(_)
        | O::CurrentCard(_)
        | O::PermanentFromCast(_)
        | O::LastLinkedExile { .. } => Err(lowering.refuse(
            "Expr",
            expr,
            super::super::object_refs::gap_in(scope, object),
        )),
    }
}

/// The number of an earlier object is read from the object or from the set
/// that holds it.
fn referenced(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Option<Lowered<Register>> {
    super::super::references::held(lowering, scope, object)
        .map(|held| held.map(super::super::references::Held::register))
}

/// An announced permanent or card, or a number of an announced spell.
/// An "up to one" slot gives the set of its legal target, so an absent one
/// counts as zero (rule 107.2).
fn targeted(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
    (slot, index): (u16, u16),
    read: Read,
) -> Lowered<Register> {
    let moved = NodeCapability::Engine("characteristic of a card after it moved");
    if let Some(target) = scope.bindings.target(slot, index) {
        let card = scope.bindings.card_targets.contains(&target.register);
        // Mana value is the same in every zone. A card that left for a hidden
        // zone is read as it last was (rule 608.2h). A card that moved to a
        // public zone is a new object there, whose power can differ.
        if card
            && !matches!(read, Read::ManaValue)
            && scope.emitter.departed(target.register)
            && !scope.hidden_departures.contains(&target.register.index)
        {
            return Err(lowering.refuse("ObjectRef", object, moved));
        }
        // A spell shows its mana value, power and toughness on the stack; a
        // read before the counter gives the last known value (rule 608.2h).
        let spell = matches!(read, Read::ManaValue | Read::Power | Read::Toughness)
            && scope.bindings.spell_targets.contains(&target.register);
        if target.permanent || card || spell {
            return Ok(target.register);
        }
    } else if let Some(group) = scope.bindings.group(slot)
        && index == 0
        && group.maximum == 1
        && (group.permanent || scope.bindings.card_targets.contains(&group.targets))
    {
        // The set is read before the move that took its member. Another
        // earlier move leaves no record here.
        let departed = scope.emitter.departed(group.objects);
        let new_card = !group.permanent
            && !matches!(read, Read::ManaValue)
            && !scope.hidden_departures.contains(&group.objects.index);
        if departed && new_card || !departed && scope.emitter.departed_any() {
            return Err(lowering.refuse("ObjectRef", object, moved));
        }
        return Ok(group.objects);
    }
    Err(lowering.refuse(
        "ObjectRef",
        object,
        NodeCapability::Engine("a property of a target that is no permanent or card"),
    ))
}

fn event_subject(scope: &mut Scope, read: Read) -> Option<Register> {
    // A step payment can bind the host as an information reference.
    // Never substitute the current attachment or a target for that value.
    if scope.observed_permanent == Some(ObservedPermanent::StepHost)
        && let Some(host) = scope.event_subject
        && host.value_type == ValueType::Object
    {
        return Some(host);
    }
    // The damaged host of an Aura or an Equipment keeps its reference too,
    // so a departed one gives its last known values (rule 608.2h).
    if scope.observed_permanent.is_some_and(|observed| {
        observed.reads_subject() || observed == ObservedPermanent::DamagedHost
    }) && let Some(subject) = super::super::event_subject::observed_object(scope)
    {
        return Some(subject);
    }
    // The observed spell retains its chosen X and its colors, including
    // after a response removes it from the stack (rules 202.3e and 608.2h).
    if matches!(
        read,
        Read::ManaValue | Read::ColorCount | Read::CommandZoneCasts
    ) {
        // "When you cast this spell": the observed spell is the source.
        if scope.subject_role == super::super::event_subject::Role::OwnCast {
            return Some(super::super::stack_target::observed_spell(scope));
        }
        if scope.subject_role.observes_spell() {
            return Some(super::super::event_subject::cast_spell(scope));
        }
    }
    // An intervening "if" reads the object of the event by its role, as it
    // is or was last known (rules 603.4 and 608.2h).
    scope
        .condition_object
        .then(|| super::super::condition_frame::event_object(scope))
}

/// Name the payment or the instruction whose object no parameter supplies.
pub(super) fn unbound_query(object: &ir::ObjectRef) -> NodeCapability {
    use NodeCapability::{Binding, Engine};
    let Some(input) = super::super::payment_input::cost_object_input(object) else {
        return if let ir::ObjectRef::Query { objects, .. } = object {
            super::super::object_refs::queried_gap(objects)
        } else {
            Binding("object named by an earlier instruction")
        };
    };
    match input.payment {
        ir::PaymentRef::Activation => {
            Engine("no record of the activation cost object after its payment")
        }
        ir::PaymentRef::Casting { .. } => {
            Engine("no record of the casting cost object after its payment")
        }
        ir::PaymentRef::Resolution(_) => Binding("object paid during resolution"),
        ir::PaymentRef::Branch => Binding("object paid for a branch"),
    }
}

/// The permanent that the source is attached to, when the value is read.
fn attached_host(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
    attachment: &ir::ObjectRef,
    read: Read,
) -> Lowered<Register> {
    if !scope.static_value {
        return super::super::attachment::current_host(lowering, scope, object, attachment);
    }
    // Power and toughness are set in the layer that this value changes.
    if matches!(read, Read::Power | Read::Toughness) {
        return Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("static value of power or toughness"),
        ));
    }
    let host = super::super::attachment::attached_host_object(lowering, scope, object, attachment)?;
    scope.reads_attached_value = true;
    Ok(host)
}
