use crate::{
    AbilityAst, AbilityOwner, CardSource, CompiledCard, EffectSpec, GrantedKeyword, ReminderPolicy,
    RulesTextRenderer, StructuredAbility, TokenSpec, build_catalog, compile_oracle_fixture,
    compile_oracle_fixture_artifact, compile_structured_card, default_ruleset, draft_evidence,
    encode_cardpack, load_cardpack, ruleset_for_cards,
};

const LEG: &str = include_str!("../../../fixtures/cards/sets/LEG/candidates.jsonl");

fn printed_card<'a>(fixtures: &'a str, oracle_id: &str) -> &'a str {
    fixtures
        .lines()
        .find(|line| line.contains(oracle_id))
        .expect("printed fixture")
}

fn serpent_generator() -> &'static str {
    printed_card(LEG, "0e3a11f4-c880-4932-bc7e-7aea8a9472bc")
}

fn compile(source: &str) -> CompiledCard {
    compile_oracle_fixture(source, &default_ruleset().expect("ruleset")).expect("token body")
}

/// "{0}: Create a 1/1 colorless Insect artifact creature token with flying
/// named Wasp." with one more ability on the token.
fn wasp_ast(body: AbilityAst) -> AbilityAst {
    crate::ability_spec::activated_effects(
        crate::ability_spec::ordinary_activation(crate::ManaCostExpr { symbols: vec![] }, false),
        vec![],
        vec![EffectSpec::CreateToken {
            count: crate::ResolutionNumberExpression::Constant(1),
            token: TokenSpec {
                transform_into: None,
                entry_mode: crate::TokenEntryMode::Standard,
                name: "Wasp".to_owned(),
                mana_cost: None,
                copy_target: false,
                colors: vec![],
                supertypes: vec![],
                permanent_types: vec![
                    crate::PermanentType::Artifact,
                    crate::PermanentType::Creature,
                ],
                subtypes: vec!["Insect".to_owned()],
                power: 1,
                toughness: 1,
                loyalty: None,
                keywords: vec![GrantedKeyword::Flying],
                abilities: vec![body],
                abilities_as_sentence: false,
                ability_identities: std::collections::BTreeMap::default(),
                self_reference_is_creature: false,
                copy_changes: Vec::new(),
                named_card: false,
                size_at_creation: [false; 2],
            },
        }],
        None,
    )
}

fn enchant_restricted_wasp() -> AbilityAst {
    wasp_ast(crate::compiler_static_selected::source_cant_be_enchanted().0)
}

fn regenerate_source() -> AbilityAst {
    crate::ability_spec::activated_effects(
        crate::ability_spec::ordinary_activation(crate::ManaCostExpr { symbols: vec![] }, false),
        vec![],
        vec![EffectSpec::Regenerate {
            recipient: crate::EffectRecipient::Source,
            rider: None,
        }],
        None,
    )
}

fn token_mut(ast: &mut AbilityAst) -> &mut TokenSpec {
    let AbilityAst::ActivatedEffects { effects, .. } = ast else {
        panic!("activation")
    };
    let EffectSpec::CreateToken { token, .. } = &mut effects[0] else {
        panic!("creation")
    };
    token
}

fn structured(id: u32, ast: AbilityAst) -> Result<CompiledCard, Box<crate::CardCoverage>> {
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": format!("00000000-0000-4000-8000-{id:012}"),
        "name": format!("Structured Maker {id}"), "layout":"normal", "type_line":"Artifact",
    }))
    .expect("structured source");
    compile_structured_card(
        source,
        &[StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast,
        }],
        &default_ruleset().expect("ruleset"),
    )
}

