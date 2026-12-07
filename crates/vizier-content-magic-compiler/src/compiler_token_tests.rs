use super::{AbilityAst, PermanentType, compile_json_line, default_ruleset};
use crate::{
    ReminderPolicy, RulesTextRenderer, compile_cardpack_artifact, draft_evidence, load_cardpack,
};
use vizier_rules::{Capability, Operation, ProposalKind, ValueType};

fn colorless_artifact_creature_token_keeps_flying_in_cardpack() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-0000000009a1","name":"Generic Token Land","layout":"normal","type_line":"Land","oracle_text":"{5}, {T}, Sacrifice this land: Create a 3/4 colorless Gargoyle artifact creature token with flying."}"#;
    let compiled = compile_json_line(source, &default_ruleset().expect("ruleset"))
        .expect("defined token activation");
    let evidence = draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let bytes = compile_cardpack_artifact(source, &evidence).expect("artifact");
    let pack = load_cardpack(&bytes).expect("pack");
    let token = &pack.catalog.tokens[0];
    let flying = pack
        .catalog
        .registries
        .keywords
        .id_for("Flying")
        .expect("Flying keyword");
    assert!(token.keywords.contains(&flying));
}

#[test]
fn activated_defined_token_compiles_without_card_identity() {
    crate::compiler_activated::token_copy::tests::compiles_activated_hasty_copy_with_next_end_step_exile();
    crate::compiler_assigned_aura_tests::assigned_auras_compile_and_render_every_oracle_clause();
    crate::compiler_assigned_aura_tests::activated_copy_preserves_alternate_keyword_cost_and_timing(
    );
    crate::compiler_parley::tests::assert_counted_reveal_contract();
    crate::compiler_incubate::tests::incubate_rejects_nearby_wordings();
    crate::compiler_incubate::tests::incubate_round_trips_typed_faces_and_rules_text();
    colorless_artifact_creature_token_keeps_flying_in_cardpack();
    crate::compiler_food::tests::assert_food_contract();
    crate::compiler_token::end_step_tests::verify_end_step_token_support();
    crate::compiler_investigate::tests::assert_investigate_is_a_defined_clue_with_a_paid_sacrifice_draw();
    crate::compiler_investigate::tests::assert_investigate_compiles_and_renders_in_activated_spell_and_death_contexts();
    multicolor_token_roundtrip();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000150","name":"Any Hive","layout":"normal","type_line":"Artifact","oracle_text":"{5}, {T}: Create a 1/1 colorless Insect artifact creature token with flying named Wasp."}"#;
    let compiled = compile_json_line(source, &ruleset).expect("defined token activation");

    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { activation, effects, .. }
            if activation.taps_source
            && activation.mana_cost.as_ref().is_some_and(|cost| cost.symbols == [crate::ManaSymbol::Generic(5)])
            && matches!(effects.as_slice(), [crate::EffectSpec::CreateToken { count: crate::ResolutionNumberExpression::Constant(1), token }]
            if token.name == "Wasp"
            && token.colors.is_empty()
            && token.permanent_types == [PermanentType::Artifact, PermanentType::Creature]
            && token.subtypes == ["Insect"]
            && token.power == 1
            && token.toughness == 1
            && token.keywords == [crate::GrantedKeyword::Flying])
    ));
    assert_eq!(
        compiled.abilities[0].syntax_form,
        "activated.create_defined_token"
    );
    assert_eq!(compiled.abilities[0].mechanic_id, "object.create_token");
    let program = &compiled.abilities[0].program;
    assert_eq!(
        program
            .parameters
            .iter()
            .map(|parameter| parameter.value_type)
            .collect::<Vec<_>>(),
        [ValueType::Definition, ValueType::Player]
    );
    assert_eq!(
        program.required_capabilities,
        [Capability::CreateTokenProposal].into_iter().collect()
    );
    assert!(matches!(
        program.operations.as_slice(),
        [
            Operation::ConstInt { value: 1, .. },
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                ..
            },
            Operation::Return,
        ]
    ));

    let goblin = compile_json_line(
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000901","name":"Goblin Warrens","layout":"normal","mana_cost":"{2}{R}","type_line":"Enchantment","oracle_text":"{2}{R}, Sacrifice two Goblins: Create three 1/1 red Goblin creature tokens."}"#,
        &ruleset,
    )
    .expect("counted sacrifice token activation");
    assert!(matches!(
        goblin.abilities[0].spec.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::SacrificePermanents { count: 2, .. }
        )]
    ));
    assert!(matches!(
        goblin.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::CreateToken {
            count: crate::ResolutionNumberExpression::Constant(3),
            token,
        }] if token.subtypes == ["Goblin"]
    ));

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000906","name":"Homarid Spawning Bed","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{1}{U}{U}, Sacrifice a blue creature: Create X 1/1 blue Camarid creature tokens, where X is the sacrificed creature's mana value."}"#;
    let compiled = compile_json_line(source, &ruleset).expect("object mana value token");
    let evidence = draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let bytes = compile_cardpack_artifact(source, &evidence).expect("artifact");
    let pack = load_cardpack(&bytes).expect("pack");
    let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(
        report.blocks[0]
            .plain_text(&pack.catalog)
            .expect("rules text")
            .contains("where X is the sacrificed creature's mana value")
    );
    spell_creates_a_bounded_number_of_defined_tokens();
}

