use std::collections::BTreeSet;

use crate::{
    AbilityAst, AbilityZone, EffectRecipient, EffectSpec, TriggerControllerScope, TriggerSubject,
};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    QueryKind, Register, ValueType,
};

use super::event_ast::{ZoneChangeTriggerParts, zone_change_effect_trigger_ast};

pub(crate) fn trigger() -> (AbilityAst, &'static str, &'static str) {
    (
        zone_change_effect_trigger_ast(
            ZoneChangeTriggerParts {
                from_zone: None,
                to_zone: Some(AbilityZone::Battlefield),
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                permanent_types: Vec::new(),
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::EnteredTappedPermanent,
            },
            None,
            EffectSpec::SetTapped {
                tapped: false,
                recipient: EffectRecipient::ResolutionObject { index: 0 },
            },
        ),
        "trigger.controlled_permanent_enters_tapped_untap",
        "trigger.controlled_permanent_enters_tapped_untap",
    )
}

pub(crate) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::SetTapped {
        tapped: false,
        recipient: EffectRecipient::ResolutionObject { index: 0 },
    } = effect
    else {
        return None;
    };
    let entered = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let current = Register::new(2, ValueType::Object);
    let target = Register::new(3, ValueType::Target);
    let tapped = Register::new(4, ValueType::Bool);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![entered, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::SetObjectTapped),
        ]),
        operations: vec![
            Operation::Query {
                out: current,
                kind: QueryKind::CurrentObject,
                inputs: vec![entered],
            },
            Operation::AsTarget {
                out: target,
                input: current,
            },
            Operation::ConstBool {
                out: tapped,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![target, tapped],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn controlled_tapped_entry_trigger_compiles_and_renders() {
        let source = r#"{"oracle_id":"dba16032-66c1-4ccb-9d65-d41ac550d182","name":"Amulet of Vigor","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"Whenever a permanent you control enters tapped, untap it.","keywords":[]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("amulet trigger");
        let trigger = compiled.abilities[0]
            .spec
            .trigger
            .as_ref()
            .expect("trigger");
        assert_eq!(trigger.subject, TriggerSubject::EnteredTappedPermanent);
        assert_eq!(
            trigger.controller_scope,
            TriggerControllerScope::SourceController
        );
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("rendered");
        assert_eq!(
            rendered,
            "Whenever a permanent you control enters tapped, untap it."
        );
    }
}
