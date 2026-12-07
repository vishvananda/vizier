use super::super::{LowerRequest, default_ruleset, lower_and_record};
use crate::{CardCoverage, CoverageStatus, Layout, UnsupportedReason};
use std::collections::BTreeSet;
#[test]
fn refused_lowering_keeps_prior_abilities_and_attributes_only_a_diagnostic() {
    let mut coverage = CardCoverage {
        local_id: None,
        oracle_id: "pipeline-test".into(),
        layout: Layout::Normal,
        status: CoverageStatus::DataOnly,
        syntax_forms: BTreeSet::new(),
        mechanic_ids: BTreeSet::new(),
        required_capabilities: BTreeSet::new(),
        diagnostics: vec![],
    };
    let mut abilities = vec![];
    let request = |syntax| LowerRequest {
        ast: crate::compiler_draw::controller_draw_spell(1).0,
        syntax,
        mechanic: "draw.controller",
        source: "Draw a card.".into(),
        face: 3,
        ability: 7,
    };
    lower_and_record(
        request("accepted"),
        &default_ruleset().unwrap(),
        &mut abilities,
        &mut coverage,
    );
    assert_eq!(abilities.len(), 1);
    let before = coverage.clone();
    let empty = vizier_rules::RulesetBuilder::default().freeze().unwrap();
    lower_and_record(request("refused"), &empty, &mut abilities, &mut coverage);
    assert_eq!(abilities.len(), 1);
    assert_eq!(coverage.syntax_forms, before.syntax_forms);
    assert_eq!(coverage.mechanic_ids, before.mechanic_ids);
    assert_eq!(coverage.required_capabilities, before.required_capabilities);
    assert_eq!(coverage.diagnostics.len(), 1);
    let diagnostic = &coverage.diagnostics[0];
    assert_eq!(diagnostic.reason, UnsupportedReason::InvalidIr);
    assert_eq!((diagnostic.face, diagnostic.ability), (Some(3), Some(7)));
    assert!(
        diagnostic.detail.contains("DrawProposal"),
        "{}",
        diagnostic.detail
    );
}
