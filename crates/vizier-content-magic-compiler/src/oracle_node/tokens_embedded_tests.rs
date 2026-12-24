use super::*;
use vizier_rules::{Operation, RestrictionKind};

#[test]
fn token_training_has_a_typed_trigger_and_rejects_parameters() {
    let rules = crate::default_ruleset().unwrap();
    let training = |amount| ir::Ability::Mechanic {
        mechanic: ir::Mechanic::Training,
        amount,
        cost: None,
        filter: None,
    };
    let mut lowering = Lowering::default();
    lowering.ruleset = Some(&rules);
    let token = defined(&mut lowering, &definition(&training(None))).unwrap();
    let compiled = lowering
        .token_links
        .compile(&token, 0, 0, &rules)
        .unwrap()
        .unwrap();
    assert_eq!(compiled.mechanic_id, "keyword.training");
    assert!(compiled.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::CounterChange,
            ..
        }
    )));
    let malformed = training(Some(ir::Expr::Constant(1)));
    assert!(defined(&mut Lowering::default(), &definition(&malformed)).is_err());
}

fn ability(change: &serde_json::Value) -> ir::Ability {
    serde_json::from_value(serde_json::json!({
        "kind": "Static", "args": {
            "kind": "Ordinary",
            "affected": {"Objects": {"kind": "One", "args": {"kind": "Source"}}},
            "changes": [change]
        }
    }))
    .unwrap()
}

fn definition(embedded: &ir::Ability) -> ir::TokenDefinition {
    serde_json::from_value(serde_json::json!({
        "abilities": [embedded], "abilities_of": null,
        "card_types": ["Creature"], "chosen_color": false,
        "chosen_creature_type": false, "colors": [], "name": "FromSubtypes",
        "power_toughness": [{"kind":"Constant", "args":2}, {"kind":"Constant", "args":2}],
        "subtypes": ["Shapeshifter"], "supertypes": []
    }))
    .unwrap()
}

#[test]
fn token_banding_operands_keep_named_static_and_refuse_other_filters() {
    let mechanic = |name: &str, filter: serde_json::Value| -> ir::Ability {
        serde_json::from_value(serde_json::json!({"kind":"Mechanic", "args":{
            "mechanic":name,"cost":null,"amount":null,"filter":filter
        }}))
        .unwrap()
    };
    let banding = mechanic("Banding", serde_json::Value::Null);
    let mut node = Lowering::default();
    let token = defined(&mut node, &definition(&banding)).unwrap();
    assert_eq!(token.keywords, [crate::GrantedKeyword::Banding]);
    let named = mechanic(
        "BandsWithOthers",
        serde_json::json!({"kind":"AllOf","args":[
            {"kind":"CardType","args":"Creature"}, {"kind":"Name","args":"Wolves of the Hunt"}
        ]}),
    );
    let mut def = definition(&named);
    def.name = ir::TokenName::Explicit("Wolves of the Hunt".into());
    let mut lowering = Lowering::default();
    let token = defined(&mut lowering, &def).unwrap();
    assert!(token.abilities_as_sentence);
    assert_eq!(token.abilities.len(), 1);
    assert_eq!(
        token.abilities,
        [crate::compiler_banding::source_bands_with_other()]
    );
    def.name = ir::TokenName::Explicit("Other".into());
    assert!(defined(&mut Lowering::default(), &def).is_err());
    let malformed = mechanic("Banding", serde_json::json!({"kind":"Any"}));
    assert!(defined(&mut Lowering::default(), &definition(&malformed)).is_err());
}

