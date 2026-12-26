//! CR 607.2a. "Cards exiled with this" and "the exiled card": the record that
//! the engine keeps on the source of the cards that its linked abilities
//! exiled. One selection yields them, for every reader of a set.
//!
//! "The exiled card" names each card of the record when there is more than
//! one (rule 607.3).
//!
//! Work: the selection visits the entries of one object, and one predicate
//! pass visits each of them once. No card that another object exiled is read.

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, RegionKind, Register,
    SelectorKind, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{aggregate, objects, zone_groups};

/// The variant names of a move to exile and of the costs that exile.
fn names_an_exile(name: &str) -> bool {
    matches!(name, "Exile" | "BeholdAndExile" | "CollectEvidence")
}

/// Whether a node holds a move to exile, or with `costs_only` whether a cost
/// beneath the node holds one.
fn exiles<T: serde::Serialize>(node: &T, costs_only: bool) -> bool {
    holds(node, costs_only, names_an_exile)
}

/// Whether a node holds a variant that `wanted` names. The walk reads the
/// node's variant and field names, and it only ever refuses.
fn holds<T: serde::Serialize>(node: &T, costs_only: bool, wanted: impl Fn(&str) -> bool) -> bool {
    let Ok(root) = serde_json::to_value(node) else {
        return true;
    };
    let mut nodes = vec![(&root, !costs_only)];
    while let Some((node, counted)) = nodes.pop() {
        match node {
            serde_json::Value::Array(items) => {
                nodes.extend(items.iter().map(|item| (item, counted)));
            }
            serde_json::Value::Object(fields) => {
                for (name, value) in fields {
                    let named =
                        wanted(name) || (name == "kind" && value.as_str().is_some_and(&wanted));
                    if counted && named {
                        return true;
                    }
                    nodes.push((value, counted || name.contains("cost")));
                }
            }
            serde_json::Value::Null
            | serde_json::Value::Bool(_)
            | serde_json::Value::Number(_)
            | serde_json::Value::String(_) => {}
        }
    }
    false
}

/// CR 607.2b and 607.2q. Whether an ability of the face exiles in a way that
/// the engine does not record, so that a reader of the face would miss cards.
/// The engine records the exiles of an instruction, of a casting or
/// activation cost, of an entry and of a replacement of a move to a
/// graveyard. It does not record the cost of a mana ability or the exile of
/// another replacement effect.
pub(super) fn unrecorded_writer(ability: &ir::Ability) -> bool {
    if let ir::Ability::Replacement { event, body, .. } = ability {
        return !records_replacement(event) && exiles(body, false);
    }
    if let ir::Ability::Activated { body, .. } = ability {
        return adds_mana(body) && exiles(ability, true);
    }
    if let ir::Ability::LimitedReplacement { replacement, .. } = ability {
        return unrecorded_writer(replacement);
    }
    if let ir::Ability::Scoped { ability, .. } = ability {
        return unrecorded_writer(ability);
    }
    if let ir::Ability::Conditional {
        then, otherwise, ..
    } = ability
    {
        return then.iter().chain(otherwise).any(unrecorded_writer);
    }
    false
}

fn records_replacement(event: &ir::ReplacementEvent) -> bool {
    matches!(
        event,
        ir::ReplacementEvent::Enter { .. }
            | ir::ReplacementEvent::ZoneChange {
                to: ir::EventZone::Graveyard,
                ..
            }
    )
}

fn adds_mana<T: serde::Serialize>(node: &T) -> bool {
    holds(node, false, |name| name == "AddMana")
}

/// Whether the program adds mana or replaces what mana is produced, which
/// keeps its ability on the mana path.
pub(super) fn handles_mana<T: serde::Serialize>(node: &T) -> bool {
    adds_mana(node) || holds(node, false, |name| name == "ProduceMana")
}

/// Whether the cursor has committed what the operation did before a later
/// selection runs: a read, or a zone move, also one in a branch or a loop.
pub(super) fn commits_before_the_read(operation: &Operation) -> bool {
    all_leaves(operation, &|leaf| {
        matches!(
            leaf,
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                ..
            }
        ) || aggregate::leaves_region_reads(leaf)
    })
}

/// Whether every operation of this one, at any depth, satisfies the test.
fn all_leaves(operation: &Operation, test: &dyn Fn(&Operation) -> bool) -> bool {
    if let Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } =
        operation
    {
        return operations.iter().all(|inner| all_leaves(inner, test));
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
            .all(|inner| all_leaves(inner, test));
    }
    test(operation)
}

/// Whether a later selection of the record gives what it must after this
/// operation: the operation cannot change which cards are on the record, or
/// the cursor commits it before the selection runs.
fn keeps_the_record_read(operation: &Operation) -> bool {
    all_leaves(operation, &|leaf| {
        // These ask a player, or move no card to or from exile.
        let neutral = matches!(
            leaf,
            Operation::Choose { .. }
                | Operation::PayCost { .. }
                | Operation::LoadCapture { .. }
                | Operation::ConstDuration { .. }
                | Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange
                        | ProposalKind::LifeChange
                        | ProposalKind::Damage
                        | ProposalKind::Draw,
                    ..
                }
                // A sacrifice and a discard of a hand move no card to or
                // from exile.
                | Operation::ApplyAction {
                    kind: ActionKind::BatchSacrifice | ActionKind::DiscardHand,
                    ..
                }
                // These mark a card where it is.
                | Operation::ApplyAction {
                    kind: ActionKind::GainSuspend | ActionKind::PlotExiledCards,
                    ..
                }
        );
        // The cursor commits these before it goes on.
        let committed = matches!(
            leaf,
            Operation::ProposeEventWithResult {
                kind: ProposalKind::ZoneMove
                    | ProposalKind::CounterChange
                    | ProposalKind::DestroyObjects
                    | ProposalKind::CreateToken
                    | ProposalKind::CreateTokenCopy,
                ..
            } | Operation::ApplyAction {
                kind: ActionKind::TurnExiledCardsFaceUp,
                ..
            }
        );
        neutral || committed || commits_before_the_read(leaf)
    })
}