fn multicolor_token_roundtrip() {
    let oracle_text = "{G}{U}, {T}: Create a 2/2 green and blue Drake creature token with flying.";
    let source = format!(
        "{{\"oracle_id\":\"00000000-0000-0000-0000-000000000151\",\"name\":\"Any Nest\",\"layout\":\"normal\",\"type_line\":\"Artifact\",\"oracle_text\":\"{oracle_text}\"}}"
    );
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_json_line(&source, &ruleset).expect("multicolor token activation");
    let evidence = draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let bytes = compile_cardpack_artifact(&source, &evidence).expect("artifact");
    let pack = load_cardpack(&bytes).expect("pack");
    assert_eq!(
        pack.catalog.tokens[0].printed_colors,
        [crate::ManaColor::Green, crate::ManaColor::Blue]
    );
    let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(
        report.blocks[0]
            .plain_text(&pack.catalog)
            .expect("rules text"),
        oracle_text
    );
}

fn spell_creates_a_bounded_number_of_defined_tokens() {
    crate::compiler_populate::tests::populate_forms_compile_and_roundtrip();
    let scouts_source = include_str!("../../../fixtures/cards/sets/MIR/candidates.jsonl")
        .lines()
        .find(|line| line.contains("87b55d99-badc-45e3-8364-173a400c4d7e"))
        .expect("Goblin Scouts fixture");
    let scouts = compile_json_line(scouts_source, &default_ruleset().expect("ruleset"))
        .expect("Goblin Scouts");
    assert!(matches!(
        scouts.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::CreateToken {
            count: crate::ResolutionNumberExpression::Constant(3),
            token,
        }] if token.name == "Goblin Scout Token"
            && token.subtypes == ["Goblin", "Scout"]
            && token.keywords == [crate::GrantedKeyword::Mountainwalk]
    ));

    let source = r#"{"oracle_id":"aa8b60b6-cf55-4aaa-9caa-2b17942d8269","name":"Icatian Town","layout":"normal","mana_cost":"{5}{W}","type_line":"Sorcery","oracle_text":"Create four 1/1 white Citizen creature tokens."}"#;
    let compiled = compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
        .expect("defined token spell");
    assert!(matches!(
        compiled.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::CreateToken {
            count: crate::ResolutionNumberExpression::Constant(4),
            token,
        }] if token.colors == [crate::ManaColor::White]
            && token.subtypes == ["Citizen"]
            && token.power == 1
            && token.toughness == 1
    ));
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    ..
                }
            ))
    );

    let two_color_source = r#"{"oracle_id":"e7fa2fc2-8542-4069-b75f-5520dd30f74d","name":"Ral's Reinforcements","layout":"normal","mana_cost":"{1}{R}","type_line":"Sorcery","oracle_text":"Create two 1/1 blue and red Elemental creature tokens."}"#;
    let two_color = compile_json_line(
        two_color_source,
        &crate::default_ruleset().expect("ruleset"),
    )
    .expect("two-color token spell");
    assert!(matches!(
        two_color.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::CreateToken {
            count: crate::ResolutionNumberExpression::Constant(2),
            token,
        }] if token.name == "Elemental Token"
            && token.colors == [crate::ManaColor::Blue, crate::ManaColor::Red]
            && token.subtypes == ["Elemental"]
            && token.power == 1
            && token.toughness == 1
    ));
    let evidence = draft_evidence(std::slice::from_ref(&two_color)).expect("evidence");
    let bytes = compile_cardpack_artifact(two_color_source, &evidence).expect("artifact");
    let pack = load_cardpack(&bytes).expect("pack");
    let rendered = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(rendered.errors.is_empty(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.blocks[0]
            .plain_text(&pack.catalog)
            .expect("rendered rules text"),
        "Create two 1/1 blue and red Elemental creature tokens."
    );

    let spirits = compile_json_line(
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000153","name":"Flying Spirit Spell","layout":"normal","type_line":"Sorcery","oracle_text":"Create three 1/1 white Spirit creature tokens with flying."}"#,
        &crate::default_ruleset().expect("ruleset"),
    )
    .expect("flying Spirit spell");
    assert!(matches!(
        spirits.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::CreateToken {
            count: crate::ResolutionNumberExpression::Constant(3),
            token,
        }] if token.name == "Spirit Token"
            && token.colors == [crate::ManaColor::White]
            && token.subtypes == ["Spirit"]
            && token.power == 1
            && token.toughness == 1
            && token.keywords == [crate::GrantedKeyword::Flying]
    ));

    let drakes = compile_json_line(
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000154","name":"Flying Drake Spell","layout":"normal","type_line":"Sorcery","oracle_text":"Create two 2/2 blue Drake creature tokens with flying."}"#,
        &crate::default_ruleset().expect("ruleset"),
    )
    .expect("flying Drake spell");
    assert!(matches!(
        drakes.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::CreateToken {
            count: crate::ResolutionNumberExpression::Constant(2),
            token,
        }] if token.name == "Drake Token"
            && token.colors == [crate::ManaColor::Blue]
            && token.subtypes == ["Drake"]
            && token.power == 2
            && token.toughness == 2
            && token.keywords == [crate::GrantedKeyword::Flying]
    ));
}

