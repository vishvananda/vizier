//! Compiler and rules-text coverage for the LEG target and repeated-choice forms.

use vizier_rules::Operation;

use crate::{
    CoverageStatus, PermanentType, ReminderPolicy, ResourceSequenceKind, RulesTextRenderer,
    TargetSpecPredicate, build_catalog, compile_json_line, default_ruleset, ruleset_for_cards,
};

fn compile(source: &str) -> crate::CompiledCard {
    compile_json_line(source, &default_ruleset().expect("ruleset")).expect("LEG capability card")
}

fn assert_rendered(source: &str, expected: &str) {
    let card = compile(source);
    assert_eq!(card.coverage.status, CoverageStatus::Parsed);
    assert!(card.abilities.iter().all(|ability| {
        !ability
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::NativeCall { .. }))
    }));
    let base_ruleset = default_ruleset().expect("ruleset");
    let card_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&card)).expect("card ruleset");
    let catalog = build_catalog(vec![card], &card_ruleset).expect("card catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).expect("rules text"), expected);
}

pub(crate) fn leg_counter_targets_keep_their_distinct_typed_predicates() {
    let flash_counter = compile(
        r#"{"oracle_id":"75b2dd64-a2f5-4032-a19f-5b485dc44b16","name":"Flash Counter","layout":"normal","mana_cost":"{1}{U}","type_line":"Instant","oracle_text":"Counter target instant spell."}"#,
    );
    assert_eq!(
        flash_counter.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::SpellCardTypes(vec!["Instant".to_owned()])
    );

    let rust = compile(
        r#"{"oracle_id":"597ca66c-6bb1-4661-8ed9-8236f546e536","name":"Rust","layout":"normal","mana_cost":"{G}","type_line":"Instant","oracle_text":"Counter target activated ability from an artifact source."}"#,
    );
    assert_eq!(
        rust.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::ActivatedAbilityFromSourceTypes(vec![PermanentType::Artifact])
    );

    assert_rendered(
        r#"{"oracle_id":"75b2dd64-a2f5-4032-a19f-5b485dc44b16","name":"Flash Counter","layout":"normal","mana_cost":"{1}{U}","type_line":"Instant","oracle_text":"Counter target instant spell."}"#,
        "Counter target instant spell.",
    );
    assert_rendered(
        r#"{"oracle_id":"597ca66c-6bb1-4661-8ed9-8236f546e536","name":"Rust","layout":"normal","mana_cost":"{G}","type_line":"Instant","oracle_text":"Counter target activated ability from an artifact source."}"#,
        "Counter target activated ability from an artifact source.",
    );
}

pub(crate) fn leg_repeated_permanent_choice_and_target_color_render_from_typed_ir() {
    let eureka = compile(
        r#"{"oracle_id":"917f2b4b-79ec-4ded-b4c8-cbcf363cb23b","name":"Eureka","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"Sorcery","oracle_text":"Starting with you, each player may put a permanent card from their hand onto the battlefield. Repeat this process until no one puts a card onto the battlefield."}"#,
    );
    assert_eq!(
        eureka.abilities[0].program.all_players_resource_sequence(),
        Some(ResourceSequenceKind::EachPlayerMayPutPermanentFromHand)
    );

    let tomb = compile(
        r#"{"oracle_id":"61473d8e-45f1-4753-918d-04918a466031","name":"Alchor's Tomb","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{2}, {T}: Target permanent you control becomes the color of your choice."}"#,
    );
    let ability = &tomb.abilities[0];
    assert_eq!(
        ability.spec.targets[0].predicate,
        TargetSpecPredicate::PermanentCharacteristics {
            required_types: Vec::new(),
            required_supertypes: Vec::new(),
            required_subtypes: Vec::new(),
            required_keywords: Vec::new(),
            required_colors: Vec::new(),
            excluded_types: Vec::new(),
            excluded_colors: Vec::new(),
            excluded_supertypes: Vec::new(),
            excluded_subtypes: Vec::new(),
            excluded_keywords: Vec::new(),
            controller: crate::TargetSpecControllerRelation::SourceController,
            owner: crate::TargetSpecOwnerRelation::Any,
            nontoken: false,
            attacking: None,
            exclude_source: false,
            comparisons: Vec::new(),
        }
    );
    assert_eq!(
        ability.program,
        crate::compiler_value_choice::set_target_color()
    );
    assert_eq!(
        ability.continuous_programs,
        [crate::compiler_continuous_effect::source_chosen_color_contribution()]
    );

    assert_rendered(
        r#"{"oracle_id":"917f2b4b-79ec-4ded-b4c8-cbcf363cb23b","name":"Eureka","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"Sorcery","oracle_text":"Starting with you, each player may put a permanent card from their hand onto the battlefield. Repeat this process until no one puts a card onto the battlefield."}"#,
        "Starting with you, each player may put a permanent card from their hand onto the battlefield. Repeat this process until no one puts a card onto the battlefield.",
    );
    assert_rendered(
        r#"{"oracle_id":"61473d8e-45f1-4753-918d-04918a466031","name":"Alchor's Tomb","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{2}, {T}: Target permanent you control becomes the color of your choice."}"#,
        "{2}, {T}: Target permanent you control becomes the color of your choice.",
    );
}