/// A description of cards of the record.
struct Described<'a> {
    /// The rest of the zone's filter.
    conjuncts: Vec<ir::ObjectFilter>,
    /// The filter of a matching part of the record.
    matching: Option<&'a ir::ObjectFilter>,
}

/// "Exiled with this", as the fact of a card or as membership of the whole
/// record.
fn names_record(filter: &ir::ObjectFilter) -> bool {
    if matches!(filter, ir::ObjectFilter::ExiledWith(ir::ObjectRef::Source)) {
        return true;
    }
    if let ir::ObjectFilter::InSet(set) = filter {
        return zone(set).is_some_and(|rest| rest.is_empty());
    }
    false
}

/// The rest of the filter of an exile set that names the record.
pub(super) fn zone(set: &ir::ObjectSet) -> Option<Vec<ir::ObjectFilter>> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
        kind: ir::ObjectKind::Card | ir::ObjectKind::Any,
        filter,
    } = set
    else {
        return None;
    };
    if names_record(filter) {
        return Some(Vec::new());
    }
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return None;
    };
    parts.iter().any(names_record).then(|| {
        parts
            .iter()
            .filter(|part| !names_record(part))
            .cloned()
            .collect()
    })
}

/// The filters of the cards of the source's record that `set` names: the
/// record, a part of it that a filter describes, or "the exiled card", which
/// is each of the cards when there is more than one (rule 607.3).
pub(super) fn record_filters(set: &ir::ObjectSet) -> Option<Vec<ir::ObjectFilter>> {
    described(set).map(|found| {
        let mut conjuncts = found.conjuncts;
        conjuncts.extend(found.matching.cloned());
        conjuncts
    })
}

fn described(set: &ir::ObjectSet) -> Option<Described<'_>> {
    if let ir::ObjectSet::One(ir::ObjectRef::Query { objects, index: 0 }) = set {
        return described(objects);
    }
    if let ir::ObjectSet::Matching { objects, filter } = set {
        let inner = described(objects)?;
        return inner.matching.is_none().then_some(Described {
            matching: Some(filter),
            ..inner
        });
    }
    zone(set).map(|conjuncts| Described {
        conjuncts,
        matching: None,
    })
}

/// Whether `set` names cards of the record.
pub(super) fn names(set: &ir::ObjectSet) -> bool {
    described(set).is_some()
}

/// "The last card exiled with this" that passes `filter`: the newest one in
/// exile among the cards of the record (rule 607.2a). No card gives the empty
/// set.
pub(super) fn last(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
    filter: &ir::ObjectFilter,
) -> Lowered<Register> {
    let set = ir::ObjectSet::One(object.clone());
    let cards = members(
        lowering,
        scope,
        &set,
        Described {
            conjuncts: vec![filter.clone()],
            matching: None,
        },
    )?;
    let region = super::movement::resolve_region(scope, RegionKind::Exile, None);
    let count = scope.emitter.constant(1);
    let newest = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out: newest,
        selector: SelectorKind::TopObjectsOfSetInRegion,
        inputs: vec![cards, region, count],
        maximum: 1,
    });
    Ok(newest)
}

/// The cards of the record that `set` names.
pub(super) fn read(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    let described = described(set)?;
    Some(members(lowering, scope, set, described))
}

fn members(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::ObjectSet,
    described: Described<'_>,
) -> Lowered<Register> {
    if lowering.exile.has_unrecorded_writer() {
        return Err(lowering.refuse(
            "ObjectSet",
            set,
            NodeCapability::Engine("record of the cards that a mana cost or a replacement exiles"),
        ));
    }
    // The read takes the record as the earlier instructions left it. Another
    // earlier instruction is not committed before the read.
    if !scope.emitter.effects().all(keeps_the_record_read)
        && !super::object_condition::read_by_cursor(scope)
    {
        return Err(lowering.refuse(
            "ObjectSet",
            set,
            NodeCapability::Engine("exile record read after an instruction of the same resolution"),
        ));
    }
    let mut conjuncts = described.conjuncts;
    conjuncts.extend(described.matching.cloned());
    let filter = match conjuncts.len() {
        0 => None,
        1 => conjuncts.pop(),
        _ => Some(ir::ObjectFilter::AllOf(conjuncts)),
    };
    let filter = filter
        .map(|filter| {
            lowering.field("filter", |lowering| {
                zone_groups::exiled_card_filter(lowering, scope, &filter)
            })
        })
        .transpose()?;
    let source = scope
        .bindings
        .source_characteristics(&mut scope.emitter)
        .ok_or_else(|| {
            lowering.refuse(
                "ObjectRef",
                &ir::ObjectRef::Source,
                NodeCapability::Engine("the source as an object in this frame"),
            )
        })?;
    let cards = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: cards,
        selector: SelectorKind::ObjectsExiledWithObject,
        inputs: vec![source],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    match filter {
        Some(filter) => {
            objects::select_matching(lowering, scope, cards, MAXIMUM_BOUNDED_ITEMS, filter)
        }
        None => Ok(cards),
    }
}
