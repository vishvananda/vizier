use crate::{
    AbilityAst, EffectSpec, ReminderPolicy, ResolutionNumberExpression, RulesTextRenderer,
};

const ENTREAT: &str = include_str!("testdata/entreat-the-angels-exact.jsonl");

#[test]
fn printed_entreat_binds_announced_x_only_to_the_token_count() {
    let rules = crate::default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(ENTREAT.trim(), &rules)
        .unwrap_or_else(|error| panic!("complete Entreat printing: {error:?}"));
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::SpellEffects(spell) if matches!(
            spell.effects.as_slice(),
            [EffectSpec::CreateToken { count: ResolutionNumberExpression::AnnouncedSpellX, token }]
                if token.power == 4 && token.toughness == 4 && token.subtypes == ["Angel"]
        )
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        "Create X 4/4 white Angel creature tokens with flying.\nMiracle {X}{W}{W}"
    );
    let artifact = crate::compile_oracle_fixture_artifact(ENTREAT.trim(), &evidence).unwrap();
    let decoded = crate::load_cardpack(&artifact).unwrap();
    let decoded_text = RulesTextRenderer::new(&decoded.catalog, ReminderPolicy::None)
        .render_card(decoded.catalog.cards[0].id)
        .plain_text(&decoded.catalog)
        .unwrap();
    assert_eq!(decoded_text, rendered.plain_text(&catalog).unwrap());
    assert_eq!(crate::encode_cardpack(&decoded).unwrap(), artifact);
}
