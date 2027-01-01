//! Putting on one object the counters that another has or had (rules 121.1
//! and 122.8). A named kind is one count and one change for each recipient.
//! Every kind together is the action that reads the counters of a permanent, or
//! of a departed one, once and places them in one batch.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, IntegerComparison, MAXIMUM_BOUNDED_ITEMS, ObjectPredicate, Operation,
    ProposalKind, QueryKind, ValueType,
};

use super::super::bindings::{Extent, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability, Refused};
use super::super::operation::{apply, choose_kind, propose, smaller_number};
use super::super::{choose, object_refs, objects, vocabulary};

/// How many counters of the named kind each recipient gets.
#[derive(Clone, Copy)]
enum Copies {
    All,
    AtMostOne,
}

pub(in crate::oracle_node) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::DuplicateCounters {
        from,
        to,
        copies,
        kind,
    } = operation
    else {
        unreachable!()
    };
    let mode = match (kind, copies) {
        (None, ir::CounterCopies::All) => Ok(None),
        (Some(kind), ir::CounterCopies::All) => Ok(Some((kind, Copies::All))),
        (Some(kind), ir::CounterCopies::One | ir::CounterCopies::OneOfEachKind) => {
            Ok(Some((kind, Copies::AtMostOne)))
        }
        (None, ir::CounterCopies::OneOfEachKind) => {
            return another_of_each(lowering, scope, operation, from, to);
        }
        (None, ir::CounterCopies::One) => {
            return another_of_chosen(lowering, scope, operation, from, to);
        }
        (None, ir::CounterCopies::UpToOne) => Err("choosing which kind of counter to copy"),
        (Some(_), ir::CounterCopies::UpToOne) => Err("an optional copied counter"),
        (None, ir::CounterCopies::OneMissing) => {
            return one_missing(lowering, scope, operation, from, to);
        }
        (Some(_), ir::CounterCopies::OneMissing) => {
            Err("choosing a counter of a kind that the recipient lacks")
        }
        (None, ir::CounterCopies::OneOfEachKindDistributed) => {
            return distribute_kinds(lowering, scope, operation, from, to);
        }
        (Some(_), ir::CounterCopies::OneOfEachKindDistributed) => {
            Err("distributing copied counters of each kind")
        }
    };
    let mode = mode.map_err(|missing| gap(lowering, operation, missing))?;
    let donor = match from {
        ir::CounterSource::On(ir::Recipients::Objects(ir::ObjectSet::One(donor))) => donor,
        ir::CounterSource::On(_) => {
            return Err(gap(
                lowering,
                operation,
                "copying the counters of other than one object",
            ));
        }
        ir::CounterSource::EventPut => {
            return Err(gap(
                lowering,
                operation,
                "copying the counters that an event put",
            ));
        }
    };
    match mode {
        Some((kind, copies)) => one_kind(lowering, scope, donor, to, kind, copies),
        None => every_kind(lowering, scope, operation, donor, to),
    }
}

