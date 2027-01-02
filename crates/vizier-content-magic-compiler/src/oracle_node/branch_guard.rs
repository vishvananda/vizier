//! The tests of an "if" branch: one Boolean, all of several, or one of
//! several. Each operand is evaluated before the branch, once.
//!
//! Work: at most eight tests. One branch repeats once for each test.

use oracle_ir_grammar::model::ir;
use vizier_rules::{Operation, Register};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::emit::Emitter;
use super::{condition_leaf, flow, turn_history};

/// Bounded Boolean operands evaluated in the current resolution frame.
pub(super) enum Tests {
    Flat {
        tests: Vec<(Register, bool)>,
        any: bool,
    },
    AnyWithAll {
        all: Vec<(Register, bool)>,
        alternate: (Register, bool),
    },
}

/// A condition in a branch slot can use a bounded conjunction or disjunction
/// of boolean operands.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Lowered<Tests> {
    // What the card keeps of its cast is one test, not two.
    if let Some(value) = super::held_as_cast::read(lowering, scope, condition) {
        return Ok(Tests::Flat {
            tests: vec![(value, false)],
            any: false,
        });
    }
    if let Some(grouped) = grouped_any(lowering, scope, condition) {
        return grouped;
    }
    let equivalent = condition_leaf::normalized(condition);
    let condition = equivalent.as_ref().unwrap_or(condition);
    if let Some(holds) = super::object_condition::group_all(lowering, scope, condition) {
        return holds.map(|(value, inverted)| Tests::Flat {
            tests: vec![(value, inverted)],
            any: false,
        });
    }
    // The Void ability word has one engine flag for its two histories.
    let (name, parts, any) = if let ir::Condition::AllOf(parts) = condition {
        ("AllOf", parts, false)
    } else if let ir::Condition::AnyOf(parts) = condition
        && !turn_history::void_history(condition)
    {
        ("AnyOf", parts, true)
    } else {
        return guarded(lowering, scope, condition).map(|(value, accepted)| {
            let mut tests = vec![(value, false)];
            tests.extend(accepted.map(|accepted| (accepted, false)));
            Tests::Flat { tests, any: false }
        });
    };
    if parts.is_empty() || parts.len() > 8 {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Slot("bounded combination"),
        ));
    }
    let lowered = lowering.each(name, parts, |lowering, part| {
        let (part, inverted) = flow::polarity(part);
        if any || inverted {
            flow::lower_condition(lowering, scope, part).map(|value| (value, inverted, None))
        } else {
            guarded(lowering, scope, part).map(|(value, accepted)| (value, false, accepted))
        }
    })?;
    let mut tests = Vec::new();
    for (value, inverted, accepted) in lowered {
        tests.push((value, inverted));
        tests.extend(accepted.map(|accepted| (accepted, false)));
    }
    Ok(Tests::Flat { tests, any })
}

/// A condition that must hold, with the answer to the offer that it also
/// needs. Every other place refuses such a condition.
fn guarded(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Lowered<(Register, Option<Register>)> {
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Result { result, .. },
        ..
    } = condition
    else {
        return flow::lower_condition(lowering, scope, condition).map(|value| (value, None));
    };
    let accepted = scope.declinable_moves.remove(&result.0);
    let value = flow::lower_condition(lowering, scope, condition);
    if let Some(accepted) = accepted {
        scope.declinable_moves.insert(result.0, accepted);
    }
    value.map(|value| (value, accepted))
}

/// The target of a declined move keeps its facts. Only a conjunction can add
/// the answer to the offer, and it takes the entry out for its part.
pub(super) fn refuse_declined(
    lowering: &mut Lowering,
    scope: &Scope,
    condition: &ir::Condition,
) -> Lowered<()> {
    if declinable(scope, condition).is_none() {
        return Ok(());
    }
    Err(lowering.refuse(
        "Condition",
        condition,
        NodeCapability::Engine("\"this way\" of a declined move outside a conjunction"),
    ))
}

/// "Exiled this way" of an offered move also needs that the offer was taken
/// (rule 608.2d).
fn declinable(scope: &Scope, condition: &ir::Condition) -> Option<Register> {
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Result { result, .. },
        ..
    } = condition
    else {
        return None;
    };
    scope.declinable_moves.get(&result.0).copied()
}

