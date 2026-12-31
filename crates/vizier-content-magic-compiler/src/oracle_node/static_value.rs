//! A change of power and toughness by a count.
//!
//! The count program reads the source and its controller and nothing about an
//! affected permanent, so one value serves every permanent that the ability
//! affects. The change applies in layer 7c (rule 613.4c), so the program may
//! also compare base numbers settled through 7b. A characteristic measure
//! keeps its program where it serves the recipient.

use crate::gather::Gather as _;
use oracle_ir::counter::CounterKind as OracleCounter;
use oracle_ir_grammar::model::ir;
use vizier_content_magic::StaticContributionValue;
use vizier_rules::{
    Capability, ContributionKind, ObjectPredicate, Operation, Program, ProgramKind, QueryKind,
    RegionKind, Register, SelectorKind, ValueType,
};

use super::super::bindings::{Bindings, Scope};
use super::super::context::{AbilityOrigin, Lowered, Lowering, NodeCapability};
use super::super::emit::Emitter;
use super::super::{values, vocabulary};
use super::{
    Affected, Atoms, Change, GrantedKeyword, NodeStatic, PermanentType, StaticObjectRelation,
    StaticPermanentSelector, contributions, counts, selected_contribution, selector,
    source_contribution,
};

/// The ways to compile one counted change.
#[derive(Clone)]
pub(super) struct Counted {
    measured: Option<counts::Pump>,
    /// For a recipient or a combination that no measure serves.
    scaled: Option<Scaled>,
}

#[derive(Clone)]
pub(super) struct Scaled {
    value: StaticContributionValue<Program>,
    /// The one axis that the value sets: the other keeps what it had.
    only: Option<Axis>,
    power: i64,
    toughness: i64,
    /// What an axis adds without the value, as in "+X/+1".
    fixed: [i64; 2],
    /// The value belongs to the attached permanent, so only it can take it.
    reads_attached: bool,
}

#[derive(Clone, Copy)]
enum Axis {
    Power,
    Toughness,
}

/// A base power or a base toughness alone that one value supplies (rule
/// 613.4b).
pub(super) fn one_axis(
    lowering: &mut Lowering,
    power: Option<&ir::Expr>,
    toughness: Option<&ir::Expr>,
) -> Lowered<Scaled> {
    let zero = ir::Expr::Constant(0);
    let (axis, mut scaled) = if let (Some(power), None) = (power, toughness) {
        (
            Axis::Power,
            scaled(lowering, power, &zero, ValueReads::Keywords)?,
        )
    } else if let (None, Some(toughness)) = (power, toughness) {
        (
            Axis::Toughness,
            scaled(lowering, &zero, toughness, ValueReads::Keywords)?,
        )
    } else {
        return Err(lowering.refuse("Expr", &zero, NodeCapability::Slot("static count")));
    };
    scaled.only = Some(axis);
    Ok(scaled)
}

/// Whether the changes of one ability need a contribution each: two base
/// values that differ, or the creature types of another card beside another
/// change.
pub(super) fn apart(changes: &[ir::Change]) -> bool {
    let computed = |change: &ir::Change| {
        matches!(
            change,
            ir::Change::SetBasePowerToughness { power: Some(value), toughness: None }
                | ir::Change::SetBasePowerToughness { power: None, toughness: Some(value) }
                if !matches!(value, ir::Expr::Constant(_))
        )
    };
    changes.len() > 1
        && (changes.iter().filter(|change| computed(change)).count() > 1
            || changes
                .iter()
                .any(|change| matches!(change, ir::Change::CreatureTypesOf { .. })))
}

/// "Gets +X/+Y, where X is that card's power and Y is its toughness": one
/// change for each axis, as each reads its own number (rule 613.4c).
pub(super) fn split_axes(changes: &[ir::Change]) -> Option<Vec<ir::Change>> {
    let [ir::Change::Pump { power, toughness }] = changes else {
        return None;
    };
    let (
        ir::Expr::Aggregate {
            objects: first,
            property: ir::Property::Power,
            ..
        },
        ir::Expr::Aggregate {
            objects: second,
            property: ir::Property::Toughness,
            ..
        },
    ) = (power, toughness)
    else {
        return None;
    };
    // Both numbers are of one set of objects.
    if serde_json::to_value(first).ok()? != serde_json::to_value(second).ok()? {
        return None;
    }
    let nothing = ir::Expr::Constant(0);
    Some(vec![
        ir::Change::Pump {
            power: power.clone(),
            toughness: nothing.clone(),
        },
        ir::Change::Pump {
            power: nothing,
            toughness: toughness.clone(),
        },
    ])
}