/// The first set is read after creation. Only the actual creation
/// receipt supplies recipients, including any additional tokens created.
fn distribute_kinds(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    from: &ir::CounterSource,
    to: &ir::Recipients,
) -> Lowered<()> {
    let missing = "distributing copied counters between created permanents";
    let ir::CounterSource::On(ir::Recipients::Objects(
        donors @ ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            ..
        },
    )) = from
    else {
        return Err(gap(lowering, operation, missing));
    };
    let ir::Recipients::Objects(created @ ir::ObjectSet::Created(receipt)) = to else {
        return Err(gap(lowering, operation, missing));
    };
    if !scope.creations.contains_key(&receipt.0)
        || scope.resolution != super::super::bindings::Resolution::Spell
        || scope.paying_cost
        || scope.loop_player.is_some()
        || !scope.final_step
    {
        return Err(gap(lowering, operation, missing));
    }
    let objects::Objects::Set(recipients, _) = objects::lower_objects(lowering, scope, created)?
    else {
        return Err(gap(lowering, operation, missing));
    };
    let objects::Objects::Set(holders, _) = objects::lower_objects(lowering, scope, donors)? else {
        return Err(gap(lowering, operation, missing));
    };
    let chooser = scope.controller();
    apply(
        scope,
        ActionKind::DistributeCopiedCounterKinds,
        vec![chooser, holders, recipients],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

fn gap(lowering: &mut Lowering, operation: &ir::Operation, missing: &'static str) -> Refused {
    lowering.refuse("Operation", operation, NodeCapability::Engine(missing))
}

/// "For each kind of counter on X, give X another counter of that kind": the
/// one permanent or player that the announcement targets (rule 122.1).
fn another_of_each(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    from: &ir::CounterSource,
    to: &ir::Recipients,
) -> Lowered<()> {
    let target = same_target(from, to)
        .and_then(|(slot, index)| scope.bindings.target(slot, index))
        .ok_or_else(|| {
            gap(
                lowering,
                operation,
                "giving one more counter of each kind that a recipient has",
            )
        })?;
    // The action reads the recipient as it is when the program runs.
    if scope.emitter.changes_counters() {
        scope.counts_after_change = true;
    }
    let recipient = objects::as_target(scope, target.register);
    apply(
        scope,
        ActionKind::GiveAnotherOfEachCounter,
        vec![recipient],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

/// "Choose a counter on target permanent or player. Give that permanent or
/// player another counter of that kind": the controller chooses the kind as
/// the instruction resolves (rules 608.2d and 122.1). Without a counter
/// nothing is asked (rule 609.3).
fn another_of_chosen(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    from: &ir::CounterSource,
    to: &ir::Recipients,
) -> Lowered<()> {
    let missing = "choosing which kind of counter to copy";
    let target = same_target(from, to)
        .and_then(|(slot, index)| scope.bindings.target(slot, index))
        .filter(|_| scope.loop_player.is_none())
        .ok_or_else(|| gap(lowering, operation, missing))?;
    let recipient = objects::as_target(scope, target.register);
    let one = scope.emitter.constant(1);
    let place = scope.emitter.constant(0);
    let tag = choose_kind(scope, recipient, one, place);
    let delta = scope.emitter.constant(1);
    propose(
        scope,
        ProposalKind::CounterChange,
        Capability::CounterChangeProposal,
        &[recipient, tag, delta],
    );
    Ok(())
}

/// Choose a counter from a controlled permanent, then add it only when the
/// announced permanent does not already have that kind. The donor is not a
/// target, and the recipient can also be the donor.
fn one_missing(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    from: &ir::CounterSource,
    to: &ir::Recipients,
) -> Lowered<()> {
    let missing = "choosing a counter of a kind that the recipient lacks";
    let ir::CounterSource::On(ir::Recipients::Objects(
        donor_set @ ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter:
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        },
    )) = from
    else {
        return Err(gap(lowering, operation, missing));
    };
    let ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    })) = to
    else {
        return Err(gap(lowering, operation, missing));
    };
    let target = scope
        .bindings
        .target(0, 0)
        .filter(|target| target.permanent && target.register.value_type == ValueType::Target)
        .filter(|_| scope.loop_player.is_none() && !scope.paying_cost)
        .ok_or_else(|| gap(lowering, operation, missing))?;
    if scope.emitter.changes_counters() {
        scope.counts_after_change = true;
    }
    let objects::Objects::Set(domain, bound) = lowering.field("from", |lowering| {
        objects::lower_objects(lowering, scope, donor_set)
    })?
    else {
        return Err(gap(lowering, operation, missing));
    };
    let eligible = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::SelectMatching {
        out: eligible,
        objects: domain,
        predicate: ObjectPredicate::CounterCount {
            kind: None,
            comparison: IntegerComparison::GreaterThanOrEqual,
            value: 1,
        },
        inputs: Vec::new(),
        maximum: bound,
    });
    let size = scope.emitter.register(ValueType::Int);
    let zero = scope.emitter.constant(0);
    let present = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: size,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![eligible],
    });
    scope.emitter.push(Operation::CompareInt {
        out: present,
        comparison: IntegerComparison::GreaterThan,
        left: size,
        right: zero,
    });
    let chooser = scope.controller();
    let extent = std::mem::replace(&mut scope.extent, Extent::Branch);
    scope.emitter.open_block();
    let chosen = choose::select(scope, chooser, eligible, 1, true);
    let donor = scope.emitter.register(ValueType::Object);
    scope.emitter.push(Operation::Query {
        out: donor,
        kind: QueryKind::SoleObject,
        inputs: vec![chosen],
    });
    let donor = objects::as_target(scope, donor);
    let one = scope.emitter.constant(1);
    let place = scope.emitter.constant(0);
    let tag = choose_kind(scope, donor, one, place);
    let count = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: count,
        kind: QueryKind::ObjectCounterCount,
        inputs: vec![target.register, tag],
    });
    let absent = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: absent,
        comparison: IntegerComparison::Equal,
        left: count,
        right: zero,
    });
    scope.emitter.open_block();
    propose(
        scope,
        ProposalKind::CounterChange,
        Capability::CounterChangeProposal,
        &[target.register, tag, one],
    );
    let change = scope.emitter.close_block();
    scope.emitter.push(Operation::If {
        condition: absent,
        then_operations: change,
        else_operations: Vec::new(),
    });
    let choice = scope.emitter.close_block();
    scope.extent = extent;
    scope.emitter.push(Operation::If {
        condition: present,
        then_operations: choice,
        else_operations: Vec::new(),
    });
    Ok(())
}

