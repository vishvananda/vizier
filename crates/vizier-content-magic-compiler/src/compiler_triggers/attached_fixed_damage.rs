//! Fixed damage tied to an Aura's attached creature.

use crate::{
    AbilityAst, AbilityKind, EffectRecipient, EffectSpec, NumberExpr, SourceTapCondition,
    TriggerControllerScope, TriggerStep, TriggerSubject,
};
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, ValueType,
};

pub(crate) fn entry_damage(amount: i64, legacy: bool) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::compiler_triggers::source_entry_trigger_ast(
            None,
            None,
            vec![attached_damage_effect(amount)],
        ),
        if legacy {
            "trigger.aura_named_legacy_enters_damage_attached_creature"
        } else {
            "trigger.aura_enters_damage_attached_creature"
        },
        "trigger.source_entry_attached_damage",
    )
}

pub(crate) fn upkeep_damage(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.subject = TriggerSubject::AttachedObject;
    (
        crate::ability_spec::trigger_ast(trigger, vec![attached_damage_effect(amount)]),
        "trigger.upkeep_damage_attached_creature",
        "trigger.upkeep_attached_damage",
    )
}

fn attached_damage_effect(amount: i64) -> EffectSpec {
    EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
        kind: (),
        amount: NumberExpr::Constant(amount),
        recipient: EffectRecipient::AttachedObject,
    })
}

pub(crate) fn lower_attached_object_damage(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Constant(amount),
            recipient: EffectRecipient::AttachedObject,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (spec.kind == AbilityKind::Triggered && *amount > 0).then_some(())?;

    let attached = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let amount_register = Register::new(2, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![attached, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::DamageProposal]),
        operations: vec![
            Operation::ConstInt {
                out: amount_register,
                value: *amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![attached, amount_register],
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn attached_entry_and_upkeep_damage_compile_with_damage_proposals() {
        let rules = crate::default_ruleset().expect("ruleset");
        for (index, text) in [
            "When this Aura enters, it deals 2 damage to enchanted creature.",
            "Whenever enchanted creature becomes tapped, this Aura deals 2 damage to that creature's controller.",
            "When Generic Attached Damage Aura enters the battlefield, it deals 2 damage to enchanted creature.",
            "At the beginning of your upkeep, this Aura deals 4 damage to enchanted creature.",
        ]
        .into_iter()
        .enumerate()
        {
            let source = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-0000000009{index:02}"),
                "name": "Generic Attached Damage Aura",
                "layout": "normal",
                "mana_cost": "{1}{R}",
                "type_line": "Enchantment — Aura",
                "oracle_text": format!("Enchant creature\n{text}"),
                "keywords": ["Enchant"]
            })
            .to_string();
            crate::compiler::assert_packet_artifact_round_trip(&source);
            let compiled = crate::compile_oracle_fixture(&source, &rules).unwrap_or_else(|failure| {
                panic!("Oracle compilation failed: {:#?}", failure.diagnostics)
            });
            let ability = compiled
                .abilities
                .iter()
                .find(|ability| ability.spec.kind == AbilityKind::Triggered)
                .expect("damage trigger");
            assert!(ability.spec.uses_attached_object());
            assert_eq!(ability.program.kind, ProgramKind::TriggerResolution);
            assert!(ability.program.operations.iter().any(|operation| matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    ..
                }
            )));
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
        }
    }
}
