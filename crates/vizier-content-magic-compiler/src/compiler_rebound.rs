//! Rebound's printed keyword lowers to a delayed, optional free-cast action.

use crate::{
    AbilityAst, AbilityZone, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerStep,
};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
};

pub(super) fn rebound() -> (AbilityAst, &'static str, &'static str) {
    let mut ast = crate::ability_spec::step_trigger_ast(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
        EffectSpec::ReboundChoice,
    );
    // This definition supplies the delayed trigger's program. It is armed only
    // by a successfully resolving spell, never by ordinary step observation.
    if let AbilityAst::TriggeredEffects { active_zones, .. } = &mut ast {
        *active_zones = vec![AbilityZone::Stack];
    }
    (ast, "keyword.rebound", "casting.rebound")
}

pub(super) fn remove_lowered_keyword(
    card: &mut crate::source::NormalizedCard,
    abilities: &[crate::CompiledAbility],
) {
    if abilities
        .iter()
        .any(|ability| ability.mechanic_id == "casting.rebound")
    {
        card.keywords
            .retain(|keyword| !keyword.eq_ignore_ascii_case("Rebound"));
    }
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    matches!(effect, EffectSpec::ReboundChoice).then(|| Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ReboundChoice),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ReboundChoice,
                inputs: Vec::new(),
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if !matches!(effect, EffectSpec::ReboundChoice) {
        return false;
    }
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::procedures::EFFECT_RESOLVE_REBOUND,
    );
    true
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn printed_rebound_lowers_and_roundtrips() {
        let ruleset = crate::default_ruleset().unwrap();
        {
            let text = "Rebound";
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007288", "name":"Generic Rebound Draw", "layout":"normal", "mana_cost":"{U}", "type_line":"Instant", "oracle_text":format!("Target player gains 3 life.\n{text}"), "keywords":["Rebound"]}).to_string();
            let compiled = crate::compile_json_line(&source, &ruleset).unwrap();
            assert!(compiled.coverage.mechanic_ids.contains("casting.rebound"));
            assert!(compiled.card.keywords.is_empty());
            let ability = compiled
                .abilities
                .iter()
                .find(|ability| ability.mechanic_id == "casting.rebound")
                .unwrap();
            assert!(ability.program.operations.iter().any(|op| matches!(
                op,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::ReboundChoice,
                    ..
                }
            )));
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            let rendered =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id)
                    .plain_text(&loaded.catalog)
                    .unwrap();
            assert_eq!(rendered, "Target player gains 3 life.\nRebound");
        }
    }
}
