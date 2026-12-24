//! Convert's conditional followup composes the canonical face action and token proposal.
use crate::EffectSpec;
use vizier_rules::Program;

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