#[test]
fn token_banding_normal_path_keeps_program_and_catalog() {
    use super::super::CompilePath;
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (name, text, kind, token_name, keyword) in [
        (
            "Errand of Duty",
            "Create a 1/1 white Knight creature token with banding.",
            "Instant",
            "Knight Token",
            crate::GrantedKeyword::Banding,
        ),
        (
            "Master of the Hunt",
            "{2}{G}{G}: Create a 1/1 green Wolf creature token named Wolves of the Hunt. It has \"bands with other creatures named Wolves of the Hunt.\"",
            "Creature — Human",
            "Wolves of the Hunt",
            crate::GrantedKeyword::BandsWithOther,
        ),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"cdf89ad2-ce08-4708-88c2-8acdc861526d", "name":name,
            "layout":"normal", "type_line":kind, "oracle_text":text,
            "mana_cost":"{1}{W}", "power":"2", "toughness":"2"
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let card = result.unwrap();
        assert!(
            card.abilities[0]
                .program
                .operations
                .iter()
                .any(|op| matches!(
                    op,
                    Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::CreateToken,
                        ..
                    }
                ))
        );
        let token = &card.tokens[0];
        assert_eq!(token.spec.name, token_name);
        assert_eq!((token.spec.power, token.spec.toughness), (1, 1));
        assert_eq!(token.spec.permanent_types, [crate::PermanentType::Creature]);
        if keyword == crate::GrantedKeyword::Banding {
            assert_eq!(token.spec.keywords, [keyword]);
            assert_eq!(token.spec.colors, [crate::ManaColor::White]);
            assert_eq!(token.spec.subtypes, ["Knight"]);
        } else {
            assert_eq!(token.spec.colors, [crate::ManaColor::Green]);
            assert_eq!(token.spec.subtypes, ["Wolf"]);
            assert!(matches!(
                crate::decode_static_operation(&token.abilities[0].program),
                Ok(crate::StaticOperation::ModifyPowerToughness {
                    keyword: Some(crate::GrantedKeyword::BandsWithOther),
                    ..
                })
            ));
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

fn changeling() -> ir::Ability {
    serde_json::from_value(serde_json::json!({
        "kind":"Static", "args": {
            "kind":{"CharacteristicDefining":{"contributes_to_color_identity":true,"keyword":{"kind":"Changeling"}}},
            "affected":{"Objects":{"kind":"One","args":{"kind":"Source"}}},
            "changes":[{"kind":"AllCreatureTypes"}]
        }
    })).unwrap()
}

#[test]
fn embedded_static_programs_use_the_token_source_and_retain_the_rule() {
    let rules = crate::default_ruleset().unwrap();
    let mut keys = Vec::new();
    for (action, expected) in [
        ("Block", RestrictionKind::CantBlockAttackerPowerAtLeast),
        ("BeBlocked", RestrictionKind::CantBeBlocked),
    ] {
        let static_ability = ability(&serde_json::json!({"kind":"Rule", "args":{
            "Prohibit":{(action):{"kind":"Any"}}
        }}));
        let (token, compiled) = quoted_token(&definition(&static_ability), &rules);
        assert_eq!(token.abilities.len(), 1);
        assert!(
            compiled
                .program
                .operations
                .iter()
                .any(|operation| matches!(operation,
                    Operation::EmitRestriction { kind, .. } if *kind == expected
                ))
        );
        keys.push(crate::token_key::TokenKey::new(&token));
    }
    // The declarations hold no behavior. The identities keep them apart.
    assert_ne!(keys[0], keys[1]);
}

#[test]
fn embedded_changeling_requires_the_defining_source_and_all_types() {
    let token = recipe(
        &mut Lowering::default(),
        &ir::TokenWords::CreatingEffect,
        &ir::TokenRecipe::Defined(definition(&changeling())),
    )
    .unwrap();
    assert_eq!(token.keywords, [crate::GrantedKeyword::Changeling]);
    assert!(token.abilities.is_empty());
    let keyword: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind": "Keyword", "args": {"kind": "Changeling"}
    }))
    .unwrap();
    let token = recipe(
        &mut Lowering::default(),
        &ir::TokenWords::CreatingEffect,
        &ir::TokenRecipe::Defined(definition(&keyword)),
    )
    .unwrap();
    assert_eq!(token.keywords, [crate::GrantedKeyword::Changeling]);
    let mut invalid = changeling();
    let ir::Ability::Static { changes, .. } = &mut invalid else {
        panic!("static")
    };
    changes.clear();
    assert!(
        recipe(
            &mut Lowering::default(),
            &ir::TokenWords::CreatingEffect,
            &ir::TokenRecipe::Defined(definition(&invalid))
        )
        .is_err()
    );
    let mut invalid = changeling();
    let ir::Ability::Static { kind, .. } = &mut invalid else {
        panic!("static")
    };
    *kind = ir::StaticKind::Ordinary;
    assert!(
        recipe(
            &mut Lowering::default(),
            &ir::TokenWords::CreatingEffect,
            &ir::TokenRecipe::Defined(definition(&invalid))
        )
        .is_err()
    );
    let mut invalid = changeling();
    let ir::Ability::Static { affected, .. } = &mut invalid else {
        panic!("static")
    };
    *affected = serde_json::from_value(serde_json::json!({"Players":{"kind":"All"}})).unwrap();
    assert!(
        recipe(
            &mut Lowering::default(),
            &ir::TokenWords::CreatingEffect,
            &ir::TokenRecipe::Defined(definition(&invalid))
        )
        .is_err()
    );
}

