//! Node lowering of mechanics: keywords the face's list holds, and crew.

use super::NodeAbility;

#[test]
fn jetfire_face_declarations_and_convert_adapt_compile_to_typed_programs() {
    use super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "38de7183-81ef-4a79-b231-7195ba89a281",
        "name": "Jetfire, Ingenious Scientist // Jetfire, Air Guardian",
        "layout": "transform", "keywords": ["More Than Meets the Eye", "Living metal", "Flying","Convert","Adapt"],
        "card_faces": [
            {"name": "Jetfire, Ingenious Scientist", "mana_cost": "{5}{U}{U}", "type_line": "Legendary Artifact Creature — Robot", "power": "3", "toughness": "4", "oracle_text": "More Than Meets the Eye {3}{U} (You may cast this card converted for {3}{U}.)\nFlying\nRemove one or more +1/+1 counters from among artifacts you control: Target player adds that much {C}. This mana can't be spent to cast nonartifact spells. Convert Jetfire."},
            {"name": "Jetfire, Air Guardian", "type_line": "Legendary Artifact — Vehicle", "power": "3", "toughness": "4", "oracle_text": "Living metal (During your turn, this Vehicle is also a creature.)\nFlying\n{U}{U}{U}: Convert Jetfire, then adapt 3. (If it has no +1/+1 counters on it, put three +1/+1 counters on it.)"}
        ]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let audits = compiler.audit_nodes(&source).unwrap();
    assert!(
        audits.iter().all(super::AbilityAudit::admitted),
        "{audits:?}"
    );
    assert!(
        audits
            .iter()
            .filter(|audit| audit.face == 0)
            .filter_map(|audit| audit.lowered.as_ref())
            .any(|node| node.keyword_actions().contains("Convert"))
    );
    assert!(
        audits
            .iter()
            .filter(|audit| audit.face == 1)
            .filter_map(|audit| audit.lowered.as_ref())
            .any(|node| node.keyword_actions().contains("Adapt"))
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(
        card.card.faces[0]
            .converted_cast_cost
            .as_ref()
            .unwrap()
            .symbols,
        vec![
            crate::ManaSymbol::Generic(3),
            crate::ManaSymbol::Kind(crate::ManaKind::Blue)
        ]
    );
    assert!(card.card.faces[1].converted_cast_cost.is_none());
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            vizier_content_magic::counter_mana_convert_program::decode(&ability.program).is_some()
        })
        .expect("distributed counter mana program");
    assert_eq!(ability.face_index, 0);
    assert_eq!(
        vizier_content_magic::counter_mana_convert_program::decode(&ability.program),
        Some(crate::ManaColor::Colorless)
    );
    assert_eq!(
        ability.spec.targets,
        vec![crate::ability_spec::one(crate::TargetSpecPredicate::Player)]
    );
    assert_eq!(
        ability.spec.additional_costs,
        vec![crate::AdditionalCostSpec::RemoveCounters {
            selection: crate::TargetSpecPredicate::SourceControllerPermanentTypes(vec![
                crate::PermanentType::Artifact
            ]),
            counter: crate::CounterKind::PlusOnePlusOne,
            minimum: 1,
        }]
    );
    let activation = ability.spec.activation.as_ref().unwrap();
    assert_eq!(
        activation.mana_spend_restrictions,
        vec![
            crate::ManaSpendRestrictionSpec::cast_card_type_or_non_spell_costs(
                crate::RegionCardType::Permanent(crate::PermanentType::Artifact)
            )
        ]
    );
    assert!(!activation.mana_ability);
    assert_eq!(
        ability.spec.resolution_mana_spend_restrictions,
        activation.mana_spend_restrictions
    );
    assert!(card.coverage.mechanic_ids.contains(&ability.mechanic_id));
    assert!(card.card.keywords.iter().any(|keyword| keyword == "Flying"));

    assert!(card.abilities.iter().any(|ability| ability.face_index == 1
        && vizier_content_magic::convert_adapt_program::decode(&ability.program) == Some(3)));
    assert!(card.abilities.iter().any(|ability| ability.face_index == 1
        && ability.static_condition
            == Some(crate::EffectCondition::SourceControllerIsActivePlayer)
        && ability.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::EmitContribution {
                kind: vizier_rules::ContributionKind::ChangeCardTypes,
                ..
            }
        ))));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert_eq!(catalog.cards[0].faces.len(), 2);
}

