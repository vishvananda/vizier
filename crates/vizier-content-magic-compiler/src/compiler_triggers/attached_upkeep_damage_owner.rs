//! Attached creature damage at its Aura controller's upkeep.

use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerEffect, TriggerStep,
};
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DAMAGE_SOURCE_CAPTURE, IR_VERSION,
    Operation, Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

pub(crate) fn deal_damage_to_owner(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    let trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::AttachedObjectDealsDamageToOwner { amount },
            }],
        ),
        "trigger.attached_creature_upkeep_owner_damage",
        "trigger.attached_creature_upkeep_owner_damage",
    )
}

pub(crate) fn lower(amount: i64) -> Program {
    let aura = Register::new(0, ValueType::Object);
    let source = Register::new(3, ValueType::Object);
    let owner = Register::new(1, ValueType::Player);
    let damage = Register::new(2, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![aura],
        captures: vec![CaptureSpec {
            tag: DAMAGE_SOURCE_CAPTURE,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::OwnerQuery,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: source,
                kind: QueryKind::AttachedObject,
                inputs: vec![aura],
            },
            Operation::Capture {
                capture_tag: DAMAGE_SOURCE_CAPTURE,
                value: source,
            },
            Operation::Query {
                out: owner,
                kind: QueryKind::ObjectOwner,
                inputs: vec![source],
            },
            Operation::ConstInt {
                out: damage,
                value: amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![owner, damage],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
pub(super) fn assert_packet_contracts() {
    tests::enslave_compiles_renders_and_uses_the_attached_creature_as_damage_source();
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::{AbilityKind, AbilitySpec, RulesTextRenderer};

    pub(super) fn enslave_compiles_renders_and_uses_the_attached_creature_as_damage_source() {
        let source = r#"{"oracle_id":"879ba7c4-4557-4166-adb0-b52454816e5a","name":"Enslave","layout":"normal","mana_cost":"{4}{B}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nYou control enchanted creature.\nAt the beginning of your upkeep, enchanted creature deals 1 damage to its owner.","colors":["B"],"keywords":["Enchant"]}"#;
        let ruleset = crate::default_ruleset().expect("default ruleset");
        let compiled = crate::compile_json_line(source, &ruleset)
            .unwrap_or_else(|error| panic!("Enslave compile failed: {error:#?}"));
        let trigger = compiled
            .abilities
            .iter()
            .find(|ability| ability.mechanic_id == "trigger.attached_creature_upkeep_owner_damage")
            .expect("attached creature upkeep trigger");
        let spec = AbilitySpec::from_ast(&trigger.ast);
        assert_eq!(spec.kind, AbilityKind::Triggered);
        assert!(matches!(
            spec.effects.as_slice(),
            [crate::EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::AttachedObjectDealsDamageToOwner { amount: 1 }
            }]
        ));
        let program = lower(1);
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::ObjectOwner,
                ..
            }
        )));
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Capture {
                capture_tag: DAMAGE_SOURCE_CAPTURE,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("link ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered text"),
            "Enchant creature\nYou control enchanted creature.\nAt the beginning of your upkeep, enchanted creature deals 1 damage to its owner."
        );
    }
}