#[test]
fn token_bodies_compile_render_and_round_trip_without_face_templates() {
    crate::compiler_role_token::monster_tests::monster_body_and_creation_round_trip_from_oracle();
    crate::compiler_role_token::sorcerer_tests::mana_reflexive_round_trip_retains_separate_targeted_companion();
    crate::compiler_role_token::sorcerer_tests::optional_role_targets_use_canonical_predicates();
    crate::compiler_role_token::sorcerer_tests::sorcerer_body_grants_attack_scry_and_round_trips();
    crate::compiler_role_token::sorcerer_tests::sorcerer_creation_envelopes_compile_render_and_round_trip();
    crate::compiler_role_token::sorcerer_tests::sorcerer_shared_token_across_creation_envelopes();
    crate::compiler_virtuous_role::tests::exact_exemplar_with_role_reminder_compiles();
    crate::compiler_virtuous_role::tests::virtuous_body_and_trigger_composition_round_trip();
    crate::compiler_for_mirrodin::tests::for_mirrodin_compiles_shared_action_renders_and_round_trips();
    crate::compiler_living_weapon::tests::living_weapon_compiles_renders_and_round_trips();
    crate::compiler_young_hero_role::tests::young_hero_body_round_trips_and_grants_intervening_attack_trigger();
    crate::compiler_role_entry_reflexive::tests::role_creation_activation_death_and_reflexive_mana_round_trip();
    crate::compiler_role_damage::tests::damage_then_optional_role_preserves_distinct_target_groups_and_round_trips();
    crate::compiler_role_token::tests::role_variants_compile_render_and_round_trip();
    crate::compiler_token::treasure::tests::treasure_token_is_an_artifact_with_an_executable_mana_ability();
    crate::compiler_token::treasure::tests::treasure_creation_and_draw_sequence_render_from_typed_tokens();
    crate::compiler_token::treasure::tests::assigned_treasure_oracle_records_compile();
    let compiled = structured(901, enchant_restricted_wasp()).expect("named token body");
    assert_eq!(compiled.tokens.len(), 1);
    assert_eq!(compiled.tokens[0].abilities.len(), 1);
    assert!(
        compiled
            .coverage
            .mechanic_ids
            .contains(&compiled.tokens[0].abilities[0].mechanic_id)
    );
    let bytes = crate::artifact::encode_structured_fixture_artifact(
        vec![compiled],
        &default_ruleset().expect("ruleset"),
    )
    .expect("artifact");
    let pack = load_cardpack(&bytes).expect("pack");
    assert_eq!(encode_cardpack(&pack).expect("re-encode"), bytes);
    assert_eq!(pack.catalog.faces.len(), 1);
    let token = &pack.catalog.tokens[0];
    let ability = pack
        .catalog
        .ability(token.abilities[0])
        .expect("token ability");
    assert_eq!(ability.owner, AbilityOwner::Token(token.id));
    let renderer = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None);
    let report = renderer.render_card(pack.catalog.cards[0].id);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(
        report.blocks[0].plain_text(&pack.catalog).expect("text"),
        "{0}: Create a 1/1 colorless Insect artifact creature token with flying and \"This token can't be enchanted.\" named Wasp."
    );

    let master_source = printed_card(LEG, "cdf89ad2-ce08-4708-88c2-8acdc861526d");
    let master = compile(master_source);
    let token = &master.tokens[0].spec;
    assert_eq!(token.name, "Wolves of the Hunt");
    assert!(matches!(
        crate::decode_static_operation(&master.tokens[0].abilities[0].program),
        Ok(crate::StaticOperation::ModifyPowerToughness {
            power: 0,
            toughness: 0,
            keyword: Some(GrantedKeyword::BandsWithOther),
            ..
        })
    ));
    let evidence = draft_evidence(std::slice::from_ref(&master)).expect("master evidence");
    let bytes = compile_oracle_fixture_artifact(master_source, &evidence).expect("master artifact");
    let pack = load_cardpack(&bytes).expect("master pack");
    let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(
        report.blocks[0]
            .plain_text(&pack.catalog)
            .expect("master text")
            .contains("token named Wolves of the Hunt. It has \"bands with other creatures named Wolves of the Hunt.\"")
    );
}