/// The card that "the last creature card exiled with this" names.
pub(super) fn named_card(
    lowering: &mut Lowering,
    object: &ir::ObjectRef,
) -> Lowered<StaticContributionValue<Program>> {
    let node = ir::Expr::CountObjects(Box::new(ir::ObjectSet::One(object.clone())));
    if let ir::ObjectRef::LastLinkedExile { source, filter } = object
        && matches!(source.as_ref(), ir::ObjectRef::Source)
    {
        return compiled(lowering, &node, ValueReads::Settled, |lowering, scope| {
            super::super::exile_record::last(lowering, scope, object, filter)
        });
    }
    Err(lowering.refuse("ObjectRef", object, super::super::object_refs::gap(object)))
}

pub(super) fn lower(
    lowering: &mut Lowering,
    power: &ir::Expr,
    toughness: &ir::Expr,
) -> Lowered<Counted> {
    let measured = lowering.trial(|lowering| counts::lower(lowering, power, toughness));
    let scaled = if measured.is_some() {
        lowering.trial(|lowering| scaled(lowering, power, toughness, ValueReads::Base))
    } else {
        Some(scaled(lowering, power, toughness, ValueReads::Base)?)
    };
    Ok(Counted { measured, scaled })
}

/// "Its mana value", of each object that the change affects.
pub(super) fn own_mana_value(value: &ir::Expr) -> bool {
    matches!(
        value,
        ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Affected,
            property: ir::Property::ManaValue,
            information: ir::Information::CurrentOrLastKnown,
        }
    )
}

/// "The number of loyalty counters on it" for both values, of each object
/// that the change affects.
pub(super) fn own_counters<'a>(
    power: &'a ir::Expr,
    toughness: &'a ir::Expr,
) -> Option<&'a oracle_ir::counter::CounterKind> {
    let kind = |value: &'a ir::Expr| {
        if let ir::Expr::CountCounters {
            recipients,
            kind: Some(kind),
            information: ir::Information::CurrentOrLastKnown,
        } = value
            && matches!(
                recipients.as_ref(),
                ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Affected))
            )
        {
            Some(kind)
        } else {
            None
        }
    };
    let named = |value| kind(value).and_then(super::super::vocabulary::resolved_counter);
    kind(power).filter(|_| named(power).is_some() && named(power) == named(toughness))
}

/// A base power and toughness that one value supplies (rule 613.4b). A value
/// of each affected object has no reading here.
pub(super) fn base(
    lowering: &mut Lowering,
    power: &ir::Expr,
    toughness: &ir::Expr,
) -> Lowered<Scaled> {
    scaled(lowering, power, toughness, ValueReads::Keywords)
}

/// "Power and toughness are each equal to" can state each axis in its own
/// change. Two changes of one value are one change of both axes, which one
/// contribution holds (rule 613.4b).
pub(super) fn one_base_change(changes: &[ir::Change]) -> Option<Vec<ir::Change>> {
    let (mut power, mut toughness) = (None, None);
    for (index, change) in changes.iter().enumerate() {
        if let ir::Change::SetBasePowerToughness {
            power: Some(value),
            toughness: None,
        } = change
            && !matches!(value, ir::Expr::Constant(_))
        {
            power = Some((index, value));
        } else if let ir::Change::SetBasePowerToughness {
            power: None,
            toughness: Some(value),
        } = change
            && !matches!(value, ir::Expr::Constant(_))
        {
            toughness = Some((index, value));
        }
    }
    let ((first, value), (second, other)) = power.zip(toughness)?;
    if !matches!(
        (serde_json::to_value(value), serde_json::to_value(other)),
        (Ok(value), Ok(other)) if value == other
    ) {
        return None;
    }
    let mut merged = changes.to_vec();
    merged[first] = ir::Change::SetBasePowerToughness {
        power: Some(value.clone()),
        toughness: Some(value.clone()),
    };
    merged.remove(second);
    Some(merged)
}

