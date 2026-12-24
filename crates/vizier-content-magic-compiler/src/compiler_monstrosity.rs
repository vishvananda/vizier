//! CR 701.37's keyword action, independent of the printed activation cost.
use std::collections::BTreeSet;

use crate::{AbilityKind, EffectSpec, NumberExpr, NumberVariable};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(super) fn lower_effect(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::Monstrosity { amount } = effect else {
        return None;
    };
    let target = Register::new(0, ValueType::Target);
    let quantity = Register::new(1, ValueType::Int);
    let mut parameters = vec![target];
    let mut operations = Vec::new();
    match amount {
        NumberExpr::Constant(value) if *value >= 0 => operations.push(Operation::ConstInt {
            out: quantity,
            value: *value,
        }),
        NumberExpr::Variable(NumberVariable::ChosenX) => parameters.push(quantity),
        _ => return None,
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::Monstrosity,
            inputs: vec![target, quantity],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::Monstrosity),
            Capability::CounterChangeProposal,
        ]),
        operations,
    })
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Monstrosity { amount } = effect else {
        return false;
    };
    crate::semantic_tag::hash_extended_tag(hash, crate::semantic_tag::objects::EFFECT_MONSTROSITY);
    vizier_content_magic::program_hash::hash_number(hash, Some(amount));
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        ruleset_for_cards,
    };
    use vizier_rules::{ActionKind, Operation};

    pub(crate) fn assertions() {
        oracle_quantities_costs_reminders_and_ir_round_trip();
        malformed_quantities_and_unbound_x_are_rejected();
    }

    fn oracle_quantities_costs_reminders_and_ir_round_trip() {
        let rules = default_ruleset().unwrap();
        for (cost, quantity, reminder) in [
            (
                "{5}{R}{R}",
                "3",
                " (If this creature isn't monstrous, put three +1/+1 counters on it and it becomes monstrous.)",
            ),
            ("{6}{G}", "4", ""),
            (
                "{X}{X}{G}",
                "X",
                " (If this creature isn't monstrous, put X +1/+1 counters on it and it becomes monstrous.)",
            ),
            ("{0}", "0", ""),
            ("{T}", "1", ""),
            (
                "{1}{G}",
                "1",
                " (If this creature isn't monstrous, put a +1/+1 counter on it and it becomes monstrous.)",
            ),
        ] {
            let oracle = format!("{cost}: Monstrosity {quantity}.{reminder}");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000150",
                "name": "Generic Monstrosity", "layout": "normal", "mana_cost": "{2}",
                "type_line": "Creature", "power": "2", "toughness": "3",
                "oracle_text": oracle, "keywords": ["Monstrosity"],
            })
            .to_string();
            let compiled =
                compile_json_line(&source, &rules).unwrap_or_else(|e| panic!("{oracle}: {e:?}"));
            assert!(
                compiled.abilities[0]
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(
                        op,
                        Operation::ApplyAction {
                            kind: ActionKind::Monstrosity,
                            ..
                        }
                    ))
            );
            let expected = oracle.strip_suffix(reminder).unwrap();
            let linked = ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
            let catalog = build_catalog(vec![compiled], &linked).unwrap();
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{oracle}: {:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), expected);
        }
    }

    fn malformed_quantities_and_unbound_x_are_rejected() {
        let rules = default_ruleset().unwrap();
        for oracle in [
            "{1}: Monstrosity X.",
            "{1}: Monstrosity -1.",
            "{1}: Monstrosity 3 extra.",
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000150",
                "name": "Generic Near Miss", "layout": "normal", "type_line": "Creature",
                "power": "2", "toughness": "3", "oracle_text": oracle,
            })
            .to_string();
            assert!(compile_json_line(&source, &rules).is_err(), "{oracle}");
        }
    }
}