#[test]
fn amass_compiles_and_roundtrips_spell_and_trigger_forms() {
    crate::compiler_amass::tests::amass_programs_use_the_same_typed_action_for_spells_and_triggers(
    );
    crate::compiler_amass::tests::printed_amass_forms_round_trip_from_typed_programs();
    crate::compiler_amass_composed_tests::multi_clause_spells_include_amass_in_cast_resolution();
    crate::compiler_amass_return_tests::nonland_return_then_amass_remains_in_one_cast_resolution();
}

#[test]
fn blood_fountain_printed_card_has_a_complete_blood_token_and_return_cost() {
    let source = r#"{"oracle_id":"abfa5753-8c02-4e2f-8f98-b0636907293a","name":"Blood Fountain","layout":"normal","mana_cost":"{B}","type_line":"Artifact","oracle_text":"When this artifact enters, create a Blood token. (It's an artifact with \"{1}, {T}, Discard a card, Sacrifice this token: Draw a card.\")\n{3}{B}, {T}, Sacrifice this artifact: Return up to two target creature cards from your graveyard to your hand.","colors":["B"],"color_identity":["B"],"keywords":[]}"#;
    let ruleset = default_ruleset().unwrap();
    let card = compile_json_line(source, &ruleset).expect("exact printed Blood Fountain");
    assert_eq!(card.abilities.len(), 2);
    let token = crate::compiler_token::predefined_token("Blood").unwrap();
    assert_eq!(token.subtypes, ["Blood"]);
    let [
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            effects,
            ..
        },
    ] = token.abilities.as_slice()
    else {
        panic!("Blood activation");
    };
    assert!(activation.taps_source);
    assert_eq!(
        activation.source_disposition,
        crate::ActivationSourceDisposition::Sacrifice
    );
    assert_eq!(
        activation.mana_cost.as_ref().unwrap().symbols,
        [crate::ManaSymbol::Generic(1)]
    );
    assert_eq!(
        additional_costs,
        &[crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::DiscardChosenCard
        )]
    );
    assert!(matches!(
        effects.as_slice(),
        [crate::EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: crate::NumberExpr::Constant(1),
            recipient: crate::EffectRecipient::AbilityController
        })]
    ));
    let evidence = draft_evidence(std::slice::from_ref(&card)).unwrap();
    let bytes =
        compile_cardpack_artifact(source, &evidence).expect("complete token and source pack");
    let pack = load_cardpack(&bytes).unwrap();
    let rendered = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::Standard)
        .render_card(pack.catalog.cards[0].id)
        .plain_text(&pack.catalog)
        .unwrap();
    assert_eq!(
        rendered,
        "When this artifact enters, create a Blood token. (It's an artifact with \"{1}, {T}, Discard a card, Sacrifice this token: Draw a card.\")\n{3}{B}, {T}, Sacrifice this artifact: Return up to two target creature cards from your graveyard to your hand."
    );
}