/// The one announced target that both gives and receives, when they are the
/// same object or the same player.
fn same_target(from: &ir::CounterSource, to: &ir::Recipients) -> Option<(u16, u16)> {
    let ir::CounterSource::On(from) = from else {
        return None;
    };
    let same_kind = matches!(
        (from, to),
        (ir::Recipients::Objects(_), ir::Recipients::Objects(_))
            | (ir::Recipients::Players(_), ir::Recipients::Players(_))
    );
    named_target(from).filter(|from| same_kind && named_target(to) == Some(*from))
}

/// The kind and place of one announced target that the words name alone.
fn named_target(recipients: &ir::Recipients) -> Option<(u16, u16)> {
    if let ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index })) =
        recipients
    {
        Some((slot.0, *index))
    } else if let ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::Target {
        slot,
        index,
    })) = recipients
    {
        Some((slot.0, *index))
    } else {
        None
    }
}

/// The donor's count, read once, on each recipient.
fn one_kind(
    lowering: &mut Lowering,
    scope: &mut Scope,
    donor: &ir::ObjectRef,
    recipients: &ir::Recipients,
    kind: &oracle_ir::counter::CounterKind,
    copies: Copies,
) -> Lowered<()> {
    let counter = lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?;
    scope
        .keywords
        .extend(crate::GrantedKeyword::from_counter(counter));
    objects::each_recipient(
        lowering,
        scope,
        recipients,
        |lowering, scope| {
            let donor = lowering.field("from", |lowering| {
                object_refs::known(lowering, scope, donor)
            })?;
            // The resolution cursor commits an earlier change first.
            if scope.emitter.changes_counters() {
                scope.counts_after_change = true;
            }
            let tag = scope.emitter.constant(counter.runtime_tag());
            let count = scope.emitter.register(ValueType::Int);
            scope.emitter.require(Capability::StateQuery);
            scope.emitter.push(Operation::Query {
                out: count,
                kind: QueryKind::ObjectReferenceCounterCount,
                inputs: vec![donor, tag],
            });
            let count = match copies {
                Copies::All => count,
                Copies::AtMostOne => {
                    let one = scope.emitter.constant(1);
                    smaller_number(scope, one, count)
                }
            };
            Ok((tag, count))
        },
        |scope, recipient, (tag, count)| {
            propose(
                scope,
                ProposalKind::CounterChange,
                Capability::CounterChangeProposal,
                &[recipient, tag, count],
            );
        },
    )
}

/// Rules 122.8 and 608.2h: every kind that the donor has, or had when it left
/// the battlefield, on each recipient.
fn every_kind(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    donor: &ir::ObjectRef,
    recipients: &ir::Recipients,
) -> Lowered<()> {
    // The action reads the donor as it is when the program runs.
    if scope.emitter.changes_counters() {
        scope.counts_after_change = true;
    }
    let single = |lowering: &mut Lowering, scope: &mut Scope, recipient| {
        let recipient = objects::as_target(scope, recipient);
        let donor = lowering.field("from", |lowering| {
            object_refs::known(lowering, scope, donor)
        })?;
        put_retained(scope, donor, recipient);
        Ok(())
    };
    let other = "copying every kind of counter onto a recipient that is not a permanent";
    match recipients {
        ir::Recipients::Objects(ir::ObjectSet::Targets(slot)) | ir::Recipients::Targets(slot) => {
            let Some(group) = scope.bindings.group(slot.0).filter(|group| group.permanent) else {
                return Err(gap(lowering, operation, other));
            };
            // The deployed program of an observed departure binds its own
            // inputs.
            if group.maximum == 1
                && slot.0 == 0
                && scope
                    .emitter
                    .duplicate_to_group(group.targets, group.objects)
            {
                return Ok(());
            }
            objects::for_each_selected(lowering, scope, group.objects, group.maximum, single)
        }
        ir::Recipients::Objects(ir::ObjectSet::One(object)) => {
            if let ir::ObjectRef::Target { slot, index } = object
                && !scope
                    .bindings
                    .target(slot.0, *index)
                    .is_some_and(|target| target.permanent)
            {
                return Err(gap(lowering, operation, other));
            }
            let recipient = lowering.field("to", |lowering| {
                objects::lower_object(lowering, scope, object)
            })?;
            single(lowering, scope, recipient)
        }
        ir::Recipients::Objects(set) => {
            let recipients = lowering.field("to", |lowering| {
                objects::lower_objects(lowering, scope, set)
            })?;
            match recipients {
                objects::Objects::One(recipient) => single(lowering, scope, recipient),
                objects::Objects::Set(set, maximum) => {
                    objects::for_each_selected(lowering, scope, set, maximum, single)
                }
            }
        }
        ir::Recipients::Players(_)
        | ir::Recipients::Union(_)
        | ir::Recipients::AttackedBy(_)
        | ir::Recipients::Target { .. }
        | ir::Recipients::Chosen
        | ir::Recipients::DamagedByEvent => Err(gap(lowering, operation, other)),
    }
}

