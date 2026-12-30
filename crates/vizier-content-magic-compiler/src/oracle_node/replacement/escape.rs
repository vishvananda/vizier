//! "This escapes with ...": counters, counter choices and tapping on entry of a
//! permanent only when it escaped (rules 614.1c and 702.138c).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ObjectPredicate, ObjectStateFact, Operation, ProgramKind};

use super::super::bindings::{Bindings, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::{NodeAbility, flow, group};

/// The source's own entry, only when it escaped.
pub(super) fn own_entry(objects: &ir::ObjectFilter) -> bool {
    let escaped = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::State(ir::ObjectState::Escaped))
    };
    let source = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
    };
    matches!(objects, ir::ObjectFilter::AllOf(parts)
        if matches!(parts.as_slice(), [a, b]
            if (escaped(a) && source(b)) || (source(a) && escaped(b))))
}

/// "This escapes with ...": the changes apply to the entry of a spell that
/// was cast with escape (rules 614.1c and 702.138c). The condition program
/// reads the cast method of the entering spell. A card that enters without a
/// cast did not escape.
pub(super) fn entry(lowering: &mut Lowering, body: &ir::Program) -> Lowered<NodeAbility> {
    if body.instructions.is_empty() {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine(
                "no escape entry change but counters, counter choices or tapping",
            ),
        ));
    }
    let mut scope = Scope::default();
    scope.emitter.read_only();
    scope.entering_source = true;
    scope.bindings = Bindings::with_source();
    let source = scope.source_object().ok_or_else(|| {
        lowering.refuse("Program", body, NodeCapability::Binding("entering source"))
    })?;
    scope.controller();
    let holds = flow::object_matches(
        lowering,
        &mut scope,
        source,
        ObjectPredicate::State(ObjectStateFact::Escaped),
        Vec::new(),
    )?;
    scope.emitter.push(flow::conditional(
        holds,
        false,
        Vec::new(),
        vec![Operation::Fail { code: 1 }],
    ));
    let program = scope.emitter.finish(ProgramKind::TriggerCondition);
    let mut parts = Vec::new();
    for instruction in &body.instructions {
        let Some(
            change @ (ir::EventChange::SetTapped(true)
            | ir::EventChange::AddCounters { .. }
            | ir::EventChange::Entry(ir::BattlefieldState::CountersOfChoice { .. })),
        ) = super::modification(instruction)
        else {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine(
                    "no escape entry change but counters, counter choices or tapping",
                ),
            ));
        };
        let change = lowering.field("operation", |lowering| {
            super::entry_change(lowering, change)
        })?;
        parts.push(group::NodePart {
            condition: Some(program.clone()),
            ..group::part(NodeAbility::Replacement(change), group::PartRole::Printed)
        });
    }
    Ok(group::printed_parts(parts))
}

/// "As this creature escapes, ...": each action gives its own part. Counters
/// are a change of the escaped entry, and "When it enters this way, ..."
/// triggers on that entry (rules 614.1c, 702.138c and 603.12a).
pub(in super::super) fn as_it_escapes(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    actions: &ir::Operand,
) -> Lowered<NodeAbility> {
    let ir::Operand::List(actions) = actions else {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("no escape actions but a list"),
        ));
    };
    let mut parts = Vec::new();
    for action in actions {
        match escape_action(action) {
            Some(EscapeAction::Change(change)) => {
                let changes = ir::Program {
                    instructions: vec![ir::Instruction::Effect {
                        result: ir::ResultId(u32::MAX),
                        operation: ir::Operation::ModifyEvent { change: *change },
                    }],
                };
                parts.extend(group::printed_abilities(entry(lowering, &changes)?));
            }
            Some(EscapeAction::Reflexive(body)) => {
                let trigger = escaped_entry(body.clone());
                parts.push(super::super::frame::lower_ability(lowering, &trigger)?);
            }
            None => {
                return Err(lowering.refuse(
                    "Operand",
                    action,
                    NodeCapability::Engine("no escape action of this form"),
                ));
            }
        }
    }
    Ok(group::printed_parts(
        parts
            .into_iter()
            .map(|part| group::part(part, group::PartRole::Printed))
            .collect(),
    ))
}

enum EscapeAction<'a> {
    Change(Box<ir::EventChange>),
    Reflexive(&'a ir::Program),
}

fn escape_action(action: &ir::Operand) -> Option<EscapeAction<'_>> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = action
    else {
        return None;
    };
    if family != "ReplacementActionWouldEnter" {
        return None;
    }
    match (form.as_str(), operands.as_slice()) {
        ("EntersWithNumberCounters", [ir::Operand::Number(amount), kind]) => Some(
            EscapeAction::Change(Box::new(ir::EventChange::AddCounters {
                kind: super::super::trigger::counter_operand(kind)?,
                amount: amount.clone(),
            })),
        ),
        ("ReflexiveEnters", [ir::Operand::Program(body)]) => Some(EscapeAction::Reflexive(body)),
        _ => None,
    }
}

