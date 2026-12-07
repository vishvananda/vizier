//! Miracle frame evidence and typed casting cost registration.

use crate::CardCoverage;

use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

pub(crate) fn record(coverage: &mut CardCoverage) {
    coverage
        .syntax_forms
        .insert("keyword.miracle_mana".to_owned());
    coverage.mechanic_ids.insert("casting.miracle".to_owned());
}

pub(super) fn registered_cost_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.frame.miracle.mana",
            mechanic: "casting.miracle",

            recognizer: (),
            fixtures: &["fixtures/cards/registered-miracle-costs.jsonl"],
        }])
        .expect("miracle frame registration has fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    use vizier_content_text::syntax_evidence::descriptors;
    descriptors(registered_cost_registry())
}

use crate::semantic_tag::procedures::EFFECT_RESOLVE_MIRACLE;
use crate::{
    AbilityAst, AbilityZone, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerSpec,
    TriggerSubject,
};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
};

pub(crate) fn trigger_ast() -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(TriggerSpec {
            event: crate::TriggerEventKind::MiracleRevealed,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Source,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![AbilityZone::Hand],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::MiracleCastInstruction],
        duration: None,
    }
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    matches!(effect, EffectSpec::MiracleCastInstruction).then(|| Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::MiracleChoice),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MiracleChoice,
                inputs: Vec::new(),
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if !matches!(effect, EffectSpec::MiracleCastInstruction) {
        return false;
    }
    crate::semantic_tag::hash_extended_tag(hash, EFFECT_RESOLVE_MIRACLE);
    true
}