/// Compile the computed base value for its recipients.
pub(super) fn combine_base(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    affected: Affected,
    scaled: &Scaled,
) -> Lowered<NodeStatic> {
    let program = match scaled.only {
        None => contribution_program(scaled, ContributionKind::SetBasePowerToughness, &[]),
        Some(Axis::Power) => axis_program(scaled, 0, ContributionKind::SetBasePower),
        Some(Axis::Toughness) => axis_program(scaled, 1, ContributionKind::SetBaseToughness),
    };
    valued(lowering, ability, affected, scaled, program, Vec::new())
}

/// One counted change, with any number of keyword grants in either order.
pub(super) fn with_keywords(changes: &[Change]) -> Option<(&Counted, Vec<GrantedKeyword>)> {
    let mut counted = None;
    let mut keywords = Vec::new();
    for change in changes {
        if let Change::CountPump(value) = change {
            if counted.replace(value).is_some() {
                return None;
            }
        } else if let Change::Keyword(keyword) = change {
            keywords.push(*keyword);
        } else {
            return None;
        }
    }
    (keywords.len() < usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
        .then_some(counted?)
        .map(|counted| (counted, keywords))
}

/// Compile the counted change with the keywords that the same ability grants.
pub(super) fn combine(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    affected: Affected,
    counted: &Counted,
    keywords: Vec<GrantedKeyword>,
) -> Lowered<NodeStatic> {
    if keywords.is_empty()
        && let Some(measured) = &counted.measured
        && let Some(node) = lowering
            .trial(|lowering| counts::combine(lowering, ability, affected.clone(), measured))
    {
        return Ok(node);
    }
    let Some(scaled) = &counted.scaled else {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("counted change for this recipient or count"),
        ));
    };
    if !keywords.is_empty()
        && !vizier_content_magic::counts_for_power_toughness(&scaled.value.program)
    {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("keyword grant reading a later layer"),
        ));
    }
    let program = contribution_program(scaled, ContributionKind::ModifyPowerToughness, &keywords);
    valued(lowering, ability, affected, scaled, program, keywords)
}

/// The contribution of a program that takes the value of `scaled`.
fn valued(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    affected: Affected,
    scaled: &Scaled,
    program: Program,
    keywords: Vec<GrantedKeyword>,
) -> Lowered<NodeStatic> {
    let Some(selected) = recipient(lowering, affected) else {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("counted change for this recipient or count"),
        ));
    };
    if scaled.reads_attached && selected.object_relation != StaticObjectRelation::AttachedToSource {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("attached value for another recipient"),
        ));
    }
    let mut node = selected_contribution(selected, program, keywords, false);
    if let Some(contribution) = &mut node.contribution {
        contribution.value = Some(scaled.value.clone());
    }
    Ok(node)
}

/// Creatures on the battlefield: the source, or the set that a selector names.
fn recipient(lowering: &Lowering, affected: Affected) -> Option<StaticPermanentSelector> {
    match affected {
        // Power and toughness apply while the source is a creature. A card
        // says whether its source can be one. A quotation that a permanent
        // gains does not, and the selector asks for a creature.
        Affected::Source
            if lowering.source_creature
                || lowering.source_has_power
                || matches!(
                    lowering.origin,
                    AbilityOrigin::Granted | AbilityOrigin::Recipient
                ) =>
        {
            Some(selector(
                vec![PermanentType::Creature],
                Atoms {
                    relation: Some(StaticObjectRelation::Source),
                    ..Atoms::default()
                },
            ))
        }
        // A set that a predicate alone describes, such as "this creature and
        // enchanted creature", has power and toughness only while each
        // member is a creature (rule 208.3a).
        Affected::Selector(mut selected)
            if selected.permanent_types.is_empty()
                && selected.subtypes.is_empty()
                && selected.predicate.is_some() =>
        {
            selected.permanent_types = vec![PermanentType::Creature];
            recipient(lowering, Affected::Selector(selected))
        }
        Affected::Selector(selected)
            if selected.permanent_types == [PermanentType::Creature]
                || selected.permanent_types.is_empty() && !selected.subtypes.is_empty() =>
        {
            match selected.object_relation {
                StaticObjectRelation::Any
                | StaticObjectRelation::Source
                | StaticObjectRelation::OtherThanSource
                | StaticObjectRelation::AttachedToSource
                | StaticObjectRelation::ChosenCreatureType
                | StaticObjectRelation::ChosenColor
                | StaticObjectRelation::PairedWithSource
                | StaticObjectRelation::ChosenObject
                | StaticObjectRelation::EnchantedByAnyAura
                | StaticObjectRelation::EquippedByAnyEquipment
                | StaticObjectRelation::Token
                | StaticObjectRelation::OtherTokenThanSource
                | StaticObjectRelation::Nontoken
                | StaticObjectRelation::OtherNontokenThanSource => Some(*selected),
                StaticObjectRelation::SpellsCastBySourceController(_)
                | StaticObjectRelation::CardsInSourceControllerGraveyard
                | StaticObjectRelation::InZones(_) => None,
            }
        }
        Affected::Source
        | Affected::SourceSpell
        | Affected::PreviousAttack
        | Affected::CastSpell(_)
        | Affected::FirstLandType
        | Affected::CreaturePowerBelowSource
        | Affected::LandwalkCreatures
        | Affected::Selector(_) => None,
    }
}