/// A bounded conjunction and one alternative, limited to initial spell
/// resolution with one permanent target. Leaf semantics stay with their
/// ordinary condition owners; this only composes their Boolean results.
fn grouped_any(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Tests>> {
    use super::bindings::{Extent, Resolution};
    let ir::Condition::AnyOf(parts) = condition else {
        return None;
    };
    let ([ir::Condition::AllOf(all), alternate] | [alternate, ir::Condition::AllOf(all)]) =
        parts.as_slice()
    else {
        return None;
    };
    if !(2..=7).contains(&all.len())
        || scope.resolution != Resolution::Spell
        || scope.extent != Extent::Branch
        || !scope.whole_step
        || !scope.final_step
        || !scope.emitter.body_is_empty()
        || !scope.bindings.single_permanent_target()
    {
        return None;
    }
    // Only current target card-type tests and actual mana-spent tests have
    // been established in this initial-resolution composition. No other
    // leaf acquires a new evaluation moment through this owner.
    let mut saw_payment = false;
    let mut saw_target = false;
    for leaf in all.iter().chain(std::iter::once(alternate)) {
        if super::spent_mana::mana_spent_at_least(leaf).is_some() {
            saw_payment = true;
        } else if matches!(leaf, ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Target { slot, index: 0 },
            filter: ir::ObjectFilter::CardType(_),
        } if slot.0 == 0)
        {
            saw_target = true;
        } else {
            return None;
        }
    }
    if !saw_payment || !saw_target {
        return None;
    }
    Some((|| {
        let all = lowering.each("AllOf", all, |lowering, leaf| {
            flow::lower_condition(lowering, scope, leaf).map(|value| (value, false))
        })?;
        let alternate = flow::lower_condition(lowering, scope, alternate)?;
        Ok(Tests::AnyWithAll {
            all,
            alternate: (alternate, false),
        })
    })())
}

/// The operations that run `then` where the tests hold and `otherwise` where
/// they do not. Several tests repeat one branch, and every copy of it takes its
/// own continuation slots, so the engine can tell the copies apart.
pub(super) fn branches(
    tests: Tests,
    then: Vec<Operation>,
    otherwise: Vec<Operation>,
    emitter: &mut Emitter,
) -> Vec<Operation> {
    let (tests, any) = match tests {
        Tests::Flat { tests, any } => (tests, any),
        Tests::AnyWithAll {
            all,
            alternate: (alternate, inverted),
        } => {
            let mut alternate_then = then.clone();
            own_slots(&mut alternate_then, emitter);
            let otherwise_group = branches(
                Tests::Flat {
                    tests: all,
                    any: false,
                },
                then,
                otherwise,
                emitter,
            );
            return vec![flow::conditional(
                alternate,
                inverted,
                alternate_then,
                otherwise_group,
            )];
        }
    };
    let (first, repeated) = if any {
        (otherwise, then)
    } else {
        (then, otherwise)
    };
    let count = tests.len();
    let mut repeated = Some(repeated);
    let mut block = first;
    for (position, (test, inverted)) in tests.into_iter().rev().enumerate() {
        // The last use moves the branch and keeps its slots.
        let copy = if position + 1 == count {
            repeated.take()
        } else {
            repeated.clone().map(|mut copy| {
                own_slots(&mut copy, emitter);
                copy
            })
        }
        .unwrap_or_default();
        let (then, otherwise) = if any { (copy, block) } else { (block, copy) };
        block = vec![flow::conditional(test, inverted, then, otherwise)];
    }
    block
}

/// Give every decision of a copied block a new continuation slot.
fn own_slots(operations: &mut [Operation], emitter: &mut Emitter) {
    for operation in operations {
        if let Operation::Choose {
            continuation_slot, ..
        }
        | Operation::ApplyAction {
            continuation_slot: Some(continuation_slot),
            ..
        } = operation
        {
            *continuation_slot = emitter.continuation();
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            own_slots(then_operations, emitter);
            own_slots(else_operations, emitter);
        } else if let Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } = operation
        {
            own_slots(operations, emitter);
        }
    }
}

#[cfg(test)]
mod grouped_tests {
    use super::*;
    use vizier_rules::{ActionKind, ObjectPredicate, QueryKind, ValueType};

    fn result(ops: &[Operation], bits: [bool; 3]) -> bool {
        let [op] = ops else {
            panic!("expected one branch operation")
        };
        if let Operation::ConstBool { value, .. } = op {
            return *value;
        }
        let Operation::If {
            condition,
            then_operations,
            else_operations,
        } = op
        else {
            panic!("unexpected branch operation: {op:?}");
        };
        result(
            if bits[usize::from(condition.index)] {
                then_operations
            } else {
                else_operations
            },
            bits,
        )
    }

