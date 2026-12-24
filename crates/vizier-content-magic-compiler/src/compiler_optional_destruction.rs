//! Compositional lowering for an optional bounded destruction followed by an
//! ordinary effect.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, QueryKind, Register, SelectorKind, ValueType,
};

use crate::{
    AbilityKind, AbilitySpec, EffectCondition, EffectRecipient, EffectSpec, ObjectSetExtremum,
    ObjectSetSelector,
};

pub(super) fn lower_effects(spec: &AbilitySpec) -> Option<Program> {
    lower_ordered_effects(&spec.effects).or_else(|| lower_choice_effect(spec))
}

fn lower_ordered_effects(effects: &[EffectSpec]) -> Option<Program> {
    let [
        EffectSpec::Conditional {
            condition: choice_condition,
            effect: choice_effect,
            otherwise: None,
        },
        EffectSpec::Conditional {
            condition: source_condition,
            effect: source_effect,
            otherwise: None,
        },
    ] = effects
    else {
        return None;
    };
    let EffectSpec::ChooseAndDestroyOneObject {
        selector,
        extremum,
        regeneration_allowed,
        optional,
    } = choice_effect.as_ref()
    else {
        return None;
    };
    if choice_condition != source_condition
        || !matches!(
            source_effect.as_ref(),
            EffectSpec::DestroyObject {
                recipient: EffectRecipient::Target,
                regeneration_allowed: true,
            }
        )
        || extremum.is_some()
        || !plain_region_selector(selector)
    {
        return None;
    }
    let EffectCondition::ObjectInRegion {
        object: EffectRecipient::Source,
        region,
    } = choice_condition
    else {
        return None;
    };
    if *region != selector.region {
        return None;
    }

    Some(guarded_destruction(
        *region,
        selector.nontoken,
        *regeneration_allowed,
        *optional,
    ))
}