/// "When this creature enters this way": the entry of the escaped source.
fn escaped_entry(body: ir::Program) -> ir::Ability {
    ir::Ability::Triggered {
        event: ir::EventSpec::ZoneChange {
            objects: ir::ObjectFilter::AllOf(vec![
                ir::ObjectFilter::State(ir::ObjectState::Escaped),
                ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            ]),
            from: None,
            to: ir::EventZone::Battlefield,
        },
        intervening_if: None,
        limits: ir::TriggerLimits::default(),
        announcement: ir::Announcement::empty(),
        body,
        resolution_exception: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use vizier_rules::{CounterKind, ObjectPredicate, ObjectStateFact, Operation};

    fn choice_body(choice: &Value) -> ir::Program {
        serde_json::from_value(json!({"instructions":[{"kind":"Effect","args":{
            "result":u32::MAX,"operation":{"kind":"ModifyEvent","args":{
                "change":{"Entry":{"CountersOfChoice":choice}}
            }}
        }}]}))
        .unwrap()
    }

    fn choice() -> Value {
        json!({"amount":{"kind":"Constant","args":1},"distinct":false,
            "kinds":[{"PowerToughness":[1,1]},{"Named":"FlyingCounter"}]})
    }

    #[test]
    fn escaped_choice_has_the_existing_cast_guard_and_choice_program() {
        let body = choice_body(&choice());
        let NodeAbility::Group(group) = entry(&mut Lowering::default(), &body).unwrap() else {
            panic!("conditional entry group")
        };
        let [part] = group.parts.as_slice() else {
            panic!("one replacement")
        };
        let condition = part.condition.as_ref().expect("escaped condition");
        let (matched, singleton) = condition
            .operations
            .iter()
            .find_map(|op| {
                let Operation::SelectMatching {
                    out,
                    objects,
                    predicate: ObjectPredicate::State(ObjectStateFact::Escaped),
                    ..
                } = op
                else {
                    return None;
                };
                Some((*out, *objects))
            })
            .expect("escaped source test");
        let source = condition
            .operations
            .iter()
            .find_map(|op| {
                let Operation::AsObjectSet { out, input } = op else {
                    return None;
                };
                (*out == singleton).then_some(*input)
            })
            .expect("singleton source");
        let result = condition
            .operations
            .iter()
            .find_map(|op| {
                let Operation::Query {
                    out,
                    kind: vizier_rules::QueryKind::ObjectInSet,
                    inputs,
                } = op
                else {
                    return None;
                };
                (inputs.as_slice() == [source, matched]).then_some(*out)
            })
            .expect("source membership test");
        // A false escaped test, as on an ordinary cast or a non-cast entry,
        // fails the condition before the entry choice can apply.
        assert!(condition.operations.iter().any(|op| matches!(op,
            Operation::If { condition, then_operations, else_operations }
            if *condition == result && then_operations.is_empty()
                && matches!(else_operations.as_slice(), [Operation::Fail { .. }])
        )));
        let NodeAbility::Replacement(replacement) = &part.ability else {
            panic!("replacement")
        };
        let selected = vizier_content_magic::entry_counter_choice::decode(&replacement.program)
            .unwrap()
            .unwrap();
        assert_eq!(selected.count, 1);
        assert_eq!(
            selected.kinds,
            [CounterKind::PlusOnePlusOne, CounterKind::Flying]
        );
        assert_eq!(selected.third, None);
    }

    #[test]
    fn escaped_choice_refuses_unsupported_declarations() {
        let mut invalid = Vec::new();
        let mut duplicate = choice();
        duplicate["kinds"][1] = duplicate["kinds"][0].clone();
        invalid.push(duplicate);
        let mut repeated = choice();
        repeated["amount"]["args"] = 2.into();
        invalid.push(repeated);
        let mut one_kind = choice();
        one_kind["kinds"].as_array_mut().unwrap().pop();
        invalid.push(one_kind);
        let mut unknown = choice();
        unknown["kinds"][1] = json!({"PowerToughness":[9,9]});
        invalid.push(unknown);
        for offered in invalid {
            assert!(entry(&mut Lowering::default(), &choice_body(&offered)).is_err());
        }
    }

    #[test]
    fn escaped_condition_requires_exactly_the_source_and_escaped_state() {
        let source = ir::ObjectFilter::SameObject(ir::ObjectRef::Source);
        let escaped = ir::ObjectFilter::State(ir::ObjectState::Escaped);
        assert!(own_entry(&ir::ObjectFilter::AllOf(vec![
            source.clone(),
            escaped.clone()
        ])));
        assert!(own_entry(&ir::ObjectFilter::AllOf(vec![
            escaped.clone(),
            source.clone()
        ])));
        assert!(!own_entry(&source));
        assert!(!own_entry(&escaped));
        assert!(!own_entry(&ir::ObjectFilter::AllOf(vec![
            source.clone(),
            source,
            escaped
        ])));
    }
}

#[cfg(test)]
mod condition_tests {
    use super::*;

    #[test]
    fn emitted_escape_entry_condition_is_recognized() {
        let body = ir::Program {
            instructions: vec![ir::Instruction::Effect {
                result: ir::ResultId(u32::MAX),
                operation: ir::Operation::ModifyEvent {
                    change: ir::EventChange::SetTapped(true),
                },
            }],
        };
        let ability = entry(&mut Lowering::default(), &body).expect("escape entry lowers");
        let NodeAbility::Group(group) = ability else {
            panic!("escape entry must produce a group");
        };
        let [part] = group.parts.as_slice() else {
            panic!("one entry change must produce one part");
        };
        let condition = part.condition.as_ref().expect("entry condition");
        assert!(vizier_content_magic::escaped_entry_condition::escaped_entry_condition(condition));
    }
}
