//! One reduction over a selection: the sum, extremum or distinct count of a
//! number, or the distinct count of a quality.

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, CounterKind, ObjectMeasure, ObjectNumber, ObjectQuality,
    ObjectReduction, Operation, Register,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::object_domain::{self, Domain, Reader};
use super::objects;

/// Includes the filter's bound inputs. An identical predicate evaluated
/// for a different controller must never reuse the first result.
#[derive(Debug)]
pub(super) struct Read {
    region: objects::Region,
    filter: super::filter::Filter,
    number: ObjectNumber,
    reduction: ObjectReduction,
    out: Register,
}

/// The initial selection cannot depend on a pending change to the
/// battlefield. A later read needs a fresh evaluation (rule 608.2h).
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    property: &ir::Property,
    aggregation: &ir::Aggregation,
) -> Lowered<Register> {
    let reduction = match aggregation {
        ir::Aggregation::Sum => ObjectReduction::Sum,
        ir::Aggregation::Maximum => ObjectReduction::Maximum,
        ir::Aggregation::Minimum => ObjectReduction::Minimum,
    };
    let number = lowering.field("property", |lowering| {
        super::filter::property_number(lowering, property)
    })?;
    // The singleton's mana value is fixed in exile, before another spell
    // face can be announced. Its dependent effect tests presence separately.
    if let ir::ObjectSet::Recorded(result) = objects
        && scope.discovered == Some(result.0)
        && scope.result.is_some()
        && scope.emitter.at_root()
        && number == ObjectNumber::ManaValue
        && reduction == ObjectReduction::Sum
    {
        return Ok(super::receipt::load(
            scope,
            vizier_rules::DISCOVERED_MANA_VALUE_CAPTURE,
            vizier_rules::ValueType::Int,
        ));
    }
    reduce(lowering, scope, objects, number, reduction)
}

pub(super) fn distinct(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    number: ObjectNumber,
) -> Lowered<Register> {
    reduce(
        lowering,
        scope,
        objects,
        number,
        ObjectReduction::CountDistinct,
    )
}

/// A program selects from the state that the resolution started from, unless
/// the cursor commits each earlier instruction before the selection.
const READ_AFTER_INSTRUCTION: NodeCapability =
    NodeCapability::Engine("set read after an instruction of the same resolution");

/// Whether a selection at this place reads the state that the earlier
/// instructions left (rules 608.2c and 608.2h). The resolution cursor commits
/// a move, a draw, a counter change, a life change or damage before a later
/// selection, but only outside a branch.
fn selects_current_state(scope: &Scope) -> bool {
    scope.emitter.reading_initial_state()
        || scope.emitter.effects().all(leaves_region_reads)
        || scope.emitter.depth() == 0 && scope.emitter.effects().all(committed_by_cursor)
        // Last, because it records that the program needs the evaluator.
        || super::object_condition::read_by_cursor(scope)
}

/// Whether the resolution cursor commits this instruction before a later
/// selection. A complete loop over the recipients of one instruction commits
/// as the one instruction that it is, and so does a closed branch. One pass
/// over the operation and its blocks.
fn committed_by_cursor(operation: &Operation) -> bool {
    use vizier_rules::ProposalKind;
    if matches!(
        operation,
        Operation::Simultaneous { .. } | Operation::ForEach { .. } | Operation::If { .. }
    ) {
        return vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .all(|block| block.iter().all(committed_by_cursor));
    }
    // A proposal with a result is committed before the cursor goes on.
    leaves_region_reads(operation)
        || matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove
                    | ProposalKind::CounterChange
                    | ProposalKind::LifeChange
                    | ProposalKind::Damage
                    | ProposalKind::Draw,
                ..
            } | Operation::ProposeEventWithResult {
                kind: ProposalKind::ZoneMove
                    | ProposalKind::CounterChange
                    | ProposalKind::DestroyObjects
                    | ProposalKind::CreateToken
                    | ProposalKind::CreateTokenCopy,
                ..
            }
        )
}

/// How many different values of one quality the objects of a set have
/// (rules 105.2, 122.1, 201.2b and 205). The set is the one a count of those
/// objects selects.
pub(super) fn distinct_values(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    quality: ObjectQuality,
) -> Lowered<Register> {
    quality_reduction(
        lowering,
        scope,
        objects,
        quality,
        ObjectReduction::CountDistinct,
    )
}