/// A resolution choice followed by destruction of the source. Both
/// actions share the source-presence guard and regeneration policy.
pub(crate) fn guarded_destruction(
    region: vizier_rules::RegionKind,
    nontoken: bool,
    regeneration_allowed: bool,
    optional: bool,
) -> Program {
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let source_region = Register::new(2, ValueType::Region);
    let source_is_present = Register::new(3, ValueType::Bool);
    let candidates = Register::new(4, ValueType::ObjectSet);
    let source_target = Register::new(5, ValueType::Target);
    let regeneration = Register::new(6, ValueType::Bool);
    let optional_choice = Register::new(7, ValueType::Bool);
    let mut operations = vec![
        Operation::ResolveRegion {
            out: source_region,
            kind: region,
            owner: None,
        },
        Operation::Query {
            out: source_is_present,
            kind: QueryKind::ObjectInRegion,
            inputs: vec![source, source_region],
        },
        Operation::Select {
            out: candidates,
            selector: SelectorKind::ObjectsInRegion,
            inputs: vec![source_region],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
    ];
    let choice_candidates = filter_tokens(&mut operations, candidates, nontoken);
    operations.extend([
        Operation::ConstBool {
            out: regeneration,
            value: regeneration_allowed,
        },
        Operation::ConstBool {
            out: optional_choice,
            value: optional,
        },
        Operation::If {
            condition: source_is_present,
            then_operations: vec![
                Operation::AsTarget {
                    out: source_target,
                    input: source,
                },
                Operation::ApplyAction {
                    kind: ActionKind::ChooseAndDestroyOneObject,
                    inputs: vec![player, choice_candidates, regeneration, optional_choice],
                    continuation_slot: Some(0),
                    item_bound: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::ApplyAction {
                    kind: ActionKind::DestroyObject,
                    inputs: vec![source_target, regeneration],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ],
            else_operations: Vec::new(),
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ChooseAndDestroyOneObject),
            Capability::CoreAction(ActionKind::DestroyObject),
        ]),
        operations,
    }
}

fn lower_choice_effect(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::ChooseAndDestroyOneObject {
            selector,
            extremum,
            regeneration_allowed,
            optional,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if selector.region != vizier_rules::RegionKind::Battlefield
        || selector.permanent_types.is_empty()
        || selector.controller.is_some()
        || !selector.required_subtypes.is_empty()
        || !selector.excluded_subtypes.is_empty()
    {
        return None;
    }
    let player = Register::new(0, ValueType::Player);
    let battlefield = Register::new(1, ValueType::Region);
    let permanent_types = Register::new(2, ValueType::Int);
    let candidates = Register::new(3, ValueType::ObjectSet);
    let selected = Register::new(4, ValueType::ObjectSet);
    let regeneration = Register::new(5, ValueType::Bool);
    let optional_choice = Register::new(6, ValueType::Bool);
    let type_mask = selector
        .permanent_types
        .iter()
        .fold(0_i64, |mask, permanent_type| {
            mask | i64::from(permanent_type.runtime_bit())
        });
    let mut operations = vec![
        Operation::ResolveRegion {
            out: battlefield,
            kind: vizier_rules::RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: permanent_types,
            value: type_mask,
        },
        Operation::Select {
            out: candidates,
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs: vec![battlefield, permanent_types],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
    ];
    let candidates = filter_tokens(&mut operations, candidates, selector.nontoken);
    let action_candidates = match extremum {
        Some(ObjectSetExtremum::LeastPower) => {
            let indestructible = Register::new(9, ValueType::Int);
            let destroyable = Register::new(10, ValueType::ObjectSet);
            operations.extend([
                Operation::Select {
                    out: selected,
                    selector: SelectorKind::ObjectsInSetWithLeastPower,
                    inputs: vec![candidates],
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::ConstInt {
                    out: indestructible,
                    value: crate::GrantedKeyword::Indestructible.runtime_tag(),
                },
                Operation::Select {
                    out: destroyable,
                    selector: SelectorKind::ObjectsInSetWithoutKeyword,
                    inputs: vec![selected, indestructible],
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                },
            ]);
            destroyable
        }
        None => candidates,
    };
    operations.extend([
        Operation::ConstBool {
            out: regeneration,
            value: *regeneration_allowed,
        },
        Operation::ConstBool {
            out: optional_choice,
            value: *optional,
        },
        Operation::ApplyAction {
            kind: ActionKind::ChooseAndDestroyOneObject,
            inputs: vec![player, action_candidates, regeneration, optional_choice],
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: match spec.kind {
            AbilityKind::Triggered => ProgramKind::TriggerResolution,
            AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
            AbilityKind::Static => return None,
        },
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ChooseAndDestroyOneObject),
        ]),
        operations,
    })
}

fn filter_tokens(
    operations: &mut Vec<Operation>,
    candidates: Register,
    nontoken: bool,
) -> Register {
    if !nontoken {
        return candidates;
    }
    let filtered = Register::new(8, ValueType::ObjectSet);
    operations.push(Operation::Select {
        out: filtered,
        selector: SelectorKind::ObjectsInSetWithoutTokens,
        inputs: vec![candidates],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    filtered
}

fn plain_region_selector(selector: &ObjectSetSelector) -> bool {
    selector.permanent_types.is_empty()
        && selector.controller.is_none()
        && selector.required_subtypes.is_empty()
        && selector.excluded_subtypes.is_empty()
}

#[cfg(test)]
mod tests {
    use vizier_rules::{ActionKind, Operation, QueryKind, SelectorKind};

    #[test]
    fn upkeep_destruction_uses_typed_extremal_selection() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000188","name":"Any Honey","layout":"normal","mana_cost":"{G}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, destroy the creature with the least power. It can't be regenerated. If two or more creatures are tied for least power, you choose one of them."}"#;
        let rules = crate::default_ruleset().expect("ruleset");
        let current = crate::compile_oracle_fixture(source, &rules).unwrap();
        let node = &current.abilities[0];
        assert!(node.display.is_some());
        let operations = &node.program.operations;
        let index = operations
            .iter()
            .position(|op| {
                matches!(
                    op,
                    Operation::Select {
                        selector: SelectorKind::ObjectsInSetWithLeastPower,
                        ..
                    }
                )
            })
            .expect("minimum across all creatures");
        assert!(
            operations[index + 1..]
                .iter()
                .any(|op| matches!(op, Operation::SelectMatching { .. }))
        );
        assert!(operations[index + 1..].iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::ChooseAndDestroyOneObject,
                ..
            }
        )));
        assert!(
            operations
                .iter()
                .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
        );
    }

    #[cfg(feature = "oracle-grammar")]
    #[test]
    fn nontargeting_permanent_choice_compiles_without_card_identity_dispatch() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000177","name":"Generic Falling Artifact","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{1}, {T}: If this artifact is on the battlefield, flip it onto the battlefield from a height of at least one foot. If this artifact turns over completely at least once during the flip, destroy all nontoken permanents it touches. Then destroy this artifact."}"#;
        let grammar = crate::OracleGrammarCompiler::load().expect("pinned grammar");
        let compiled = grammar
            .compile_json_line(source, &ruleset)
            .expect("deterministic ability");
        assert!(compiled.abilities[0].display.is_some());
        let activation = compiled.abilities[0]
            .spec
            .activation
            .as_ref()
            .expect("activation");
        assert!(activation.taps_source);
        assert_eq!(
            activation.mana_cost,
            Some(crate::ManaCostExpr {
                symbols: vec![crate::ManaSymbol::Generic(1)],
            })
        );
        assert!(compiled.abilities[0].spec.targets.is_empty());
        let operations = &compiled.abilities[0].program.operations;
        assert!(
            operations
                .iter()
                .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
        );
        assert!(operations.iter().any(|operation| matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ObjectInRegion,
                ..
            }
        )));
        let nontoken_candidates = operations
            .iter()
            .find_map(|operation| match operation {
                Operation::Select {
                    selector: SelectorKind::ObjectsInSetWithoutTokens,
                    out,
                    ..
                } => Some(*out),
                _ => None,
            })
            .expect("nontoken candidates");
        assert!(operations.iter().any(|operation| {
            let Operation::If {
                then_operations, ..
            } = operation
            else {
                return false;
            };
            then_operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::ChooseAndDestroyOneObject,
                        inputs,
                        ..
                    } if inputs.get(1) == Some(&nontoken_candidates)
                )
            })
        }));
    }
}
