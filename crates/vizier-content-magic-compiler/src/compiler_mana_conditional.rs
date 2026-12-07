//! Conditional resource production composes ordinary selectors and branches.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IntegerComparison, Operation,
    Program, ProgramKind, QueryKind, RegionKind, Register, ValueType,
};

use crate::compiler_object_set::{RegisterAllocator, select_objects};
use crate::{EffectCondition, EffectRecipient, EffectSpec, ObjectSetSelector};

pub(crate) fn resource_branches(
    conditions: Vec<ObjectSetSelector>,
    base: &EffectSpec,
    result: EffectSpec,
) -> EffectSpec {
    conditions
        .into_iter()
        .rev()
        .fold(result, |result, selector| EffectSpec::Conditional {
            condition: EffectCondition::ObjectSetNonEmpty(Box::new(selector)),
            effect: Box::new(result),
            otherwise: Some(Box::new(base.clone())),
        })
}

pub(crate) fn controlled_land(subtypes: Vec<String>) -> Option<ObjectSetSelector> {
    if subtypes.is_empty()
        || !subtypes
            .iter()
            .all(|subtype| crate::compiler_land_subtypes::is_land_subtype(subtype))
    {
        return None;
    }
    Some(ObjectSetSelector {
        color: None,
        color_negated: false,
        region: RegionKind::Battlefield,
        region_owner: None,
        permanent_types: vec![crate::PermanentType::Land],
        controller: Some(EffectRecipient::AbilityController),
        owner: None,
        required_subtypes: subtypes,
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    })
}

pub(crate) fn lower(effect: &EffectSpec) -> Option<Program> {
    let player = Register::new(0, ValueType::Player);
    let mut registers = RegisterAllocator::after(player);
    let mut operations = lower_branch(effect, player, &mut registers)?;
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ActivatedCost,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::AddResource),
        ]),
        operations,
    })
}

fn lower_branch(
    effect: &EffectSpec,
    player: Register,
    registers: &mut RegisterAllocator,
) -> Option<Vec<Operation>> {
    match effect {
        crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
            choices,
            recipient: crate::ResourceRecipient::ActivatingPlayer,
            stored_kind: None,
            dynamic_count: None,
            validation: false,
        }) => {
            let [choice] = choices.as_slice() else {
                return None;
            };
            let (color, amount) = crate::ability_spec::single_mana_output(choice)?;
            let kind = registers.next(ValueType::Int);
            let quantity = registers.next(ValueType::Int);
            Some(vec![
                Operation::ConstInt {
                    out: kind,
                    value: color as i64,
                },
                Operation::ConstInt {
                    out: quantity,
                    value: i64::from(amount),
                },
                Operation::ApplyAction {
                    kind: ActionKind::AddResource,
                    inputs: vec![player, kind, quantity],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ])
        }
        EffectSpec::Conditional {
            condition: EffectCondition::ObjectSetNonEmpty(selector),
            effect,
            otherwise: Some(otherwise),
        } => {
            let (mut operations, objects) = select_objects(
                selector,
                None,
                Some((EffectRecipient::AbilityController, player)),
                registers,
            )?;
            let size = registers.next(ValueType::Int);
            let zero = registers.next(ValueType::Int);
            let condition = registers.next(ValueType::Bool);
            operations.extend([
                Operation::Query {
                    out: size,
                    kind: QueryKind::ObjectSetSize,
                    inputs: vec![objects],
                },
                Operation::ConstInt {
                    out: zero,
                    value: 0,
                },
                Operation::CompareInt {
                    out: condition,
                    left: size,
                    right: zero,
                    comparison: IntegerComparison::GreaterThan,
                },
                Operation::If {
                    condition,
                    then_operations: lower_branch(effect, player, registers)?,
                    else_operations: lower_branch(otherwise, player, registers)?,
                },
            ]);
            Some(operations)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        ReminderPolicy, RulesTextRenderer, compile_cardpack_artifact, compile_json_line,
        default_ruleset, draft_evidence, encode_cardpack, load_cardpack,
    };

    #[test]
    fn conditional_mana_composes_subtype_predicates_and_round_trips_complete_text() {
        let ruleset = default_ruleset().expect("ruleset");
        for (condition, mana) in [
            ("a Forest", "{G}{G}"),
            ("an Urza's Power-Plant and an Urza's Tower", "{C}{C}"),
            ("an Urza's Mine and an Urza's Tower", "{C}{C}"),
            ("an Urza's Mine and an Urza's Power-Plant", "{C}{C}{C}"),
        ] {
            let oracle =
                format!("{{T}}: Add {{C}}. If you control {condition}, add {mana} instead.");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000328",
                "name": "Generic Conditional Source", "layout": "normal", "type_line": "Artifact",
                "oracle_text": oracle,
            })
            .to_string();
            let compiled = compile_json_line(&source, &ruleset).expect("conditional mana");
            let evidence = draft_evidence(&[compiled]).expect("evidence");
            let bytes =
                compile_cardpack_artifact(&source, &evidence).expect("conditional artifact");
            let loaded = load_cardpack(&bytes).expect("conditional artifact restored");
            assert_eq!(
                encode_cardpack(&loaded).expect("re-encode conditional artifact"),
                bytes
            );
            let text = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
                .render_card(loaded.catalog.cards[0].id)
                .plain_text(&loaded.catalog)
                .expect("complete conditional render");
            assert_eq!(text, oracle);
        }
    }
}