#[test]
fn birthing_boughs_node_token_catalog_and_display() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"c6836d78-ca71-4413-aced-d4de19976221", "name":"Birthing Boughs",
        "layout":"normal", "mana_cost":"{3}", "type_line":"Artifact",
        "oracle_text":"{4}, {T}: Create a 2/2 colorless Shapeshifter creature token with changeling. (It is every creature type.)",
        "keywords":[]
    })).unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&source, &ruleset);
    assert_eq!(path, super::super::CompilePath::Node);
    let card = result.unwrap();
    assert_eq!(card.tokens.len(), 1);
    assert_eq!(
        card.tokens[0].spec.keywords,
        [crate::GrantedKeyword::Changeling]
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let token = &catalog.tokens[0];
    assert_eq!(
        token.keywords,
        [catalog.registries.keywords.id_for("Changeling").unwrap()]
    );
    let creator = catalog
        .abilities
        .iter()
        .find(|a| a.token_definitions.contains(&token.id))
        .unwrap();
    assert!(
        catalog
            .program(creator.programs.resolution.unwrap())
            .unwrap()
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::CreateToken,
                    ..
                }
            ))
    );
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        "{4}, {T}: Create a 2/2 colorless Shapeshifter creature token with changeling."
    );
}

fn cursed_role_creation() -> ir::Operation {
    serde_json::from_value(serde_json::json!({
        "kind":"CreateTokens", "args":{
            "players":{"kind":"One","args":{"kind":"AbilityController"}},
            "entry":{"controller":null,"counters":[],"tapped":false,"states":[{"AttachedTo":{"kind":"Source"}}]},
            "tokens":[{"amount":{"kind":"Constant","args":1},"words":"Rules", "recipe":{"Defined":{
                "name":{"Explicit":"Cursed"},"colors":[],"chosen_color":false,"chosen_creature_type":false,
                "supertypes":[],"card_types":["Enchantment"],"subtypes":["Aura","Role"],
                "power_toughness":null,"abilities_of":null,"abilities":[
                    {"kind":"Enchant","args":{"hosts":{"Permanents":{"kind":"CardType","args":"Creature"}}}},
                    {"kind":"Static","args":{"kind":"Ordinary", "affected":{"Objects":{"kind":"One","args":{"kind":"AttachedTo","args":{"kind":"Source"}}}},
                        "changes":[{"kind":"SetBasePowerToughness","args":{"power":{"kind":"Constant","args":1},"toughness":{"kind":"Constant","args":1}}}]}}
                ]
            }}}]
        }
    })).unwrap()
}

#[test]
fn source_attached_role_uses_exact_source_without_global_validation() {
    use super::super::bindings::{Bindings, Scope};
    use vizier_rules::{ActionKind, ProgramKind};
    let operation = cursed_role_creation();
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    assert!(super::super::role::to_attached(&mut scope, &operation).is_some());
    assert_eq!(scope.tokens.len(), 1);
    assert_eq!(scope.tokens[0].name, "Cursed");
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::AsTarget { .. }))
    );
    assert!(
        !program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ValidateTarget { .. }))
    );
    assert!(program.operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::TokenCreationAttached, inputs, .. } if inputs.len() == 3)));
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    let mut unbound = Scope::default();
    assert!(super::super::role::to_attached(&mut unbound, &operation).is_none());
    assert!(unbound.tokens.is_empty());
    let mut invalid = operation;
    if let ir::Operation::CreateTokens { tokens, .. } = &mut invalid {
        tokens[0].amount = ir::Expr::Constant(2);
    }
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    assert!(super::super::role::to_attached(&mut scope, &invalid).is_none());
    assert!(scope.tokens.is_empty());
}

#[test]
fn source_attached_roles_compile_from_entry_triggers() {
    use super::super::CompilePath;
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (text, keywords, role, paid) in [
        (
            "When this creature enters, create a Cursed Role token attached to it. (Enchanted creature is 1/1.)",
            vec!["Role token"],
            "Cursed",
            false,
        ),
        (
            "When this creature enters, you may pay {2}. If you do, create a Sorcerer Role token attached to it. (Enchanted creature gets +1/+1 and has \"Whenever this creature attacks, scry 1.\")",
            vec!["Role token", "Scry"],
            "Sorcerer",
            true,
        ),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000f002", "name":"Node Probe",
            "layout":"normal", "mana_cost":"{1}", "type_line":"Creature — Golem",
            "power":"2", "toughness":"2", "oracle_text":text, "keywords":keywords
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        assert_eq!(card.tokens.len(), 1);
        assert_eq!(card.tokens[0].spec.name, role);
        assert_eq!(card.abilities[0].spec.resolution_payment.is_some(), paid);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{text}: {:?}", rendered.errors);
    }
}