#[test]
fn token_body_identity_deduplicates_across_creators_but_preserves_different_abilities() {
    let cards = [
        structured(901, enchant_restricted_wasp()).unwrap(),
        structured(902, enchant_restricted_wasp()).unwrap(),
        structured(903, wasp_ast(regenerate_source())).unwrap(),
    ];
    let ruleset =
        ruleset_for_cards(&default_ruleset().expect("ruleset"), &cards).expect("vocabulary");
    let catalog = build_catalog(cards.to_vec(), &ruleset).expect("catalog");
    assert_eq!(catalog.faces.len(), 3);
    assert_eq!(catalog.tokens.len(), 2);
    let definitions = catalog
        .faces
        .iter()
        .map(|face| {
            catalog
                .ability(face.abilities[0])
                .expect("creator")
                .token_definitions[0]
        })
        .collect::<Vec<_>>();
    assert_eq!(definitions[0], definitions[1]);
    assert_ne!(definitions[0], definitions[2]);
    assert_eq!(catalog.abilities.len(), 5);
}

#[test]
fn nested_token_bodies_share_lowering_linking_and_evidence() {
    let mut ast = enchant_restricted_wasp();
    let mut inner = ast.clone();
    token_mut(&mut inner).name = "Nested Wasp".to_owned();
    token_mut(&mut ast).abilities.push(inner);
    let compiled = structured(901, ast.clone()).expect("nested token body");
    assert_eq!(compiled.tokens.len(), 2);
    let ruleset = ruleset_for_cards(
        &default_ruleset().expect("ruleset"),
        std::slice::from_ref(&compiled),
    )
    .expect("nested vocabulary");
    let catalog = build_catalog(vec![compiled.clone()], &ruleset).expect("nested catalog");
    let outer = catalog
        .tokens
        .iter()
        .find(|token| token.abilities.len() == 2)
        .expect("outer");
    let nested_creator = catalog.ability(outer.abilities[1]).expect("nested creator");
    assert_eq!(nested_creator.owner, AbilityOwner::Token(outer.id));
    assert_ne!(nested_creator.token_definitions[0], outer.id);
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(
        report.blocks[0]
            .plain_text(&catalog)
            .expect("text")
            .contains("named Nested Wasp")
    );
    let first_hash = compiled.structured_evidence_hash();
    token_mut(&mut token_mut(&mut ast).abilities[1]).power = 2;
    let changed = structured(901, ast).expect("changed nested token");
    assert_ne!(first_hash, changed.structured_evidence_hash());
    assert_ne!(
        compiled.abilities[0].evidence_hash(),
        changed.abilities[0].evidence_hash()
    );
}

#[test]
fn invalid_or_overdeep_token_bodies_fail_the_whole_card() {
    let seed = enchant_restricted_wasp();
    let mut invalid = seed.clone();
    let mut nested = invalid.clone();
    token_mut(&mut nested)
        .colors
        .push(crate::ManaColor::Colorless);
    token_mut(&mut invalid).abilities.push(nested);
    assert!(structured(901, invalid).is_err());
    let mut ast = seed.clone();
    for _ in 0..16 {
        let mut parent = seed.clone();
        token_mut(&mut parent).abilities.push(ast);
        ast = parent;
    }
    let failure = structured(901, ast).expect_err("bounded nesting");
    assert!(
        failure
            .diagnostics
            .iter()
            .any(|error| error.detail.contains("bounded definition"))
    );
}

#[test]
fn unknown_or_truncated_quoted_token_rules_are_not_accepted() {
    let mut source: serde_json::Value = serde_json::from_str(serpent_generator()).unwrap();
    let oracle = source["oracle_text"].as_str().unwrap().to_owned();
    compile(serpent_generator());
    for body in [
        "This token does something unsupported.",
        "Whenever this creature deals damage to a player, that player gets a poison counter. trailing",
        "Destroy target artifact.",
    ] {
        source["oracle_text"] = oracle
            .replace("Whenever this creature deals damage to a player, that player gets a poison counter.", body)
            .into();
        assert!(
            compile_oracle_fixture(&source.to_string(), &default_ruleset().expect("ruleset"))
                .is_err(),
            "{body}"
        );
    }
    source["oracle_text"] = oracle.split_once("\" ").expect("closing quote").0.into();
    assert!(compile_oracle_fixture(&source.to_string(), &default_ruleset().unwrap()).is_err());
}