#[test]
fn living_metal_rejects_unread_parameters() {
    use oracle_ir_grammar::model::ir;
    let ability = ir::Ability::Mechanic {
        mechanic: ir::Mechanic::LivingMetal,
        cost: None,
        amount: Some(ir::Expr::Constant(1)),
        filter: None,
    };
    if let ir::Ability::Mechanic {
        mechanic,
        cost,
        amount,
        filter,
    } = &ability
    {
        let parameters = super::mechanic::Parameters {
            cost: cost.as_ref(),
            amount: amount.as_ref(),
            filter: filter.as_ref(),
        };
        assert!(
            super::mechanic::declared(
                &mut super::context::Lowering::default(),
                &ability,
                *mechanic,
                parameters
            )
            .is_err()
        );
    } else {
        panic!("expected mechanic");
    }
}

fn source(type_line: &str, text: &str, keywords: &[&str]) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f101",
        "name": "Mechanic Probe",
        "layout": "normal",
        "mana_cost": "{2}",
        "type_line": type_line,
        "oracle_text": text,
        "power": type_line.contains("Creature").then_some("1"),
        "toughness": type_line.contains("Creature").then_some("1"),
        "keywords": keywords,
    }))
    .expect("card source")
}

/// A mechanic the face's keyword list holds compiles to the keyword and no
/// ability for the keyword itself (rule 702.1).
#[test]
fn keyword_mechanics_list_the_keyword_on_the_face() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    for (type_line, text, keyword) in [
        ("Instant", "Convoke\nDraw a card.", "Convoke"),
        ("Instant", "Delve\nDraw a card.", "Delve"),
        ("Instant", "Improvise\nDraw a card.", "Improvise"),
        ("Instant", "Retrace\nDraw a card.", "Retrace"),
        ("Instant", "Jump-start\nDraw a card.", "Jump-start"),
        ("Instant", "Assist\nDraw a card.", "Assist"),
        ("Instant", "Bargain\nDraw a card.", "Bargain"),
        ("Creature — Human", "Phasing", "Phasing"),
        ("Creature — Human", "Banding", "Banding"),
        ("Creature — Human", "Soulbond", "Soulbond"),
    ] {
        let source = source(type_line, text, &[keyword]);
        let node = compiler.compile(&source, &ruleset).expect("node lowering");
        assert!(
            node.card.keywords.iter().any(|name| name == keyword),
            "{text}"
        );
    }
}

/// A mechanic cost may be repeated, or require sacrificing a permanent.
#[test]
fn parameterized_mechanics_bind_their_costs() {
    for (type_line, text) in [
        ("Creature — Human", "Cumulative upkeep—Sacrifice a land."),
        ("Sorcery", "Multikicker {2}\nDraw a card."),
    ] {
        let audits = super::tests::audit(type_line, text);
        assert!(
            !audits.is_empty() && audits.iter().all(super::AbilityAudit::admitted),
            "{text}: {audits:?}"
        );
    }
}

/// Crew N lowers to an activated ability that taps creatures with total
/// power N and makes its Vehicle an artifact creature until end of turn
/// (rule 702.122a).
#[test]
fn crew_emits_the_cost_and_card_types() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    for (text, minimum) in [("Crew 1", 1), ("Crew 2", 2), ("Crew 6", 6)] {
        let mut source = source("Artifact — Vehicle", text, &["Crew"]);
        source.power = Some("3".into());
        source.toughness = Some("3".into());
        let node = compiler.compile(&source, &ruleset).expect("node lowering");
        let node = &node.abilities[0];
        assert!(
            crate::catalog_builder::display::is_node_lowered(node),
            "{text}"
        );
        // The contribution holds the type mask, retain mode and subtype as constants.
        let constants = |program: &vizier_rules::Program| {
            program
                .operations
                .iter()
                .filter_map(|operation| {
                    if let vizier_rules::Operation::ConstInt { value, .. } = operation {
                        Some(*value)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            constants(&node.continuous_programs[0]),
            [3, 1, -1],
            "{text}"
        );
        let emits = |program: &vizier_rules::Program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::EmitContribution {
                        kind: vizier_rules::ContributionKind::ChangeCardTypes,
                        ..
                    }
                )
            })
        };
        assert_eq!(node.continuous_programs.len(), 1, "{text}");
        assert!(emits(&node.continuous_programs[0]), "{text}");
        assert!(
            matches!(
                node.spec.additional_costs.as_slice(),
                [crate::AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::TapCreaturesTotalPower {
                        minimum_power,
                        exclude_source: true,
                    }
                )] if *minimum_power == minimum
            ),
            "{text}"
        );
    }
}

#[test]
fn keyword_mechanic_is_a_printed_keyword() {
    let audits = super::tests::audit("Instant", "Convoke\nDraw a card.");
    assert!(matches!(audits[0].lowered, Some(NodeAbility::Keyword(_))));
}

