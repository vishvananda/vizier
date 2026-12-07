use crate::{ReminderPolicy, RulesTextRenderer, build_catalog, default_ruleset, ruleset_for_cards};

#[test]
fn printed_ascend_branches_compile_and_render() {
    for (source, expected) in [
        (
            include_str!("../../vizier-compliance/src/testdata/printed-ascend/pride.json"),
            "Ascend\nCreatures you control get +1/+1 until end of turn. If you have the city's blessing, those creatures get +2/+2 until end of turn instead.",
        ),
        (
            include_str!("../../vizier-compliance/src/testdata/printed-ascend/secrets.json"),
            "Ascend\nDraw two cards. If you have the city's blessing, draw three cards instead.",
        ),
    ] {
        let rules = default_ruleset().unwrap();
        let card = crate::compile_oracle_fixture(source, &rules).expect("full printed Ascend card");
        let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card], &linked).unwrap();
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), expected);
        let evidence =
            crate::draft_evidence(&[crate::compile_oracle_fixture(source, &rules).unwrap()])
                .unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let decoded = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(decoded.is_complete(), "{:?}", decoded.errors);
        assert_eq!(decoded.plain_text(&loaded.catalog).unwrap(), expected);

        // A different query must never be rendered as the city's blessing.
        let mut wrong = loaded.catalog.clone();
        let guard = wrong
            .programs
            .iter_mut()
            .find_map(|program| match program.operations.first_mut() {
                Some(vizier_rules::Operation::Query { kind, .. })
                    if *kind == vizier_rules::QueryKind::PlayerHasCitysBlessing =>
                {
                    Some(kind)
                }
                _ => None,
            })
            .expect("blessing branch");
        *guard = vizier_rules::QueryKind::PlayerCelebration;
        let refused =
            RulesTextRenderer::new(&wrong, ReminderPolicy::None).render_card(wrong.cards[0].id);
        assert!(
            !refused.is_complete(),
            "wrong query rendered as a blessing branch"
        );
    }
}