/// The one parameter is the counted value. Each axis multiplies it by its own
/// factor and adds its fixed part, and the granted keywords follow
/// (rule 613.6).
fn contribution_program(
    scaled: &Scaled,
    kind: ContributionKind,
    keywords: &[GrantedKeyword],
) -> Program {
    let mut emitter = Emitter::default();
    let count = emitter.parameter(ValueType::Int);
    let factors = [scaled.power, scaled.toughness].map(|factor| emitter.constant(factor));
    let inputs = factors.map(|factor| {
        let out = emitter.register(ValueType::Int);
        emitter.push(Operation::CheckedMultiply {
            out,
            left: count,
            right: factor,
        });
        out
    });
    let inputs = if scaled.fixed == [0, 0] {
        inputs
    } else {
        let fixed = scaled.fixed.map(|value| emitter.constant(value));
        [0, 1].map(|axis| {
            let out = emitter.register(ValueType::Int);
            emitter.push(Operation::CheckedAdd {
                out,
                left: inputs[axis],
                right: fixed[axis],
            });
            out
        })
    };
    emitter.push(Operation::EmitContribution {
        kind,
        inputs: inputs.to_vec(),
    });
    contributions(&mut emitter, None, keywords);
    emitter.finish(ProgramKind::ContinuousContribution)
}

/// The one parameter is the value, and one axis takes its factor and its
/// fixed part.
fn axis_program(scaled: &Scaled, axis: usize, kind: ContributionKind) -> Program {
    let mut emitter = Emitter::default();
    let count = emitter.parameter(ValueType::Int);
    let factor = emitter.constant([scaled.power, scaled.toughness][axis]);
    let mut amount = emitter.register(ValueType::Int);
    emitter.push(Operation::CheckedMultiply {
        out: amount,
        left: count,
        right: factor,
    });
    if scaled.fixed[axis] != 0 {
        let fixed = emitter.constant(scaled.fixed[axis]);
        let total = emitter.register(ValueType::Int);
        emitter.push(Operation::CheckedAdd {
            out: total,
            left: amount,
            right: fixed,
        });
        amount = total;
    }
    emitter.push(Operation::EmitContribution {
        kind,
        inputs: vec![amount],
    });
    emitter.finish(ProgramKind::ContinuousContribution)
}

/// One axis: its factor, the program of the value that it multiplies and
/// its fixed part.
type Operand = (i64, Option<StaticContributionValue<Program>>, i64);

/// The constant factor of an axis, the value that it multiplies and what the
/// axis adds without a value.
fn axis(expr: &ir::Expr) -> (i64, Option<&ir::Expr>, i64) {
    if let ir::Expr::Constant(fixed) = expr {
        return (0, None, *fixed);
    }
    if let ir::Expr::Multiply(left, right) = expr
        && let (ir::Expr::Constant(factor), value) | (value, ir::Expr::Constant(factor)) =
            (left.as_ref(), right.as_ref())
    {
        return (*factor, Some(value), 0);
    }
    (1, Some(expr), 0)
}