/// The distinct count of a quality, or the size of the largest group of the
/// selection that has one of its values in common.
pub(super) fn quality_reduction(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    quality: ObjectQuality,
    reduction: ObjectReduction,
) -> Lowered<Register> {
    let selected = lowering.field("objects", |lowering| {
        if scope.loop_player.is_some() || scope.acting_player.is_some() {
            return Err(lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Slot("nested aggregate"),
            ));
        }
        // A read after an instruction is right only where the resolution
        // stops before it, or for a receipt or a graveyard.
        if !selects_current_state(scope)
            && object_domain::domain(objects) != Domain::Receipt
            && object_domain::graveyard(objects).is_none()
            // The owner of the record states its own limit.
            && !super::exile_record::names(objects)
        {
            return Err(lowering.refuse("ObjectSet", objects, READ_AFTER_INSTRUCTION));
        }
        object_domain::read(lowering, scope, objects, Reader::Values)
    })?;
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(vizier_rules::ValueType::Int);
    scope.emitter.push(Operation::AggregateObjects {
        out,
        objects: selected,
        measure: ObjectMeasure::Quality(quality),
        reduction,
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    });
    Ok(out)
}

/// The most objects of a set that have a name, a type or a color in common.
pub(super) fn largest_group(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    objects: &ir::ObjectSet,
    property: &ir::DistinctProperty,
) -> Lowered<Register> {
    use ir::DistinctProperty as Property;
    let quality = match property {
        Property::Names => ObjectQuality::Name,
        Property::CardTypes => ObjectQuality::CardType,
        Property::CreatureTypes => ObjectQuality::CreatureType,
        Property::Colors => ObjectQuality::Color,
        Property::CounterTypes
        | Property::ManaValues
        | Property::Toughness
        | Property::Powers
        | Property::BasicLandTypes
        | Property::PermanentTypes
        | Property::ColorPairs
        | Property::LandTypes
        | Property::PlaneswalkerTypes
        | Property::UnlockedDoorNames
        | Property::Owners
        | Property::Controllers
        | Property::ManaCosts => {
            return Err(lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("size of the largest group with a shared value"),
            ));
        }
    };
    quality_reduction(
        lowering,
        scope,
        objects,
        quality,
        ObjectReduction::LargestGroup,
    )
}

/// The counters on all objects of a set together (rule 122.1). The set is the
/// one that a count of those objects selects.
pub(super) fn counters(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    counter: Option<CounterKind>,
) -> Lowered<Register> {
    let selected = lowering.field("recipients", |lowering| {
        if scope.loop_player.is_some() || scope.acting_player.is_some() {
            return Err(lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Engine("object value inside a player loop"),
            ));
        }
        // The resolution stops before a counter read that follows a counter
        // change, so the selection before that read is current too.
        if !scope.emitter.effects().all(|operation| {
            leaves_region_reads(operation)
                || matches!(
                    operation,
                    Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::CounterChange,
                        ..
                    }
                )
        }) && !selects_current_state(scope)
        {
            return Err(lowering.refuse("ObjectSet", objects, READ_AFTER_INSTRUCTION));
        }
        objects::counted_set(lowering, scope, objects)
    })?;
    Ok(counter_sum(
        scope,
        selected,
        counter,
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    ))
}

/// The sum of the counters over the set in `objects`.
pub(super) fn counter_sum(
    scope: &mut Scope,
    objects: Register,
    counter: Option<CounterKind>,
    maximum: u16,
) -> Register {
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(vizier_rules::ValueType::Int);
    scope.emitter.push(Operation::AggregateObjects {
        out,
        objects,
        measure: ObjectMeasure::Counters(counter),
        reduction: ObjectReduction::Sum,
        maximum,
    });
    out
}

