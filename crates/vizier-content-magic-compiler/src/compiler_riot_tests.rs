use super::*;
use crate::{
    ReminderPolicy, RulesTextRenderer, StaticOperation, compile_oracle_fixture, default_ruleset,
};

pub(crate) fn riot_compiles_renders_and_round_trips_from_oracle() {
    let base = default_ruleset().unwrap();
    for text in [
        "Riot",
        "Riot (This creature enters with your choice of a +1/+1 counter or haste.)",
        "Riot\nMenace",
        "Flying, riot",
        "Riot\nRiot",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000801", "name":"Generic Riot Subject", "layout":"normal", "mana_cost":"{0}", "type_line":"Creature", "power":"2", "toughness":"3", "oracle_text":text}).to_string();
        let card = compile_oracle_fixture(&source, &base).unwrap();
        let count = text.to_lowercase().matches("riot").count();
        assert_eq!(
            card.abilities
                .iter()
                .filter(|a| crate::decode_static_operation(&a.program) == Ok(StaticOperation::Riot))
                .count(),
            count
        );
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let plain = rendered.plain_text(&loaded.catalog).unwrap();
        assert_eq!(
            crate::normalize_oracle_for_comparison(&plain, &[]).unwrap(),
            crate::normalize_oracle_for_comparison(text, &[]).unwrap()
        );
    }
    let mut malformed = program();
    malformed.kind = ProgramKind::Resolution;
    assert!(vizier_content_magic::riot::decode(&malformed).is_none());
}

#[test]
fn printed_rhythm_of_the_wild_lowers_both_clauses_and_round_trips() {
    let source = include_str!("testdata/rhythm-riot-drafts/exact-sources.jsonl")
        .lines()
        .next()
        .unwrap();
    let base = default_ruleset().unwrap();
    let card = compile_oracle_fixture(source, &base).expect("both printed clauses lower");
    let mut intrinsic = card.abilities.iter().filter(|ability| ability.intrinsic);
    let uncounterable = intrinsic.next().expect("printed uncounterable clause");
    let grant = intrinsic.next().expect("printed riot grant");
    assert!(intrinsic.next().is_none());
    assert!(matches!(&uncounterable.ast,
        crate::AbilityAst::StaticEffects { active_zones, effects, .. }
        if active_zones == &[crate::AbilityZone::Battlefield]
        && matches!(effects.as_slice(), [
            crate::EffectSpec::StaticEffectDiscardMayTopdeck(
                crate::StaticRuleEffect::ControllerCreatureSpellsCantBeCountered
            )
        ])
    ));
    assert!(matches!(&grant.ast,
        crate::AbilityAst::StaticGrantAbility { selector, granted, .. }
        if selector.permanent_types == [crate::PermanentType::Creature]
        && selector.controller == crate::StaticControllerScope::SourceController
        && selector.object_relation == crate::StaticObjectRelation::Nontoken
        && matches!(granted.as_ref(), crate::AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [crate::EffectSpec::ReplacementEffect(crate::ReplacementEffectSpec::Riot)]))
    ));
    let granted = card
        .abilities
        .iter()
        .filter(|ability| !ability.intrinsic)
        .collect::<Vec<_>>();
    let [riot] = granted.as_slice() else {
        panic!("expected one grant-only definition");
    };
    assert_eq!(
        crate::decode_static_operation(&riot.program),
        Ok(StaticOperation::Riot)
    );
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&loaded.catalog).unwrap(),
        "Creature spells you control can't be countered.\nNontoken creatures you control have riot."
    );
}