#[test]
fn printed_token_trigger_renders_and_round_trips() {
    let source = serpent_generator();
    let compiled = compile(source);
    assert_eq!(compiled.tokens.len(), 1);
    assert_eq!(compiled.tokens[0].abilities.len(), 1);
    let triggered = &compiled.tokens[0].abilities[0];
    assert!(triggered.display.is_some());
    let evidence = draft_evidence(&[compiled]).expect("sentence token evidence");
    let bytes =
        compile_oracle_fixture_artifact(source, &evidence).expect("sentence token artifact");
    let pack = load_cardpack(&bytes).expect("printed sentence token");
    let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert_eq!(
        report.plain_text(&pack.catalog).unwrap(),
        r#"{4}, {T}: Create a 1/1 colorless Snake artifact creature token. It has "Whenever this creature deals damage to a player, that player gets a poison counter.""#
    );
    assert_eq!(encode_cardpack(&pack).unwrap(), bytes);
}

#[test]
fn token_definition_keys_include_granted_ability_bodies() {
    let selector = crate::compiler_static::attached_creature_selector(vec![]);
    let mut grant = crate::compiler_young_hero_role::grant(selector);
    let AbilityAst::StaticGrantAbility {
        granted,
        granted_syntax,
        granted_mechanic,
        ..
    } = &mut grant
    else {
        panic!("grant")
    };
    **granted = regenerate_source();
    *granted_syntax = "activated.self_regenerate";
    *granted_mechanic = "replacement.regeneration";
    let mut ast = wasp_ast(grant);
    let first = structured(901, ast.clone()).expect("first grant");
    let first_key = crate::token_key::TokenKey::new(token_mut(&mut ast));
    let AbilityAst::StaticGrantAbility { granted, .. } = &mut token_mut(&mut ast).abilities[0]
    else {
        panic!("grant")
    };
    let AbilityAst::ActivatedEffects { activation, .. } = granted.as_mut() else {
        panic!("activation")
    };
    activation.mana_cost = Some(crate::ManaCostExpr {
        symbols: vec![crate::ManaSymbol::Generic(1)],
    });
    assert_ne!(
        first_key,
        crate::token_key::TokenKey::new(token_mut(&mut ast))
    );
    let second = structured(901, ast).expect("different granted cost");
    assert_ne!(
        first.abilities[0].evidence_hash(),
        second.abilities[0].evidence_hash()
    );
    assert_eq!(
        first.tokens[0].abilities.len(),
        2,
        "intrinsic grant plus granted-only companion"
    );
}

#[test]
fn printed_unfortunate_accident_spree_keeps_mercenary_ability_and_renders() {
    let source = r#"{"oracle_id":"011558f3-3c23-430e-a08b-8f91238e7971","name":"Unfortunate Accident","layout":"normal","mana_cost":"{B}","type_line":"Instant","oracle_text":"Spree (Choose one or more additional costs.)\n+ {2}{B} — Destroy target creature.\n+ {1} — Create a 1/1 red Mercenary creature token with \"{T}: Target creature you control gets +1/+0 until end of turn. Activate only as a sorcery.\"","keywords":["Spree"]}"#;
    let compiled = compile(source);
    assert_eq!(compiled.tokens.len(), 1);
    let token = &compiled.tokens[0];
    assert_eq!(token.abilities.len(), 1);
    let granted = &token.abilities[0];
    assert!(granted.display.is_some());
    let activation = granted
        .spec
        .activation
        .as_ref()
        .expect("Mercenary activation");
    assert!(activation.taps_source);
    assert_eq!(activation.timing, crate::ActivationTiming::Sorcery);
    assert_eq!(granted.spec.targets.len(), 1);
    assert_eq!(granted.continuous_programs.len(), 1);
    let evidence = draft_evidence(std::slice::from_ref(&compiled)).expect("full-card evidence");
    let bytes = compile_oracle_fixture_artifact(source, &evidence).expect("full printed source");
    let pack = load_cardpack(&bytes).unwrap();
    let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&pack.catalog).unwrap(),
        "Spree\n+ {2}{B} — Destroy target creature.\n+ {1} — Create a 1/1 red Mercenary creature token with \"{T}: Target creature you control gets +1/+0 until end of turn. Activate only as a sorcery.\""
    );
    assert_eq!(encode_cardpack(&pack).unwrap(), bytes);
}