#[test]
fn linked_attack_and_payment_keywords_compile_from_nodes() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (text, word) in [
        ("Vanishing 2", "Vanishing"),
        ("Vanishing", "Vanishing"),
        ("Battle cry", "Battle cry"),
        ("Myriad", "Myriad"),
        ("Mobilize 2", "Mobilize"),
        ("Extort", "Extort"),
        ("Reinforce 2—{1}{W}", "Reinforce"),
    ] {
        let source = source("Creature — Human", text, &[word]);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let node = result.unwrap();
        for ability in &node.abilities {
            assert!(ability.spec.effects.is_empty(), "{text}");
        }
    }
}

#[test]
fn payments_and_entry_mechanics_emit_node_programs() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (kind, text, word) in [
        ("Creature — Beast", "Offspring {2}", "Offspring"),
        ("Creature — Soldier", "Squad {3}", "Squad"),
        (
            "Creature — Soldier",
            "Squad—Exile four cards from your graveyard.",
            "Squad",
        ),
        ("Creature — Beast", "Riot", "Riot"),
        ("Creature — Beast", "Devour 2", "Devour"),
        ("Creature — Beast", "Graft 2", "Graft"),
        ("Artifact Creature — Beast", "Sunburst", "Sunburst"),
        (
            "Creature — Beast",
            "Kicker {2}\nIf this creature was kicked, it enters with two +1/+1 counters on it.",
            "Kicker",
        ),
        ("Sorcery", "Draw a card.\nConspire", "Conspire"),
        ("Sorcery", "Replicate {U}\nDraw a card.", "Replicate"),
        (
            "Sorcery",
            "Replicate—Pay {E}{E}{E}.\nDraw a card.",
            "Replicate",
        ),
    ] {
        let input = source(kind, text, &[word]);
        let (path, result) = compiler.compile_with_path(&input, &rules);
        assert_eq!(path, super::CompilePath::Node, "{text}: {result:?}");
        let node = result.unwrap();
        for ability in &node.abilities {
            assert!(ability.spec.effects.is_empty(), "{text}");
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        crate::build_catalog(vec![node], &linked).unwrap_or_else(|e| panic!("{text}: {e:?}"));
    }
}

fn validate_mechanic(keyword: &str, text: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let input = source("Creature — Human", text, &[keyword]);
    let (path, node) = compiler.compile_with_path(&input, &rules);
    assert_eq!(path, super::CompilePath::Node, "{text}: {node:?}");
    let node = node.unwrap();
    for ability in &node.abilities {
        assert!(ability.spec.effects.is_empty(), "{text}");
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn champion_mechanics_validate_in_catalog() {
    validate_mechanic("Champion", "Champion a creature");
    validate_mechanic("Champion", "Champion a Goblin or Shaman");
}

#[test]
fn embalm_node_program() {
    validate_mechanic("Embalm", "Embalm {1}{W}");
}

#[test]
fn eternalize_node_program() {
    validate_mechanic("Eternalize", "Eternalize {2}{B}{B}");
}

#[test]
fn encore_node_program() {
    validate_mechanic("Encore", "Encore {5}{R}");
}

#[test]
fn transmute_node_program() {
    validate_mechanic("Transmute", "Transmute {1}{U}{U}");
}

#[test]
fn melee_node_program() {
    validate_mechanic("Melee", "Melee");
}

#[test]
fn training_node_program() {
    validate_mechanic("Training", "Training");
}

#[test]
fn dethrone_node_program() {
    validate_mechanic("Dethrone", "Dethrone");
}

#[test]
fn provoke_node_program() {
    validate_mechanic("Provoke", "Provoke");
}

#[test]
fn firebending_node_program() {
    validate_mechanic("Firebending", "Firebending 3");
}

#[test]
fn afflict_node_program() {
    validate_mechanic("Afflict", "Afflict 2");
}

#[test]
fn annihilator_node_program() {
    validate_mechanic("Annihilator", "Annihilator 2");
}

#[test]
fn scavenge_and_battlefield_static_keep_separate_abilities() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut card = source(
        "Creature — Elf Rogue",
        "All creatures able to block this creature do so.\nScavenge {3}{G}{G}",
        &["Scavenge"],
    );
    card.power = Some("2".into());
    card.toughness = Some("2".into());
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    assert_eq!(node.abilities.len(), 2);
    assert!(
        node.abilities
            .iter()
            .any(|ability| ability.spec.activation.is_some())
    );
    assert!(
        node.abilities
            .iter()
            .all(|ability| !ability.program.operations.is_empty())
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    crate::build_catalog(vec![node], &linked).unwrap();
}
