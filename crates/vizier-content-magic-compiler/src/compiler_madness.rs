//! Madness frame evidence and the typed discard trigger.

use crate::semantic_tag::procedures::EFFECT_RESOLVE_MADNESS;
use crate::{
    AbilityAst, AbilityZone, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerSpec,
    TriggerSubject,
};
use std::collections::BTreeSet;
use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
};

pub(super) fn trigger_ast() -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(TriggerSpec {
            event: crate::TriggerEventKind::ZoneChange,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: Some(AbilityZone::Hand),
            to_zone: Some(AbilityZone::Exile),
            zone_change_reason: crate::ZoneChangeReasonFilter::Discard,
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
        effects: vec![EffectSpec::ResolveMadness],
        duration: None,
    }
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    matches!(effect, EffectSpec::ResolveMadness).then(|| Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::MadnessChoice),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MadnessChoice,
                inputs: Vec::new(),
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if !matches!(effect, EffectSpec::ResolveMadness) {
        return false;
    }
    crate::semantic_tag::hash_extended_tag(hash, EFFECT_RESOLVE_MADNESS);
    true
}

pub(super) fn parse_registered_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.keyword.madness.mana",
            mechanic: "casting.madness",
            recognizer: (),
            fixtures: &["fixtures/cards/registered-keyword-procedures.jsonl"],
        }])
        .expect("Madness registration has fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    use vizier_content_text::syntax_evidence::descriptors;
    descriptors(parse_registered_registry())
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn oracle_madness_roundtrips_as_a_distinct_cost() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007235","name":"Generic Mad Creature","layout":"normal","mana_cost":"{4}{B}","type_line":"Creature — Vampire","oracle_text":"Madness {2}{B} (If you discard this card, discard it into exile. When you do, cast it for its madness cost or put it into your graveyard.)","power":"3","toughness":"3","keywords":["Madness"]}"#;
        let compiled = crate::compile_json_line(source, &ruleset).expect("madness compiles");
        assert_eq!(
            compiled.card.faces[0].madness_cost,
            Some(crate::ManaCostExpr {
                symbols: vec![
                    crate::ManaSymbol::Generic(2),
                    crate::ManaSymbol::Kind(crate::ManaKind::Black)
                ]
            })
        );
        assert!(compiled.card.keywords.is_empty());
        assert!(compiled.coverage.mechanic_ids.contains("casting.madness"));
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let pack = crate::compile_cardpack_artifact(source, &evidence).expect("cardpack");
        let loaded = crate::load_cardpack(&pack).expect("load cardpack");
        let face = &loaded.catalog.faces[0];
        assert_ne!(face.madness_cost, Some(face.mana_cost));
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .expect("render rules text");
        assert_eq!(rendered, "Madness {2}{B}");
        // Both metadata extensions can occupy the same face without changing
        // the target's suspend marker or dropping either alternative cost.
        let both = source
            .replace(
                "Madness {2}{B} (If you discard",
                "Suspend 3—{B}\\nMadness {2}{B} (If you discard",
            )
            .replace("[\"Madness\"]", "[\"Suspend\",\"Madness\"]");
        let compiled = crate::compile_json_line(&both, &ruleset).expect("both costs compile");
        let evidence = crate::draft_evidence(&[compiled]).expect("both evidence");
        let bytes = crate::compile_cardpack_artifact(&both, &evidence).expect("both cardpack");
        let loaded = crate::load_cardpack(&bytes).expect("both load");
        let face = &loaded.catalog.faces[0];
        assert_eq!(
            face.suspend
                .as_ref()
                .expect("suspend retained")
                .time_counters,
            3
        );
        assert!(face.madness_cost.is_some());
        assert_ne!(
            face.suspend.as_ref().unwrap().cost,
            face.madness_cost.unwrap()
        );
    }
}