#[test]
fn official_blood_fountain_evidence_renders_embedded_draw_without_dropping_other_effects() {
    let source = include_str!("testdata/blood-fountain-official-normalized.jsonl").trim();
    let compiler = crate::OracleGrammarCompiler::shared().expect("Oracle Grammar compiler");
    let ruleset = default_ruleset().unwrap();
    let card = compiler
        .compile_json_line(source, &ruleset)
        .expect("official normalized source");
    let blood = card
        .tokens
        .iter()
        .find(|token| token.spec.name == "Blood")
        .expect("Blood token");
    assert_eq!(blood.abilities.len(), 1);
    assert_eq!(blood.abilities[0].mechanic_id, "effects.ordered");
    assert_eq!(
        blood.abilities[0].program,
        vizier_content_text::draw_program(vizier_content_text::IntegerOperand::Constant(1), None)
    );
    let evidence = draft_evidence(std::slice::from_ref(&card)).expect("official source evidence");
    let bytes = compiler
        .compile_cardpack_artifact(source, &evidence)
        .expect("official source artifact");
    let pack = load_cardpack(&bytes).expect("admitted artifact");
    let rendered = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::Standard)
        .render_card(pack.catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&pack.catalog).unwrap(),
        "When this artifact enters, create a Blood token. (It's an artifact with \"{1}, {T}, Discard a card, Sacrifice this token: Draw a card.\")\n{3}{B}, {T}, Sacrifice this artifact: Return up to two target creature cards from your graveyard to your hand."
    );

    // The fallback must not silently erase a second typed event.
    let mut changed = card.clone();
    let blood = changed
        .tokens
        .iter_mut()
        .find(|token| token.spec.name == "Blood")
        .unwrap();
    let program = &mut blood.abilities[0].program;
    let draw = program
        .operations
        .iter()
        .find(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Draw,
                    ..
                }
            )
        })
        .unwrap()
        .clone();
    let before_return = program.operations.len() - 1;
    program.operations.insert(before_return, draw);
    assert!(
        draft_evidence(&[changed]).is_err(),
        "compound effect must not be rendered as one draw"
    );
}

#[test]
fn fixed_loyalty_token_batch_renders_delayed_exile_and_intrinsic_haste() {
    // A clause-only test, not a complete printed-card admission claim.
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000008884","name":"Generic Token Walker","layout":"normal","mana_cost":"{4}{R}{R}","type_line":"Legendary Planeswalker — Chandra","loyalty":"4","oracle_text":"+1: Create two 3/1 red Elemental creature tokens with haste. Exile them at the beginning of the next end step."}"#;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let card = compiler
        .compile_json_line(source, &default_ruleset().unwrap())
        .unwrap();
    assert!(
        card.tokens
            .iter()
            .any(|token| token.spec.keywords.contains(&crate::GrantedKeyword::Haste))
    );
    let evidence = draft_evidence(std::slice::from_ref(&card)).unwrap();
    let bytes = compiler
        .compile_cardpack_artifact(source, &evidence)
        .unwrap();
    let pack = load_cardpack(&bytes).unwrap();
    let rendered = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::Standard)
        .render_card(pack.catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&pack.catalog).unwrap(),
        "+1: Create two 3/1 red Elemental creature tokens with haste. Exile them at the beginning of the next end step."
    );
}
