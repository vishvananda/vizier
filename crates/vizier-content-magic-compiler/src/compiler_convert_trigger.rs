//! Convert's conditional followup composes the canonical face action and token proposal.
use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerEventKind,
    TriggerSubject,
};
use vizier_rules::Program;

pub(crate) fn parity_token(
    odd: bool,
    token: crate::TokenSpec,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.event = TriggerEventKind::SpellCast;
    trigger.step = None;
    trigger.subject = TriggerSubject::Any;
    trigger.object_filter = Some(crate::TargetSpecPredicate::Spell);
    let mut ast = crate::ability_spec::trigger_ast(
        trigger,
        vec![EffectSpec::ConvertThenCreateToken { token }],
    );
    if let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast {
        trigger.observation_condition =
            Some(crate::TriggerObservationCondition::SpellManaValueParity { odd });
    }
    (
        ast,
        "trigger.convert_parity_token",
        "layout.convert.parity_token",
    )
}

pub(crate) fn lower(effect: &EffectSpec) -> Option<Program> {
    if !matches!(effect, EffectSpec::ConvertThenCreateToken { .. }) {
        return None;
    }
    Some(vizier_content_magic::convert_program::then_token())
}

#[cfg(test)]
pub(crate) fn assertions() {
    let sources = include_str!("../../../fixtures/cards/foundation-convert-triggers.jsonl");
    let rules = crate::default_ruleset().unwrap();
    let compiled = sources
        .lines()
        .map(|line| crate::compile_json_line(line, &rules).unwrap())
        .collect::<Vec<_>>();
    let evidence = crate::draft_evidence(&compiled).unwrap();
    let bytes = crate::compile_cardpack_artifact(sources, &evidence).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    let card = &pack.catalog.cards[0];
    for face in &card.faces {
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_face(card.id, *face);
        assert!(report.is_complete(), "{:?}", report.errors);
    }
}