    fn slots(ops: &[Operation], out: &mut Vec<u16>) {
        for operation in ops {
            if let Operation::ApplyAction {
                continuation_slot: Some(slot),
                ..
            } = operation
            {
                out.push(*slot);
            }
            for block in vizier_rules::register_flow::blocks(operation) {
                slots(block, out);
            }
        }
    }

    fn has_destroy(ops: &[Operation]) -> bool {
        ops.iter().any(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::DestroyObject,
                    ..
                }
            ) || vizier_rules::register_flow::blocks(op)
                .into_iter()
                .any(has_destroy)
        })
    }

    #[test]
    fn conjunction_or_alternative_has_the_expected_truth_table() {
        let first = Register::new(0, ValueType::Bool);
        let second = Register::new(1, ValueType::Bool);
        let alternate = Register::new(2, ValueType::Bool);
        let marker = Register::new(3, ValueType::Bool);
        let yes = vec![Operation::ConstBool {
            out: marker,
            value: true,
        }];
        let no = vec![Operation::ConstBool {
            out: marker,
            value: false,
        }];
        let ops = branches(
            Tests::AnyWithAll {
                all: vec![(first, false), (second, false)],
                alternate: (alternate, false),
            },
            yes,
            no,
            &mut Emitter::default(),
        );
        for a in [false, true] {
            for b in [false, true] {
                for c in [false, true] {
                    assert_eq!(result(&ops, [a, b, c]), (a && b) || c);
                }
            }
        }
    }

    #[test]
    fn repeated_body_gets_distinct_continuation_slots() {
        let mut emitter = Emitter::default();
        let original = emitter.continuation();
        let body = vec![Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs: vec![],
            continuation_slot: Some(original),
            item_bound: 1,
        }];
        let bits = |index| (Register::new(index, ValueType::Bool), false);
        let operations = branches(
            Tests::AnyWithAll {
                all: vec![bits(0), bits(1)],
                alternate: bits(2),
            },
            body,
            vec![],
            &mut emitter,
        );
        let mut found = Vec::new();
        slots(&operations, &mut found);
        assert_eq!(found.len(), 2);
        assert_ne!(found[0], found[1]);
        assert!(found.contains(&original));
    }

    fn condition() -> ir::Condition {
        let mana = |color: &str| {
            serde_json::json!({"kind":"Compare", "args":{
                "left":{"kind":"ManaSpent", "args":{"object":{"kind":"Source"},
                    "filter":{"colors":[color], "snow":false}, "aggregation":"Count"}},
                "test":{"kind":"Compare", "args":{"comparison":"GreaterOrEqual", "value":{"kind":"Constant", "args":1}}}
            }})
        };
        serde_json::from_value(serde_json::json!({
            "kind":"AnyOf", "args":[{"kind":"AllOf", "args":[mana("Green"), mana("White")]},
                {"kind":"ObjectMatches", "args":{"object":{"kind":"Target", "args":{"slot":0,"index":0}},
                    "filter":{"kind":"CardType", "args":"Creature"}}}]
        })).unwrap()
    }

    fn spell_scope(permanent: bool) -> Scope {
        let mut scope = Scope {
            resolution: super::super::bindings::Resolution::Spell,
            extent: super::super::bindings::Extent::Branch,
            whole_step: true,
            final_step: true,
            ..Scope::default()
        };
        let target = scope.emitter.parameter(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, permanent);
        scope
    }

    #[test]
    fn grouping_really_lowers_and_rejects_unproven_frames() {
        let mut good = spell_scope(true);
        let parameters = good.emitter.parameters().to_vec();
        assert!(matches!(
            grouped_any(&mut Lowering::default(), &mut good, &condition()),
            Some(Ok(_))
        ));
        assert_eq!(good.emitter.parameters(), parameters);
        let mut not_permanent = spell_scope(false);
        assert!(grouped_any(&mut Lowering::default(), &mut not_permanent, &condition()).is_none());
        let mut extra = spell_scope(true);
        let second = extra.emitter.parameter(ValueType::Target);
        extra.bindings.bind_target(1, 0, second, true);
        assert!(grouped_any(&mut Lowering::default(), &mut extra, &condition()).is_none());
        let mut later = spell_scope(true);
        let r = later.emitter.register(ValueType::Bool);
        later.emitter.push(Operation::ConstBool {
            out: r,
            value: true,
        });
        assert!(grouped_any(&mut Lowering::default(), &mut later, &condition()).is_none());
        let mut nested = spell_scope(true);
        nested.whole_step = false;
        assert!(grouped_any(&mut Lowering::default(), &mut nested, &condition()).is_none());
        let mut activated = spell_scope(true);
        activated.resolution = super::super::bindings::Resolution::Activated;
        assert!(grouped_any(&mut Lowering::default(), &mut activated, &condition()).is_none());
    }

    #[test]
    fn printed_spell_keeps_paid_colors_target_and_destroy() {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"16da72a3-d980-4dd8-99f2-8191cce00978", "name":"Mythos of Nethroi",
            "layout":"normal", "mana_cost":"{2}{B}", "type_line":"Instant", "keywords":[],
            "oracle_text":"Destroy target nonland permanent if it's a creature or if {G}{W} was spent to cast this spell."
        })).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &rules);
        assert_eq!(path, super::super::CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let spell = &card.abilities[0];
        assert!(matches!(&spell.spec.targets[0].predicate,
            crate::TargetSpecPredicate::ObjectMatching { predicate: ObjectPredicate::Not(inner), .. }
                if matches!(inner.as_ref(), ObjectPredicate::CardTypes(_))));
        let operations = &spell.program.operations;
        let mut masks = Vec::new();
        for op in operations {
            let Operation::Query {
                kind: QueryKind::SpellManaSpent,
                inputs,
                ..
            } = op
            else {
                continue;
            };
            let [selector] = inputs.as_slice() else {
                panic!("one selector")
            };
            let mask = operations
                .iter()
                .find_map(|item| {
                    let Operation::ConstInt { out, value } = item else {
                        return None;
                    };
                    (out == selector).then_some(*value)
                })
                .expect("selector constant");
            masks.push(mask);
        }
        assert_eq!(
            masks,
            vec![
                i64::from(crate::ManaColor::Green.runtime_bit()),
                i64::from(crate::ManaColor::White.runtime_bit())
            ]
        );
        assert!(has_destroy(operations));
    }
}