/// Every kind of one object's counters on one recipient, as one action.
pub(in crate::oracle_node) fn put_retained(
    scope: &mut Scope,
    donor: vizier_rules::Register,
    recipient: vizier_rules::Register,
) {
    apply(
        scope,
        ActionKind::DuplicateDepartedCounters,
        vec![donor, recipient],
        MAXIMUM_BOUNDED_ITEMS,
    );
}

#[cfg(test)]
mod one_missing_tests {
    use super::*;
    use crate::oracle_node::bindings::{Bindings, Resolution};
    use serde_json::{Value, json};
    use vizier_rules::{DecisionKind, ProgramKind, SelectorKind};

    fn shape() -> Value {
        json!({"kind":"DuplicateCounters","args":{
            "from":{"On":{"kind":"Objects","args":{"kind":"Zone","args":{
                "scope":{"Shared":"Battlefield"},"kind":"Permanent",
                "filter":{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}
            }}}},
            "to":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
            "copies":"OneMissing","kind":null
        }})
    }

    fn scope(permanent: bool) -> Scope {
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            bindings: Bindings::with_source(),
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, permanent);
        scope.emitter.require(Capability::TargetValidation);
        scope.emitter.push(Operation::ValidateTarget {
            target,
            target_spec: 0,
        });
        scope
    }

    fn lower_value(value: Value, scope: &mut Scope) -> Lowered<()> {
        let op = serde_json::from_value(value).expect("typed duplicate operation");
        lower(&mut Lowering::default(), scope, &op)
    }

    #[test]
    fn chooses_donor_and_kind_before_testing_recipient() {
        let mut scope = scope(true);
        let recipient = scope.bindings.target(0, 0).unwrap().register;
        lower_value(shape(), &mut scope).unwrap();
        let program = scope.emitter.finish(ProgramKind::TriggerResolution);
        let positions = vizier_rules::choice_prefix::waiting_positions(&program).unwrap();
        assert_eq!(positions.len(), 2);
        assert!(vizier_rules::choice_prefix::staged_sequence(&program));
        let staged = vizier_rules::choice_prefix::staged_choice(&program, &positions[1]).unwrap();
        assert_eq!(staged.selections.len(), 1);
        assert_eq!(
            staged.selections[0].capture,
            vizier_rules::SELECTED_OBJECTS_CAPTURE
        );
        assert!(staged.targets.contains(&recipient.index));
        let operations = &program.operations;
        let eligible = operations
            .iter()
            .find_map(|op| {
                let Operation::SelectMatching {
                    out,
                    predicate:
                        ObjectPredicate::CounterCount {
                            kind: None,
                            comparison: IntegerComparison::GreaterThanOrEqual,
                            value: 1,
                        },
                    ..
                } = op
                else {
                    return None;
                };
                Some(*out)
            })
            .expect("positive counter domain");
        let (size, zero, present) = operations
            .iter()
            .find_map(|op| {
                let Operation::Query {
                    out,
                    kind: QueryKind::ObjectSetSize,
                    inputs,
                } = op
                else {
                    return None;
                };
                (inputs.as_slice() == [eligible]).then_some(*out)
            })
            .and_then(|size| {
                operations.iter().find_map(|op| {
                    let Operation::CompareInt {
                        out,
                        comparison: IntegerComparison::GreaterThan,
                        left,
                        right,
                    } = op
                    else {
                        return None;
                    };
                    (*left == size).then_some((size, *right, *out))
                })
            })
            .expect("nonempty donor guard");
        assert!(operations.iter().any(|op| matches!(op,
            Operation::ConstInt { out, value: 0 } if *out == zero)));
        let _ = size;
        let choices = operations
            .iter()
            .find_map(|op| {
                let Operation::If {
                    condition,
                    then_operations,
                    else_operations,
                } = op
                else {
                    return None;
                };
                (*condition == present && else_operations.is_empty()).then_some(then_operations)
            })
            .expect("choices only with a donor");
        let selection = choices
            .iter()
            .position(|op| {
                matches!(op,
            Operation::ApplyAction { kind: ActionKind::ObjectSelection, inputs, .. }
                if inputs.len() == 3 && inputs.get(1) == Some(&eligible))
            })
            .unwrap();
        let Operation::ApplyAction { inputs, .. } = &choices[selection] else {
            unreachable!();
        };
        let chooser = inputs[0];
        let selected_count = inputs[2];
        assert!(choices.iter().any(|op| matches!(op,
            Operation::ConstInt { out, value: 1 } if *out == selected_count)));
        let donor = choices
            .iter()
            .find_map(|op| {
                let Operation::Query {
                    out,
                    kind: QueryKind::SoleObject,
                    ..
                } = op
                else {
                    return None;
                };
                Some(*out)
            })
            .unwrap();
        let donor_target = choices
            .iter()
            .find_map(|op| {
                let Operation::AsTarget { out, input } = op else {
                    return None;
                };
                (*input == donor).then_some(*out)
            })
            .unwrap();
        let kind_select = choices
            .iter()
            .position(|op| {
                matches!(op,
            Operation::Select { selector: SelectorKind::CounterKindsToRemove, inputs, .. }
                if inputs.first() == Some(&donor_target))
            })
            .unwrap();
        let kind_choice = choices
            .iter()
            .position(|op| {
                matches!(
                    op,
                    Operation::Choose {
                        player,
                        kind: DecisionKind::CounterKind,
                        ..
                    } if *player == chooser
                )
            })
            .unwrap();
        let (count_index, tag, count) = choices
            .iter()
            .enumerate()
            .find_map(|(index, op)| {
                let Operation::Query {
                    out,
                    kind: QueryKind::ObjectCounterCount,
                    inputs,
                } = op
                else {
                    return None;
                };
                let [target, tag] = inputs.as_slice() else {
                    return None;
                };
                (*target == recipient).then_some((index, *tag, *out))
            })
            .unwrap();
        assert!(selection < kind_select && kind_select < kind_choice && kind_choice < count_index);
        assert!(choices.iter().any(|op| matches!(op,
            Operation::Query { out, kind: QueryKind::CounterKindTag, .. } if *out == tag)));
        let absent = choices
            .iter()
            .find_map(|op| {
                let Operation::CompareInt {
                    out,
                    comparison: IntegerComparison::Equal,
                    left,
                    right,
                } = op
                else {
                    return None;
                };
                (*left == count && *right == zero).then_some(*out)
            })
            .unwrap();
        assert!(choices.iter().any(|op| matches!(op,
            Operation::If { condition, then_operations, else_operations }
                if *condition == absent && else_operations.is_empty() && then_operations.iter().any(|op|
                    matches!(op, Operation::ProposeEvent { kind: ProposalKind::CounterChange, inputs }
                        if inputs.first() == Some(&recipient) && inputs.get(1) == Some(&tag))))));
    }

    #[test]
    fn refuses_other_donors_recipients_and_kinds() {
        let mut wrong_control = shape();
        wrong_control["args"]["from"]["On"]["args"]["args"]["filter"] = json!({"kind":"Any"});
        let mut wrong_zone = shape();
        wrong_zone["args"]["from"]["On"]["args"]["args"]["scope"] = json!({"Shared":"Graveyard"});
        let mut wrong_target = shape();
        wrong_target["args"]["to"]["args"]["args"]["args"]["slot"] = json!(1);
        for value in [wrong_control, wrong_zone, wrong_target] {
            assert!(lower_value(value, &mut scope(true)).is_err());
        }
        assert!(lower_value(shape(), &mut scope(false)).is_err());
        assert!(lower_value(shape(), &mut Scope::default()).is_err());
        let mut named: ir::Operation = serde_json::from_value(shape()).unwrap();
        if let ir::Operation::DuplicateCounters { kind, .. } = &mut named {
            *kind = Some(oracle_ir::counter::CounterKind::Named(
                oracle_ir::counter::CounterName::QuestCounter,
            ));
        } else {
            panic!("expected duplicate counters");
        }
        assert!(lower(&mut Lowering::default(), &mut scope(true), &named).is_err());
    }
}