fn scaled(
    lowering: &mut Lowering,
    power: &ir::Expr,
    toughness: &ir::Expr,
    reads: ValueReads,
) -> Lowered<Scaled> {
    let mut reads_attached = false;
    let mut operand = |lowering: &mut Lowering, expr: &ir::Expr| -> Lowered<Operand> {
        let (factor, value, fixed) = axis(expr);
        let value = value
            .map(|value| counted(lowering, value, reads, &mut reads_attached))
            .transpose()?;
        Ok((factor, value, fixed))
    };
    let p = lowering.field("power", |lowering| operand(lowering, power));
    let t = lowering.field("toughness", |lowering| operand(lowering, toughness));
    let ((power_factor, p, fixed_power), (toughness_factor, t, fixed_toughness)) = (p?, t?);
    // One program supplies both axes.
    if p.is_some() && t.is_some() && p != t {
        return Err(lowering.refuse(
            "Expr",
            toughness,
            NodeCapability::Engine("two counts in one static change"),
        ));
    }
    let value = p.or(t).ok_or_else(|| {
        lowering.refuse(
            "Expr",
            toughness,
            NodeCapability::Engine("count that a static value cannot read"),
        )
    })?;
    Ok(Scaled {
        only: None,
        value,
        power: power_factor,
        toughness: toughness_factor,
        fixed: [fixed_power, fixed_toughness],
        reads_attached,
    })
}

/// The count that multiplies the price of a combat cost.
pub(super) fn cost(
    lowering: &mut Lowering,
    value: &ir::Expr,
) -> Lowered<StaticContributionValue<Program>> {
    lowering.field("cost", |lowering| {
        counted(lowering, value, ValueReads::Settled, &mut false)
    })
}

/// What the program of a value can read of an object.
#[derive(Clone, Copy)]
enum ValueReads {
    /// What layers 1 to 5 settle.
    Settled,
    /// Also the keywords, for a value that layer 7 uses.
    Keywords,
    /// Also base numbers for modifications in 7c.
    Base,
}

/// The read-only program of the source and its controller that leaves the
/// value in one register.
fn counted(
    lowering: &mut Lowering,
    value: &ir::Expr,
    reads: ValueReads,
    reads_attached: &mut bool,
) -> Lowered<StaticContributionValue<Program>> {
    let host = live_host(value);
    let value = host.as_ref().unwrap_or(value);
    compiled(lowering, value, reads, |lowering, scope| {
        let register = values::lower_int(lowering, scope, value)?;
        *reads_attached |= scope.reads_attached_value;
        Ok(register)
    })
}

/// The read-only program of the source and its controller that `build` ends
/// with one register. `value` is the node that a refusal names.
fn compiled(
    lowering: &mut Lowering,
    value: &ir::Expr,
    reads: ValueReads,
    build: impl FnOnce(&mut Lowering, &mut Scope) -> Lowered<Register>,
) -> Lowered<StaticContributionValue<Program>> {
    let mut scope = Scope::default();
    scope.emitter.read_only();
    scope.static_value = true;
    scope.bindings = Bindings::with_source();
    let source = scope.source_object();
    let controller = scope.controller();
    let register = build(lowering, &mut scope)?;
    // Each graveyard selection needs a register for the objects with tokens.
    let selections = scope
        .emitter
        .top_level()
        .map_or(0, |operations| graveyard_selections(operations).len());
    let with_tokens = (0..selections)
        .map(|_| scope.emitter.register(ValueType::ObjectSet))
        .collect::<Vec<_>>();
    if selections > 0 {
        scope.emitter.require(Capability::CandidateSelection);
    }
    let mut program = scope.emitter.finish(ProgramKind::TriggerCondition);
    let expected = source.into_iter().chain([controller]).gather::<Vec<_>>();
    if program.parameters != expected || selects_in_a_block(&program.operations, false) {
        return Err(lowering.refuse(
            "Expr",
            value,
            NodeCapability::Engine("count that a static value cannot read"),
        ));
    }
    // The value is computed while layers apply. It reads nothing that the
    // layer of its change, or a later one, sets.
    if !match reads {
        ValueReads::Settled => vizier_content_magic::guards_static_ability(&program),
        ValueReads::Keywords => vizier_content_magic::counts_for_power_toughness(&program),
        ValueReads::Base => vizier_content_magic::counts_for_modifier(&program),
    } {
        return Err(lowering.refuse(
            "Expr",
            value,
            NodeCapability::Engine("a static value cannot read this while layers apply"),
        ));
    }
    without_tokens(&mut program, with_tokens);
    Ok(StaticContributionValue {
        program,
        register: register.index,
    })
}