/// Whether a later read of the battlefield is right after this operation: a
/// read, a token creation, which the resolution commits before it, or an
/// effect on later damage, which changes no object.
pub(super) fn leaves_region_reads(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ConstInt { .. }
            | Operation::ConstBool { .. }
            | Operation::ConstSubtype { .. }
            | Operation::AsObjectSet { .. }
            | Operation::AsTarget { .. }
            | Operation::ConstDuration { .. }
            | Operation::LoadCapture { .. }
            | Operation::CheckedSubtract { .. }
            | Operation::CheckedMultiply { .. }
            | Operation::CheckedDivide { .. }
            | Operation::CheckedNegate { .. }
            | Operation::Choose { .. }
            | Operation::Query { .. }
            | Operation::ResolveRegion { .. }
            | Operation::Select { .. }
            | Operation::SelectMatching { .. }
            | Operation::AggregateObjects { .. }
            | Operation::CompareInt { .. }
            | Operation::CheckedAdd { .. }
            | Operation::CheckedSubtractFloorZero { .. }
            // A value kept for later, a reveal, a die roll and a choice
            // change no object.
            | Operation::Capture { .. }
            | Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::CreateToken
                    | vizier_rules::ProposalKind::Reveal,
                ..
            }
            | Operation::ApplyAction {
                kind: ActionKind::RollDie
                    | ActionKind::RollKeepHighest
                    | ActionKind::ObjectSelection
                    | ActionKind::CreateDamageEffect
                    | ActionKind::CreatePreventionShield
                    | ActionKind::CreateCombatDamagePrevention
                    | ActionKind::CreateObjectCombatDamagePrevention
                    | ActionKind::CreateUnblockedCombatDamagePrevention,
                ..
            }
    )
}

/// What a reduction reads: a description that one selection resolves, so an
/// identical read is reused, or the members that the owner of the set gave.
enum Members {
    Region(objects::Region, super::filter::Filter),
    Set(Register),
}

/// The mana symbols of one color in the costs of an observed set, as
/// "for each blue mana symbol in the mana costs of the revealed cards"
/// states it (rule 700.5 counts symbols this way).
pub(super) fn set_mana_symbols(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    color: Register,
) -> Lowered<Register> {
    let members = lowering.field("objects", |lowering| {
        members(
            lowering,
            scope,
            objects,
            ObjectNumber::ManaValue,
            ObjectReduction::Sum,
        )
    })?;
    let set = match members {
        Members::Region(region, selected) => {
            objects::select_region(lowering, scope, region, selected)?
        }
        Members::Set(set) => set,
    };
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(vizier_rules::ValueType::Int);
    scope.emitter.push(Operation::Query {
        out,
        kind: vizier_rules::QueryKind::ObjectSetManaSymbols,
        inputs: vec![set, color],
    });
    Ok(out)
}

fn reduce(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    number: ObjectNumber,
    reduction: ObjectReduction,
) -> Lowered<Register> {
    let members = lowering.field("objects", |lowering| {
        members(lowering, scope, objects, number, reduction)
    })?;
    let (region, selected) = match members {
        Members::Region(region, selected) => (region, selected),
        Members::Set(set) => return Ok(total(scope, set, number, reduction)),
    };
    // Only reads of one state share a selection.
    let initial = scope.emitter.reading_initial_state();
    if let Some(read) = &scope.last_aggregate
        && initial
        && read.region == region
        && read.number == number
        && read.reduction == reduction
        && read.filter == selected
    {
        return Ok(read.out);
    }
    let objects = objects::select_region(lowering, scope, region, selected.clone())?;
    let out = total(scope, objects, number, reduction);
    scope.last_aggregate = initial.then(|| {
        Box::new(Read {
            region,
            filter: selected,
            number,
            reduction,
            out,
        })
    });
    Ok(out)
}

