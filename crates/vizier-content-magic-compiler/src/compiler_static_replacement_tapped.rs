use crate::{AbilityAst, EffectSpec, StaticRuleEffect};

pub(crate) fn all() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticEffectDiscardMayTopdeck(
            StaticRuleEffect::PermanentsEnterTapped,
        )),
        "static.permanents_enter_tapped",
        "replacement.permanents_enter_tapped",
    )
}

#[cfg(test)]
pub(super) fn assert_all_permanent_entry_tap_lowers_to_typed_restriction() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000275","name":"Generic Entry Rule","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"Permanents enter tapped.","keywords":[]}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .expect("global entry rule");
    assert_eq!(
        compiled.abilities[0].mechanic_id,
        "replacement.permanents_enter_tapped"
    );
    assert_eq!(
        crate::decode_static_restriction(&compiled.abilities[0].program),
        Ok(crate::StaticRestriction::PermanentsEnterTapped)
    );
}