#[cfg(test)]
mod declinable_tests {
    use super::*;
    use crate::oracle_node::object_condition::Moved;
    use vizier_rules::ValueType;

    /// A scope after an offered exile of a target card, and "a creature card
    /// is exiled this way".
    fn declined() -> (Scope, ir::Condition, Register) {
        let mut scope = Scope::default();
        let target = scope.emitter.parameter(ValueType::Target);
        scope.bindings.card_targets.insert(target);
        scope.moved_targets.insert(0, Moved::Target(target));
        let accepted = scope.emitter.register(ValueType::Bool);
        scope.declinable_moves.insert(0, accepted);
        let condition = ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Result {
                result: ir::ResultId(0),
                phase: ir::ObjectPhase::After,
                index: 0,
            },
            filter: serde_json::from_value(serde_json::json!({
                "kind": "CardType", "args": "Creature"
            }))
            .unwrap(),
        };
        (scope, condition, accepted)
    }

    fn held() -> ir::Condition {
        ir::Condition::Compare {
            left: ir::Expr::Constant(1),
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
        }
    }

    fn accepted_is_tested(condition: &ir::Condition, mut scope: Scope, accepted: Register) {
        let tests = lower(&mut Lowering::default(), &mut scope, condition).unwrap();
        let Tests::Flat { tests, any: false } = tests else {
            panic!("a conjunction");
        };
        assert!(tests.contains(&(accepted, false)));
        assert_eq!(scope.declinable_moves.get(&0), Some(&accepted));
    }

    #[test]
    fn a_part_of_a_conjunction_also_needs_the_taken_offer() {
        let (scope, condition, accepted) = declined();
        accepted_is_tested(&condition, scope, accepted);
        let (scope, condition, accepted) = declined();
        accepted_is_tested(
            &ir::Condition::AllOf(vec![condition, held()]),
            scope,
            accepted,
        );
    }

    #[test]
    fn a_part_of_an_alternative_is_refused() {
        let (mut scope, condition, _) = declined();
        let either = ir::Condition::AnyOf(vec![condition, held()]);
        assert!(lower(&mut Lowering::default(), &mut scope, &either).is_err());
        let (mut scope, condition, _) = declined();
        scope.declinable_moves.clear();
        let either = ir::Condition::AnyOf(vec![condition, held()]);
        assert!(lower(&mut Lowering::default(), &mut scope, &either).is_ok());
    }
}