/// A pair has no public order. The maximum of the two opposite differences
/// of a characteristic is its range over the chosen set. With only one
/// member, or none, both extrema coincide (rules 107.2, 609.3). Read the
/// selection immediately, while every member is still the chosen permanent.
pub(super) fn chosen_span(scope: &mut Scope, a: &ir::Expr, b: &ir::Expr) -> Option<Register> {
    fn operand(expr: &ir::Expr) -> Option<(u32, u32, ObjectNumber)> {
        let ir::Expr::ObjectProperty {
            object:
                ir::ObjectRef::Result {
                    result,
                    phase: ir::ObjectPhase::After,
                    index,
                },
            property,
            information: ir::Information::CurrentOrLastKnown,
        } = expr
        else {
            return None;
        };
        let number = if matches!(property, ir::Property::Power) {
            ObjectNumber::Power
        } else if matches!(property, ir::Property::Toughness) {
            ObjectNumber::Toughness
        } else {
            return None;
        };
        Some((result.0, *index, number))
    }

    let (ir::Expr::Subtract(left, right), ir::Expr::Subtract(reverse, forward)) = (a, b) else {
        return None;
    };
    let first = operand(left)?;
    let second = operand(right)?;
    let (result, index, number) = first;
    if operand(reverse)? != second
        || operand(forward)? != first
        || !matches!((index, second.1), (0, 1) | (1, 0))
        || second.0 != result
        || second.2 != number
        || !scope.chosen_results.contains(&result)
    {
        return None;
    }
    let &(objects, 2) = scope.selections.get(&result)? else {
        return None;
    };
    if !matches!(
        scope.emitter.current_block().last(),
        Some(Operation::LoadCapture { out, capture_tag: vizier_rules::SELECTED_OBJECTS_CAPTURE })
            if *out == objects
    ) {
        return None;
    }
    let left = total(scope, objects, number, ObjectReduction::Maximum);
    let right = total(scope, objects, number, ObjectReduction::Minimum);
    let out = scope.emitter.register(vizier_rules::ValueType::Int);
    scope
        .emitter
        .push(Operation::CheckedSubtract { out, left, right });
    Some(out)
}

pub(super) fn total(
    scope: &mut Scope,
    objects: Register,
    number: ObjectNumber,
    reduction: ObjectReduction,
) -> Register {
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(vizier_rules::ValueType::Int);
    scope.emitter.push(Operation::AggregateObjects {
        out,
        objects,
        measure: ObjectMeasure::Number(number),
        reduction,
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

/// "a commander you own on the battlefield or in the command zone", which one
/// engine query names (rule 903.3).
fn owned_commanders(objects: &ir::ObjectSet) -> bool {
    let ir::ObjectSet::Union(halves) = objects else {
        return false;
    };
    let [command, battlefield] = halves.as_slice() else {
        return false;
    };
    owned_commanders_in(command, &ir::EventZone::Command, &ir::ObjectKind::Card)
        && owned_commanders_in(
            battlefield,
            &ir::EventZone::Battlefield,
            &ir::ObjectKind::Permanent,
        )
}

fn owned_commanders_in(set: &ir::ObjectSet, zone: &ir::EventZone, kind: &ir::ObjectKind) -> bool {
    use ir::{ObjectFilter, ObjectState, PlayerRef, PlayerSet};
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(found_zone),
        kind: found_kind,
        filter: ObjectFilter::AllOf(filters),
    } = set
    else {
        return false;
    };
    let commander =
        |filter: &ObjectFilter| matches!(filter, ObjectFilter::State(ObjectState::Commander));
    let owned = |filter: &ObjectFilter| {
        matches!(
            filter,
            ObjectFilter::OwnedBy(PlayerSet::One(PlayerRef::AbilityController))
        )
    };
    found_zone == zone
        && found_kind == kind
        && filters.iter().any(commander)
        && filters.iter().any(owned)
        && filters
            .iter()
            .all(|filter| commander(filter) || owned(filter))
}

fn members(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    number: ObjectNumber,
    reduction: ObjectReduction,
) -> Lowered<Members> {
    let domain = object_domain::domain(objects);
    // The record is read as the resolution stands, and its owner states the
    // instructions that the read can follow.
    let current = domain == Domain::Receipt || super::exile_record::names(objects);
    // A receipt is bound at its instruction. Each other set is selected now.
    if !current && !selects_current_state(scope) {
        return Err(lowering.refuse("ObjectSet", objects, READ_AFTER_INSTRUCTION));
    }
    // A visit of a loop reads its own player's set, which the test above
    // lets it do only before the loop changes the state. The acting player's
    // value is read between the proposals of the other players.
    if scope.acting_player.is_some() {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("value of a set for the acting player"),
        ));
    }
    let creature_number = match number {
        ObjectNumber::Power
        | ObjectNumber::Toughness
        | ObjectNumber::PowerPlusToughness
        | ObjectNumber::BasePower
        | ObjectNumber::BaseToughness => true,
        ObjectNumber::ManaValue
        | ObjectNumber::ColorCount
        | ObjectNumber::CommandZoneCasts
        | ObjectNumber::ToxicValue
        | ObjectNumber::CastPositionThisTurn
        | ObjectNumber::ControllerGraveyardCardCount => false,
    };
    if number == ObjectNumber::ManaValue && owned_commanders(objects) {
        let controller = scope.controller();
        scope.emitter.require(Capability::StateQuery);
        let set = scope.emitter.register(vizier_rules::ValueType::ObjectSet);
        scope.emitter.push(Operation::Query {
            out: set,
            kind: vizier_rules::QueryKind::OwnedCommandersOnBattlefieldOrCommand,
            inputs: vec![controller],
        });
        return Ok(Members::Set(set));
    }
    // Only the public contents of a specified graveyard. Card types in the
    // graveyard use the region-aware predicate (rules 202.3, 404.1).
    if let Some((players, filter)) = object_domain::graveyard(objects)
        && number == ObjectNumber::ManaValue
        && !matches!(players, ir::PlayerSet::All)
    {
        let owner = lowering.field("scope", |lowering| {
            super::players::lower_single_player(lowering, scope, players)
        })?;
        let selected = lowering.field("filter", |lowering| {
            objects::graveyard_filter(lowering, scope, filter)
        })?;
        return Ok(Members::Region(objects::Region::Graveyard(owner), selected));
    }
    if let ir::ObjectSet::Zone {
        scope: zone,
        kind,
        filter,
    } = objects
        && domain == Domain::Permanents
    {
        let mut selected = lowering.field("Zone", |lowering| {
            objects::zone_filter(lowering, scope, zone, kind, filter)
        })?;
        // A noncreature permanent has no power or toughness (rule 208.3), so
        // an aggregate of either is over the creatures of the set.
        if creature_number && !selected.predicate.as_ref().is_some_and(requires_creature) {
            let creature = vizier_rules::ObjectPredicate::CardTypes(
                crate::PermanentType::Creature.runtime_bit(),
            );
            selected.predicate = Some(match selected.predicate.take() {
                Some(stated) => vizier_rules::ObjectPredicate::All(vec![creature, stated]),
                None => creature,
            });
        }
        return Ok(Members::Region(objects::Region::Battlefield, selected));
    }
    // A member with no power counts as zero (rule 208.5), which would be the
    // least one.
    if creature_number && reduction == ObjectReduction::Minimum {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine(
                "power or toughness aggregate over objects that need not be creatures",
            ),
        ));
    }
    object_domain::read(lowering, scope, objects, Reader::Values).map(Members::Set)
}

