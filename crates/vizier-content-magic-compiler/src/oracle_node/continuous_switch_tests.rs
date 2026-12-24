//! A resolved switch is an identity-preserving layer-7d contribution.
use crate::oracle_node::CompilePath;
use vizier_rules::ContributionKind;

#[test]
fn switch_lowers_a_zero_operand_contribution_bound_to_its_target() {
    let source = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000ca71","name":"Switch Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Switch target creature's power and toughness until end of turn."}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let contribution = &card.abilities[0].continuous_programs[0];
    assert!(matches!(
        vizier_content_magic::decode_static_operation(contribution),
        Ok(vizier_content_magic::StaticOperation::SwitchPowerToughness { target_capture: 0 })
    ));
    assert_eq!(ContributionKind::SwitchPowerToughness.inputs(), &[]);
    assert_eq!(
        ContributionKind::from_tag(ContributionKind::SwitchPowerToughness.tag()),
        Some(ContributionKind::SwitchPowerToughness)
    );
    assert_eq!(ContributionKind::from_tag(255), None);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