/// The read-only program that leaves the objects of `objects` in one register:
/// the program of their count, read before its last instruction counts them.
pub(super) fn selected_set(
    lowering: &mut Lowering,
    objects: &ir::ObjectSet,
) -> Lowered<StaticContributionValue<Program>> {
    let count = ir::Expr::CountObjects(Box::new(objects.clone()));
    // "That card" on top of a library is the card itself, not a count of a
    // zone.
    if matches!(objects, ir::ObjectSet::Take { .. }) {
        return compiled(lowering, &count, ValueReads::Settled, |lowering, scope| {
            let (top, _) = super::super::objects::take_library_top(lowering, scope, objects)?;
            let (super::super::objects::Objects::Set(top, _)
            | super::super::objects::Objects::One(top)) = top;
            Ok(top)
        });
    }
    let mut reads_attached = false;
    let mut value = counted(lowering, &count, ValueReads::Settled, &mut reads_attached)?;
    let set = value
        .program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::Query {
                out,
                kind: QueryKind::ObjectSetSize,
                inputs,
            } = operation
                && out.index == value.register
                && let [set] = inputs.as_slice()
            {
                Some(set.index)
            } else {
                None
            }
        })
        .ok_or_else(|| {
            lowering.refuse(
                "Expr",
                &count,
                NodeCapability::Engine("set that no selection holds"),
            )
        })?;
    value.register = set;
    Ok(value)
}

/// The indexes of the instructions that select the objects in graveyards.
fn graveyard_selections(operations: &[Operation]) -> Vec<usize> {
    let mut regions = Vec::new();
    let mut selections = Vec::new();
    for (index, operation) in operations.iter().enumerate() {
        if let Operation::ResolveRegion {
            out,
            kind: RegionKind::Graveyard,
            ..
        } = operation
        {
            regions.push(*out);
        } else if let Operation::Select {
            selector, inputs, ..
        } = operation
            && (*selector == SelectorKind::ObjectsInGraveyardsOfPlayers
                || *selector == SelectorKind::ObjectsInRegion
                    && inputs.iter().any(|input| regions.contains(input)))
        {
            selections.push(index);
        }
    }
    selections
}

/// A token is not a card (rule 111.6), and one can be in a graveyard until
/// state-based actions remove it (rule 704.5d). Each graveyard selection
/// leaves tokens out before any instruction reads it.
fn without_tokens(program: &mut Program, with_tokens: Vec<Register>) {
    let selections = graveyard_selections(&program.operations);
    // From the last, so each earlier index stays valid.
    for (index, register) in selections.into_iter().zip(with_tokens).rev() {
        let Some(Operation::Select { out, maximum, .. }) = program.operations.get_mut(index) else {
            continue;
        };
        let cards = std::mem::replace(out, register);
        let maximum = *maximum;
        program.operations.insert(
            index + 1,
            Operation::SelectMatching {
                out: cards,
                objects: register,
                predicate: ObjectPredicate::Not(Box::new(ObjectPredicate::Token)),
                inputs: Vec::new(),
                maximum,
            },
        );
    }
}

fn selects_in_a_block(operations: &[Operation], in_block: bool) -> bool {
    operations.iter().any(|operation| {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            selects_in_a_block(then_operations, true) || selects_in_a_block(else_operations, true)
        } else if let Operation::ForEach { operations, .. } = operation {
            selects_in_a_block(operations, true)
        } else {
            in_block && matches!(operation, Operation::Select { .. })
        }
    })
}

/// "Other than enchanted creature" in a static ability names the permanent
/// that the source is attached to now (rule 303.4b). The shared filter
/// lowering reads that object by its current-or-last-known view, which is the
/// same object while the attachment lasts.
fn live_host(value: &ir::Expr) -> Option<ir::Expr> {
    let ir::Expr::CountObjects(objects) = value else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope,
        kind,
        filter,
    } = objects.as_ref()
    else {
        return None;
    };
    Some(ir::Expr::CountObjects(Box::new(ir::ObjectSet::Zone {
        scope: scope.clone(),
        kind: kind.clone(),
        filter: other_than_host(filter),
    })))
}