fn requires_creature(predicate: &vizier_rules::ObjectPredicate) -> bool {
    use vizier_rules::ObjectPredicate;
    if let ObjectPredicate::All(parts) = predicate {
        return parts.iter().any(requires_creature);
    }
    *predicate == ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::values;
    use oracle_ir_grammar::model::mtg_types::CardType;
    use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, ObjectPredicate, ProgramKind};

    fn expression(
        filter: ir::ObjectFilter,
        property: ir::Property,
        aggregation: ir::Aggregation,
    ) -> ir::Expr {
        ir::Expr::Aggregate {
            objects: Box::new(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter,
            }),
            property,
            aggregation,
        }
    }

    #[test]
    fn aggregate_objects_preserves_the_full_filter_and_clamps_only_the_result() {
        let filter = ir::ObjectFilter::AllOf(vec![
            ir::ObjectFilter::CardType(CardType::Creature),
            ir::ObjectFilter::Tapped,
        ]);
        for (property, aggregation, expected_number, expected_reduction) in [
            (
                ir::Property::Power,
                ir::Aggregation::Sum,
                ObjectNumber::Power,
                ObjectReduction::Sum,
            ),
            (
                ir::Property::Toughness,
                ir::Aggregation::Minimum,
                ObjectNumber::Toughness,
                ObjectReduction::Minimum,
            ),
            (
                ir::Property::Power,
                ir::Aggregation::Maximum,
                ObjectNumber::Power,
                ObjectReduction::Maximum,
            ),
        ] {
            let mut scope = Scope::default();
            let expr = expression(filter.clone(), property, aggregation);
            let result = values::nonnegative(&mut Lowering::default(), &mut scope, &expr).unwrap();
            let program = scope.emitter.finish(ProgramKind::Resolution);
            assert!(
                matches!(program.operations.as_slice(), [
                Operation::ResolveRegion {..},
                Operation::Select {out: all, ..},
                Operation::SelectMatching {out: chosen, objects: source, predicate: ObjectPredicate::All(atoms), ..},
                Operation::AggregateObjects {out, objects, measure: ObjectMeasure::Number(number), reduction, maximum: MAXIMUM_BOUNDED_ITEMS},
                Operation::ConstInt {value:0, out:zero},
                Operation::CheckedSubtractFloorZero {out:clamped, left, right},
                Operation::Return,
            ] if source == all && atoms.len() == 2 && atoms.contains(&ObjectPredicate::Tapped)
                && objects == chosen && *number == expected_number && *reduction == expected_reduction
                && out == left && right == zero && *clamped == result),
                "{program:?}"
            );
        }
    }

    #[test]
    fn aggregate_objects_refuses_ambiguous_domains_and_repeated_scans() {
        let mut scope = Scope::default();
        let mut lowering = Lowering::default();
        let opaque = expression(
            ir::ObjectFilter::Any,
            ir::Property::Toughness,
            ir::Aggregation::Maximum,
        );
        // A toughness is read from the creatures of a set only.
        let mut creatures = Scope::default();
        assert!(values::lower_int(&mut Lowering::default(), &mut creatures, &opaque).is_ok());
        let mv = expression(
            ir::ObjectFilter::Any,
            ir::Property::ManaValue,
            ir::Aggregation::Maximum,
        );
        let mut inner = Scope::default();
        inner.acting_player = Some(inner.controller());
        assert!(values::lower_int(&mut lowering, &mut inner, &mv).is_err());
        let first = values::lower_int(&mut lowering, &mut scope, &mv).unwrap();
        assert_eq!(
            first,
            values::lower_int(&mut lowering, &mut scope, &mv).unwrap()
        );
        let other = expression(
            ir::ObjectFilter::Tapped,
            ir::Property::ManaValue,
            ir::Aggregation::Maximum,
        );
        assert_ne!(
            first,
            values::lower_int(&mut lowering, &mut scope, &other).unwrap()
        );
        // The cursor commits a draw before a later selection, so a read after
        // it selects again and shares nothing with the earlier read.
        scope.emitter.push(Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Draw,
            inputs: vec![],
        });
        let drawn = values::lower_int(&mut lowering, &mut scope, &mv).unwrap();
        assert_ne!(first, drawn);
        assert_ne!(
            drawn,
            values::lower_int(&mut lowering, &mut scope, &mv).unwrap()
        );
        // It does not commit a tap before the selection.
        scope.emitter.push(Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::TapState,
            inputs: vec![],
        });
        assert!(values::lower_int(&mut lowering, &mut scope, &mv).is_err());
    }

    #[test]
    fn aggregate_objects_captures_one_maximum_for_both_modifiers() {
        use crate::oracle_node::CompilePath;
        let source = serde_json::from_str(r#"{"oracle_id":"e1e96802-fd0c-41f1-aa21-3287d75a0e88","name":"Overwhelming Stampede","layout":"normal","mana_cost":"{3}{G}{G}","type_line":"Sorcery","oracle_text":"Until end of turn, creatures you control gain trample and get +X/+X, where X is the greatest power among creatures you control."}"#).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, card) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        let ops = &card.abilities[0].program.operations;
        let mut maxima = ops.iter().filter_map(|op| {
            if let Operation::AggregateObjects {
                out,
                measure: ObjectMeasure::Number(ObjectNumber::Power),
                reduction: ObjectReduction::Maximum,
                ..
            } = op
            {
                Some(*out)
            } else {
                None
            }
        });
        let value = maxima.next().expect("read before the affected-set loop");
        assert_eq!(maxima.next(), None);
        assert!(
            ops.iter()
                .any(|op| matches!(op, Operation::ForEach { operations, .. }
            if operations.iter().filter(|op|
                matches!(op, Operation::Capture { value: captured, .. } if *captured == value)
            ).count() == 2)),
            "{ops:?}"
        );
    }
}

#[cfg(test)]
#[path = "chosen_span_tests.rs"]
mod chosen_span_tests;