fn typed_token_ability(kind: &str) -> ir::Ability {
    let target = serde_json::json!({
        "chooser": null, "constraints": [], "count": {"Exactly":{"kind":"Constant","args":1}},
        "distribute": null, "filter": {"kind":"Any"}, "kind":"DamageRecipient", "players":null, "slot":0
    });
    if kind == "trigger" {
        serde_json::from_value(serde_json::json!({"kind":"Triggered","args":{
            "announcement":{"modes":null,"targets":[target]},
            "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{
                "kind":"DealDamage","args":{"additional":[],"amount":{"kind":"Constant","args":1},
                    "preventable":true,"recipients":{"kind":"Targets","args":0},"rider":null,"source":{"kind":"Source"}}
            }}}]},
            "event":{"ZoneChange":{"from":"Battlefield","objects":{"kind":"SameObject","args":{"kind":"Source"}},"to":"Graveyard"}},
            "intervening_if":null,"limits":{"per_turn":null,"total":null}
        }})).unwrap()
    } else {
        serde_json::from_value(serde_json::json!({"kind":"Activated","args":{
            "announcement":{"modes":null,"targets":[{
                "chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},"distribute":null,
                "filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}]},
                "kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},"players":null,"slot":0
            }]},
            "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{
                "kind":"CreateContinuousEffect","args":{"affected":{"Objects":{"kind":"One","args":{"kind":"Target","args":{"index":0,"slot":0}}}},
                    "changes":[{"kind":"Pump","args":{"power":{"kind":"Constant","args":1},"toughness":{"kind":"Constant","args":0}}}],
                    "duration":"EndOfTurn","evaluation":"Snapshot","source":{"kind":"Source"}}
            }}}]},
            "cost":{"parts":["TapSymbol"]},"limits":{"activators":null,"condition":null,"keyword":null,"modifiers":[],"once":false,"once_each_turn":false,"sorcery":true},"origin":"Ordinary"
        }})).unwrap()
    }
}

#[test]
fn typed_token_links_keep_node_quotation_and_reject_conflicts() {
    use super::token_links::TokenLinks;
    let rules = crate::default_ruleset().unwrap();
    for kind in ["trigger", "activated"] {
        let mut definition = definition(&typed_token_ability(kind));
        definition.subtypes = vec![oracle_ir_grammar::model::mtg_types::SubType::Devil];
        let (token, compiled) = quoted_token(&definition, &rules);
        assert_eq!(token.abilities, std::slice::from_ref(&compiled.ast));
        assert!(compiled.display.is_some());
        assert!(!compiled.program.operations.is_empty());
        let link = token_links::TokenAbility {
            node: super::super::NodeAbility::Static(super::super::static_ability::color_set(0)),
            display: compiled.display.clone().unwrap(),
            first: 0,
            index: 0,
        };
        let mut links = TokenLinks::default();
        links.insert(&token, 0, link.clone()).unwrap();
        links.insert(&token, 0, link.clone()).unwrap();
        let mut conflicting = link.clone();
        conflicting.display.tokens.clear();
        assert!(links.insert(&token, 0, conflicting).is_err());
        assert!(links.insert(&token, 1, link).is_err());
    }
}

#[test]
fn paid_counter_quantity_requires_the_matching_receipt_component() {
    let amount = |result, component| ir::Expr::PaidCountersRemoved {
        payment: ir::PaymentRef::Resolution(ir::ResultId(result)),
        component,
    };
    let mut scope = Scope {
        removed_counter_count: Some((7, None)),
        ..Scope::default()
    };
    let bound = count(&mut Lowering::default(), &mut scope, &amount(7, vec![0])).unwrap();
    assert_eq!(bound.value_type, vizier_rules::ValueType::Int);
    assert!(count(&mut Lowering::default(), &mut scope, &amount(8, vec![0])).is_err());
    assert!(count(&mut Lowering::default(), &mut scope, &amount(7, vec![1])).is_err());
}

