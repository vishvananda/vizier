use crate::{AbilityAst, EffectSpec, GrantedKeyword, TokenEntryMode};
use vizier_rules::{ScheduleBoundaryKind, ScheduleStep};

pub(crate) fn compiles_activated_hasty_copy_with_next_end_step_exile() {
    let compiled = crate::compiler_activated_tests::compile_activation_fixture(
        "{T}: Create a token that's a copy of this creature, except it has haste. Exile that token at the beginning of the next end step.",
        "Creature — Shapeshifter",
    );
    let ability = &compiled.abilities[0];
    let AbilityAst::ActivatedEffects {
        activation,
        targets,
        effects,
        ..
    } = &ability.ast
    else {
        panic!("activated effects");
    };
    assert!(activation.taps_source);
    assert!(targets.is_empty());
    assert_eq!(
        effects.as_slice(),
        [EffectSpec::TokenCopyWithKeywordException {
            token: crate::TokenSpec {
                mana_cost: None,
                transform_into: None,
                entry_mode: TokenEntryMode::Standard,
                name: "Copy Token".to_owned(),
                copy_target: true,
                colors: Vec::new(),
                supertypes: Vec::new(),
                permanent_types: vec![crate::PermanentType::Creature],
                subtypes: Vec::new(),
                power: 0,
                toughness: 0,
                keywords: vec![GrantedKeyword::Haste],
                abilities: Vec::new(),
                abilities_as_sentence: false,
                self_reference_is_creature: true,
            },
            keyword: GrantedKeyword::Haste,
            loses_soulbond: false,
            boundary: ScheduleBoundaryKind::any(ScheduleStep::End),
        }]
    );
}

#[test]
fn printed_myr_propagator_compiles_and_renders_plain_self_copy() {
    let source = r#"{"oracle_id":"d071e2fc-3be8-4168-afa9-ba34edad18b9","name":"Myr Propagator","layout":"normal","mana_cost":"{3}","type_line":"Artifact Creature — Myr","oracle_text":"{3}, {T}: Create a token that's a copy of this creature.","power":"1","toughness":"1"}"#;
    let compiled = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
        .expect("printed self-copy source");
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&artifact).expect("pack");
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(
        report.blocks[0].plain_text(&pack.catalog).unwrap(),
        "{3}, {T}: Create a token that's a copy of this creature."
    );
}