fn other_than_host(filter: &ir::ObjectFilter) -> ir::ObjectFilter {
    if let ir::ObjectFilter::AllOf(members) = filter {
        return ir::ObjectFilter::AllOf(members.iter().map(other_than_host).collect());
    }
    if let ir::ObjectFilter::Not(inner) = filter
        && let ir::ObjectFilter::SameObject(ir::ObjectRef::AttachedTo(attachment)) = inner.as_ref()
        && matches!(attachment.as_ref(), ir::ObjectRef::Source)
    {
        return ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::SameObject(
            ir::ObjectRef::AttachedToCurrentOrLastKnown(attachment.clone()),
        )));
    }
    filter.clone()
}

/// One axis of a defined value: a multiple of one value and a constant.
#[derive(Clone, Copy)]
struct Linear<'a> {
    factor: i64,
    value: Option<&'a ir::Expr>,
    fixed: i64,
}

/// Separate the printed constants of "1 plus twice the number" from the one
/// value that the object supplies. A number that cannot be determined is 0
/// inside the calculation (rule 208.2a), so each constant still applies.
/// `None` is an overflow of the constants.
fn linear(expr: &ir::Expr) -> Option<Linear<'_>> {
    let constant = |expr: &ir::Expr| {
        if let ir::Expr::Constant(value) = expr {
            Some(*value)
        } else {
            None
        }
    };
    if let Some(fixed) = constant(expr) {
        return Some(Linear {
            factor: 0,
            value: None,
            fixed,
        });
    }
    if let ir::Expr::Add(left, right) = expr {
        if let Some(added) = constant(right) {
            let mut inner = linear(left)?;
            inner.fixed = inner.fixed.checked_add(added)?;
            return Some(inner);
        }
        if let Some(added) = constant(left) {
            let mut inner = linear(right)?;
            inner.fixed = inner.fixed.checked_add(added)?;
            return Some(inner);
        }
    }
    if let ir::Expr::Subtract(left, right) = expr {
        if let Some(taken) = constant(right) {
            let mut inner = linear(left)?;
            inner.fixed = inner.fixed.checked_sub(taken)?;
            return Some(inner);
        }
        if let Some(from) = constant(left) {
            let mut inner = linear(right)?;
            inner.factor = inner.factor.checked_neg()?;
            inner.fixed = from.checked_sub(inner.fixed)?;
            return Some(inner);
        }
    }
    if let ir::Expr::Multiply(left, right) = expr {
        let scaled = constant(left)
            .map(|factor| (factor, right))
            .or_else(|| constant(right).map(|factor| (factor, left)));
        if let Some((factor, other)) = scaled {
            let mut inner = linear(other)?;
            inner.factor = inner.factor.checked_mul(factor)?;
            inner.fixed = inner.fixed.checked_mul(factor)?;
            return Some(inner);
        }
    }
    Some(Linear {
        factor: 1,
        value: Some(expr),
        fixed: 0,
    })
}

fn defined_axis<'a>(
    lowering: &mut Lowering,
    field: &'static str,
    expr: Option<&'a ir::Expr>,
) -> Lowered<Option<Linear<'a>>> {
    let Some(expr) = expr else {
        return Ok(None);
    };
    linear(expr).map(Some).ok_or_else(|| {
        lowering.field(field, |lowering| {
            lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("constants that overflow"),
            )
        })
    })
}

/// The program of the value that one axis reads, if it reads one.
fn defining_value(
    lowering: &mut Lowering,
    axis: Option<Linear<'_>>,
) -> Lowered<Option<StaticContributionValue<Program>>> {
    let Some(value) = axis.and_then(|axis| axis.value) else {
        return Ok(None);
    };
    let mut reads_attached = false;
    lowering.field("characteristic", |lowering| {
        if lowering.token_source
            && let Some(kind) = creator_counter(value)
        {
            return creator_counters(lowering, value, kind).map(Some);
        }
        counted(lowering, value, ValueReads::Keywords, &mut reads_attached).map(Some)
    })
}

/// The kind of counter of "the number of counters on" the card that created
/// this token.
fn creator_counter(value: &ir::Expr) -> Option<&OracleCounter> {
    let ir::Expr::CountCounters {
        recipients,
        kind: Some(kind),
        information: ir::Information::CurrentOrLastKnown,
    } = value
    else {
        return None;
    };
    matches!(
        recipients.as_ref(),
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::GrantingObject))
    )
    .then_some(kind)
}