#[test]
fn embedded_aura_prohibition_retains_the_typed_static_program() {
    let embedded = ability(&serde_json::json!({"kind":"Rule", "args":{
        "Prohibit":{"BeAttachedBy":{"attachments":{"kind":"Subtype","args":"Aura"},"keep_existing":false}}
    }}));
    let rules = crate::default_ruleset().unwrap();
    let (token, compiled) = quoted_token(&definition(&embedded), &rules);
    assert_eq!(token.abilities.len(), 1);
    assert!(matches!(
        crate::decode_static_operation(&compiled.program),
        Ok(crate::StaticOperation::AuraAttachmentRestriction { .. })
    ));
    let mut unquoted = Lowering::default();
    unquoted.ruleset = Some(&rules);
    assert!(defined(&mut unquoted, &definition(&embedded)).is_err());
}

/// One token whose sole ability the creating text quotes.
fn quoted_token(
    definition: &ir::TokenDefinition,
    rules: &vizier_rules::Ruleset,
) -> (TokenSpec, crate::CompiledAbility) {
    let display = crate::SourceDisplay {
        tokens: vec![crate::SourceToken::Fixed(
            vizier_content_magic::RulesTextToken::Text("Create a token with \"Text.\"".into()),
        )],
    };
    let get_display = || Some(&display);
    let mut lowering = Lowering::default();
    lowering.ruleset = Some(rules);
    lowering.display = Some(&get_display);
    let token = defined(&mut lowering, definition).unwrap();
    let compiled = lowering
        .token_links
        .compile(&token, 0, 0, rules)
        .unwrap()
        .unwrap();
    (token, compiled)
}

#[test]
fn token_multiple_quotations_keep_regeneration_and_attachment_restriction() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000000901", "name":"Token Foundry",
        "layout":"normal", "mana_cost":"{0}", "type_line":"Artifact",
        "oracle_text":"{0}: Create a 1/1 colorless Insect artifact creature token named Wasp with flying, \"This token can't be enchanted.\", and \"{0}: Regenerate this permanent.\"\n{0}, Sacrifice this artifact: Add {C}."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, super::super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let token = &card.tokens[0];
    assert_eq!(token.spec.keywords, [crate::GrantedKeyword::Flying]);
    assert_eq!(token.abilities.len(), 2);
    assert!(matches!(
        crate::decode_static_operation(&token.abilities[0].program),
        Ok(crate::StaticOperation::AuraAttachmentRestriction { .. })
    ));
    assert!(
        token.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::RegenerateObject,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn token_quotation_count_must_match_embedded_abilities() {
    use crate::{SourceDisplay, SourceToken};
    use vizier_content_magic::RulesTextToken;

    let restriction = ability(&serde_json::json!({"kind":"Rule", "args":{
        "Prohibit":{"BeAttachedBy":{"attachments":{"kind":"Subtype","args":"Aura"},"keep_existing":false}}
    }}));
    let mut def = definition(&restriction);
    def.abilities.push(typed_token_ability("activated"));
    let display = SourceDisplay {
        tokens: vec![SourceToken::Fixed(RulesTextToken::Text(
            "\"One\" and \"Two\" and \"Three\"".into(),
        ))],
    };
    let get_display = || Some(&display);
    let rules = crate::default_ruleset().unwrap();
    let mut lowering = Lowering::default();
    lowering.ruleset = Some(&rules);
    lowering.display = Some(&get_display);
    assert!(defined(&mut lowering, &def).is_err());
}

#[test]
fn tap_power_token_key_binds_each_cost() {
    let rules = crate::default_ruleset().unwrap();
    let lower = |bonuses: &[(&str, i64)]| {
        let change = |(cost, value): &(&str, i64)| {
            serde_json::json!({
                "kind":"Rule","args":{"TapPowerBonus":{
                    "cost":cost,"bonus":{"kind":"Constant","args":value}
                }}
            })
        };
        let (first, more) = bonuses.split_first().unwrap();
        let mut source = ability(&change(first));
        let ir::Ability::Static { changes, .. } = &mut source else {
            unreachable!()
        };
        for pair in more {
            changes.push(serde_json::from_value(change(pair)).unwrap());
        }
        let (token, compiled) = quoted_token(&definition(&source), &rules);
        (crate::token_key::TokenKey::new(&token), compiled.program)
    };
    let crew = lower(&[("Crew", 2)]);
    let both = lower(&[("Saddle", 2), ("Crew", 2)]);
    assert_ne!(crew.0, both.0);
    assert!(matches!(
        crate::decode_static_restriction(&crew.1),
        Ok(crate::StaticRestriction::TapPowerBonus { crew: 2, saddle: 0 })
    ));
}
