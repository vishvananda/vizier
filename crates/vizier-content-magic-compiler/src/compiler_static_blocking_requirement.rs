#[cfg(test)]
use crate::{AbilityAst, EffectSpec};

#[cfg(test)]
pub(crate) fn source_must_be_blocked_by_all_able() -> (AbilityAst, &'static str, &'static str) {
    must_be_blocked_by_all_able(
        crate::StaticObjectRelation::Source,
        "static.must_be_blocked_by_all_able",
    )
}

#[cfg(test)]
pub(crate) fn attached_must_be_blocked_by_all_able() -> (AbilityAst, &'static str, &'static str) {
    must_be_blocked_by_all_able(
        crate::StaticObjectRelation::AttachedToSource,
        "static.attached_must_be_blocked_by_all_able",
    )
}

#[cfg(test)]
fn must_be_blocked_by_all_able(
    relation: crate::StaticObjectRelation,
    syntax: &'static str,
) -> (AbilityAst, &'static str, &'static str) {
    let mut selector = super::attached_creature_selector(Vec::new());
    selector.object_relation = relation;
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticAttachedMustBeBlockedByAllAble {
            selector,
            flying_only: false,
        }),
        syntax,
        "combat.blocking_requirement",
    )
}

#[cfg(test)]
pub(crate) fn assert_contract() {
    let (ast, syntax, mechanic) = source_must_be_blocked_by_all_able();
    assert_eq!(syntax, "static.must_be_blocked_by_all_able");
    assert_eq!(mechanic, "combat.blocking_requirement");
    let AbilityAst::StaticEffects { effects, .. } = ast else {
        panic!("blocking requirement is a static effect");
    };
    let [EffectSpec::StaticAttachedMustBeBlockedByAllAble { selector, .. }] = effects.as_slice()
    else {
        panic!("blocking requirement applies to the source creature");
    };
    assert_eq!(
        selector.object_relation,
        crate::StaticObjectRelation::Source
    );
    let program =
        crate::compiler_static::lower_effect(&effects[0]).expect("typed forced-blocking operation");
    assert_eq!(
        crate::decode_static_operation(&program).expect("valid static operation"),
        vizier_content_magic::StaticOperation::MustBeBlockedByAllAble
    );
    let (attached, syntax, _) = attached_must_be_blocked_by_all_able();
    assert_eq!(syntax, "static.attached_must_be_blocked_by_all_able");
    let AbilityAst::StaticEffects { effects, .. } = attached else {
        panic!("attached blocking requirement is a static effect");
    };
    let [EffectSpec::StaticAttachedMustBeBlockedByAllAble { selector, .. }] = effects.as_slice()
    else {
        panic!("attached blocking requirement uses the same typed effect");
    };
    assert_eq!(
        selector.object_relation,
        crate::StaticObjectRelation::AttachedToSource
    );

    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000179","name":"Any Required-Block Creature","layout":"normal","mana_cost":"{G}","type_line":"Creature — Elf","oracle_text":"All creatures able to block this creature do so.","power":"1","toughness":"1"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .expect("required-block creature");
    let base_ruleset = crate::default_ruleset().expect("ruleset");
    let ruleset = crate::ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &ruleset).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).expect("plain text"),
        "All creatures able to block this creature do so."
    );
}