/// The counters on the permanent that created the token (rule 111.3).
fn creator_counters(
    lowering: &mut Lowering,
    value: &ir::Expr,
    kind: &OracleCounter,
) -> Lowered<StaticContributionValue<Program>> {
    let kind = vocabulary::counter_kind(lowering, kind)?;
    compiled(lowering, value, ValueReads::Keywords, |lowering, scope| {
        scope.emitter.require(Capability::StateQuery);
        let token = scope.source_object().ok_or_else(|| {
            let capability = NodeCapability::Engine("creator of a token that departed");
            lowering.refuse("Expr", value, capability)
        })?;
        let tag = scope.emitter.constant(kind.runtime_tag());
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::CreatorCounterCount,
            inputs: vec![token, tag],
        });
        Ok(out)
    })
}

/// A characteristic-defining power and toughness (rule 604.3). The value is
/// one number program of the object itself, in every zone. Two different
/// values are two contributions, one for each axis.
pub(super) fn defined(
    lowering: &mut Lowering,
    power: Option<&ir::Expr>,
    toughness: Option<&ir::Expr>,
) -> Lowered<Vec<NodeStatic>> {
    let power = defined_axis(lowering, "power", power)?;
    let toughness = defined_axis(lowering, "toughness", toughness)?;
    let first = defining_value(lowering, power);
    let second = defining_value(lowering, toughness);
    // One program serves both axes when they read the same value.
    let parts = match (first?, second?) {
        (Some(first), Some(second)) if first != second => vec![
            ([power, None], Some(first)),
            ([None, toughness], Some(second)),
        ],
        (first, second) => vec![([power, toughness], first.or(second))],
    };
    let mut nodes = Vec::new();
    for (axes, value) in parts {
        let Some(value) = value else {
            return Err(lowering.refuse(
                "Expr",
                &(),
                NodeCapability::Engine("a defined value that reads nothing"),
            ));
        };
        let mut node = source_contribution(defined_program(axes), Vec::new(), false);
        node.zones = Some(vec![crate::AbilityZone::Any]);
        if let Some(contribution) = &mut node.contribution {
            contribution.value = Some(value);
        }
        nodes.push(node);
    }
    Ok(nodes)
}

fn defined_program(axes: [Option<Linear<'_>>; 2]) -> Program {
    let mut emitter = Emitter::default();
    let value = emitter.parameter(ValueType::Int);
    let mut inputs = vec![value];
    for axis in axes {
        let defined = emitter.register(ValueType::Bool);
        emitter.push(Operation::ConstBool {
            out: defined,
            value: axis.is_some(),
        });
        let (factor, fixed) = axis.map_or((0, 0), |axis| (axis.factor, axis.fixed));
        inputs.extend([defined, emitter.constant(factor), emitter.constant(fixed)]);
    }
    emitter.push(Operation::EmitContribution {
        kind: ContributionKind::DefinePowerToughnessByValue,
        inputs,
    });
    emitter.finish(ProgramKind::ContinuousContribution)
}

#[test]
fn base_predicates_lower_only_for_modifier_counts() {
    use ir::{ObjectFilter as Filter, Property};
    use oracle_ir_grammar::model::mtg_types::CardType;

    let one = |property| Filter::Property {
        property,
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::Equal,
            value: ir::Expr::Constant(1),
        },
    };
    let count = |second| {
        ir::Expr::CountObjects(Box::new(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: Filter::AllOf(vec![
                Filter::CardType(CardType::Creature),
                Filter::AnyOf(vec![one(Property::BasePower), one(second)]),
                Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            ]),
        }))
    };
    let value = count(Property::BaseToughness);
    let pump = lower(&mut Lowering::default(), &value, &value).unwrap();
    let program = pump.scaled.unwrap().value.program;
    assert!(vizier_content_magic::counts_for_modifier(&program));
    assert!(!vizier_content_magic::counts_for_power_toughness(&program));
    assert!(base(&mut Lowering::default(), &value, &value).is_err());
    assert!(one_axis(&mut Lowering::default(), Some(&value), None).is_err());
    let current = count(Property::Toughness);
    assert!(lower(&mut Lowering::default(), &current, &current).is_err());
}
