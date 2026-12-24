//! Granted abilities, Equip and attached-host objects.

use crate::{CardSource, CompiledCard};

#[test]
fn well_rested_grant_compiles_with_per_grant_untap_limit() {
    use super::CompilePath;
    use vizier_rules::{Operation, ProposalKind};
    let input: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"f8cebb33-9235-4f63-8171-15af8b8e1436",
        "name":"Well Rested", "layout":"normal", "mana_cost":"{1}{G}",
        "type_line":"Enchantment — Aura", "keywords":["Enchant"],
        "oracle_text":"Enchant creature\nEnchanted creature has \"Whenever this creature becomes untapped, put two +1/+1 counters on it, then you gain 2 life and draw a card. This ability triggers only once each turn.\""
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let granted =
        card.abilities
            .iter()
            .find(|ability| {
                ability.spec.trigger.as_ref().is_some_and(|trigger| {
                    trigger.event == crate::TriggerEventKind::BecomesUntapped
                })
            })
            .unwrap();
    let trigger = granted.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert_eq!(
        trigger.observation_condition,
        Some(crate::TriggerObservationCondition::OnlyOnceEachTurn)
    );
    for kind in [
        ProposalKind::CounterChange,
        ProposalKind::LifeChange,
        ProposalKind::Draw,
    ] {
        assert!(granted.program.operations.iter().any(|op| matches!(op,
            Operation::ProposeEvent { kind: actual, .. } if *actual == kind)));
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert!(catalog.abilities.iter().any(|ability| {
        ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.observation_condition
                == Some(vizier_content_magic::TriggerObservationCondition::OnlyOnceEachTurn)
        })
    }));
}

#[test]
fn clue_aura_compiles_with_host_union_and_characteristic_replacement() {
    use super::CompilePath;
    use vizier_content_magic::StaticOperation;
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"2829ae08-9964-4679-80e8-46d5d33d10b9",
        "name":"In Too Deep", "layout":"normal", "mana_cost":"{U}{U}",
        "type_line":"Enchantment — Aura", "keywords":["Split second", "Enchant"],
        "oracle_text":"Split second (As long as this spell is on the stack, players can't cast spells or activate abilities that aren't mana abilities.)\nEnchant creature, planeswalker, or Clue\nEnchanted permanent is a colorless Clue artifact with \"{2}, Sacrifice this artifact: Draw a card\" and loses all other abilities. (It's no longer a creature or planeswalker.)"
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let static_ability = card
        .abilities
        .iter()
        .find(|ability| ability.static_selector.is_some())
        .unwrap();
    let operations =
        vizier_content_magic::decode_static_operations(&static_ability.program).unwrap();
    assert!(
        operations
            .iter()
            .any(|op| matches!(op, StaticOperation::RemoveAllAbilities { .. }))
    );
    assert!(
        operations
            .iter()
            .any(|op| matches!(op, StaticOperation::SetColorSet(0)))
    );
    assert!(operations.iter().any(|op| matches!(
        op,
        StaticOperation::ChangeSelectedCardTypes {
            subtype: Some("Clue"),
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn enchant_union_preserves_clue_and_card_type_alternatives() {
    use oracle_ir_grammar::model::{
        ir,
        mtg_types::{CardType, SubType},
    };
    use vizier_rules::ObjectPredicate;
    let hosts = ir::EnchantHosts::Permanents(ir::ObjectFilter::AnyOf(vec![
        ir::ObjectFilter::Subtype(SubType::Clue),
        ir::ObjectFilter::CardType(CardType::Creature),
        ir::ObjectFilter::CardType(CardType::Planeswalker),
    ]));
    let target = super::targets::lower_enchant(
        &mut super::Lowering::default(),
        &mut super::bindings::Scope::default(),
        &hosts,
    )
    .unwrap();
    if let crate::TargetSpecPredicate::ObjectMatching {
        predicate, inputs, ..
    } = target.predicate
    {
        assert_eq!(
            inputs,
            vec![crate::TargetSpecPredicateInput::Subtype("Clue".into())]
        );
        assert_eq!(
            predicate,
            ObjectPredicate::Any(vec![
                ObjectPredicate::CardTypes(
                    crate::PermanentType::Creature.runtime_bit()
                        | crate::PermanentType::Planeswalker.runtime_bit()
                ),
                ObjectPredicate::Subtype(0),
            ])
        );
    } else {
        panic!("expected a union predicate");
    }
    let invalid = ir::EnchantHosts::Permanents(ir::ObjectFilter::AnyOf(vec![]));
    assert!(
        super::targets::lower_enchant(
            &mut super::Lowering::default(),
            &mut super::bindings::Scope::default(),
            &invalid
        )
        .is_err()
    );
}

#[test]
fn attached_host_reads_each_relation_from_the_bound_source() {
    use super::bindings::{Bindings, Extent, Resolution, Scope};
    use oracle_ir_grammar::model::ir::ObjectRef;
    use vizier_rules::{Operation, ProgramKind, QueryKind, ValueType};

    let reference = ObjectRef::AttachedTo(Box::new(ObjectRef::Source));
    let mut lowering = super::context::Lowering::default();
    assert!(
        super::objects::lower_object(&mut lowering, &mut Scope::default(), &reference).is_err()
    );
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        resolution: Resolution::Activated,
        ..Scope::default()
    };
    let host = super::objects::lower_object(&mut lowering, &mut scope, &reference).unwrap();
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    assert_eq!(host.value_type, ValueType::Target);
    assert!(matches!(program.operations.as_slice(), [
        Operation::ValidateTarget { target, target_spec },
        Operation::Query { out: source, kind: QueryKind::TargetObject, inputs: source_input },
        Operation::Query { out: attached, kind: QueryKind::AttachedObject, inputs: attached_input },
        Operation::AsTarget { out, input }, Operation::Return,
    ] if *target_spec == vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC
        && source_input == &[*target] && attached_input == &[*source]
        && *input == *attached && *out == host));

    let mut scope = Scope {
        bindings: Bindings::with_source(),
        extent: Extent::Step,
        resolution: Resolution::Activated,
        ..Scope::default()
    };
    assert!(super::objects::lower_object(&mut lowering, &mut scope, &reference).is_err());
    let mut modal = Scope {
        bindings: Bindings::with_source(),
        resolution: Resolution::Other,
        ..Scope::default()
    };
    assert!(super::objects::lower_object(&mut lowering, &mut modal, &reference).is_err());
    let other = ObjectRef::AttachedTo(Box::new(ObjectRef::Candidate));
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        resolution: Resolution::Activated,
        ..Scope::default()
    };
    assert!(super::objects::lower_object(&mut lowering, &mut scope, &other).is_err());
}

#[test]
fn attached_damage_compiles_normally_with_bound_host_program() {
    use super::CompilePath;
    use vizier_rules::{Operation, QueryKind};
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"879ba7c4-4557-4166-adb0-b52454816e5a", "name":"Enslave",
        "layout":"normal", "mana_cost":"{4}{B}{B}", "type_line":"Enchantment — Aura",
        "oracle_text":"Enchant creature\nYou control enchanted creature.\nAt the beginning of your upkeep, enchanted creature deals 1 damage to its owner.",
        "keywords":["Enchant"]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = catalog
        .abilities
        .iter()
        .find(|ability| ability.trigger.is_some())
        .unwrap();
    let trigger = ability.trigger.as_ref().unwrap();
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert_eq!(trigger.step, Some(crate::TriggerStep::Upkeep));
    let program = catalog
        .program(ability.programs.resolution.unwrap())
        .unwrap();
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::AttachedObject,
            ..
        }
    )));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::ObjectOwner,
            ..
        }
    )));
}

fn source(type_line: &str, text: &str) -> CardSource {
    let keywords: &[&str] = if text.contains("Equip") {
        &["Equip"]
    } else {
        &[]
    };
    serde_json::from_value(serde_json::json!({
        "keywords": keywords,
        "oracle_id": "00000000-0000-4000-8000-00000000f401",
        "name": "Attachment Probe",
        "layout": "normal",
        "mana_cost": "{1}{G}",
        "type_line": type_line,
        "oracle_text": text,
    }))
    .expect("card source")
}

/// The catalog admits the node-lowered card and renders its text.
fn compile(source: &crate::CardSource) -> CompiledCard {
    let ruleset = crate::default_ruleset().unwrap();
    crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(source, &ruleset)
        .unwrap()
}

fn assert_renders(source: &CardSource, text: &str) {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let card = compiler.compile(source, &ruleset).expect("node lowering");
    let result = crate::compile_catalog(
        &ruleset,
        vec![card],
        None,
        crate::CatalogRulesTextPolicy::AllowSyntheticOverlay,
    )
    .unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let catalog = result.catalog;
    let rendered = vizier_content_magic::RulesTextRenderer::new(
        &catalog,
        vizier_content_magic::ReminderPolicy::None,
    )
    .render_card(catalog.cards[0].id);
    assert!(rendered.errors.is_empty(), "{text}: {:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).expect("plain text"), text);
}

#[test]
fn granted_abilities_render_their_text() {
    for (type_line, text) in [
        (
            "Artifact — Equipment",
            "Equipped creature has \"{T}: This creature deals 1 damage to any target.\"\nEquip {2}",
        ),
        (
            "Enchantment — Aura",
            "Enchant creature\nEnchanted creature gets +2/+2 and has \"{T}: This creature deals 1 damage to any target.\"",
        ),
    ] {
        assert_renders(&source(type_line, text), text);
    }
}

/// The host an Aura names is read through the source: "tap enchanted
/// creature" lowers in a trigger and in an activated ability, and a granted
/// triggered ability lowers beside a change of power and toughness.
#[test]
fn attached_hosts_lower_through_nodes() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    for text in [
        "Enchant creature\nWhen this Aura enters, tap enchanted creature.",
        "Enchant creature\n{U}: Tap enchanted creature.",
        "Enchant creature\n{U}: Untap enchanted creature.",
        "Enchant creature\n{B}: Regenerate enchanted creature.",
        "Enchant creature\n{R}: Enchanted creature gets +1/+0 until end of turn.",
        "Enchant creature\n{1}{B}: Put a -1/-1 counter on enchanted creature.",
        "Enchant creature\n{2}{W}: Exile enchanted creature.",
        "Enchant creature\n{1}{B}: Enchanted creature gains trample until end of turn.",
    ] {
        let card = compiler
            .compile(&source("Enchantment — Aura", text), &ruleset)
            .expect(text);
        assert!(
            card.abilities
                .iter()
                .all(crate::catalog_builder::display::is_node_lowered),
            "{text}"
        );
    }
}

/// Battlefield grants retain a selector distinct from an attached host.
#[test]
fn battlefield_grants_have_an_independent_selector_and_companion() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    for (type_line, text) in [
        (
            "Enchantment",
            "All artifacts have \"At the beginning of your upkeep, sacrifice this artifact unless you pay {1}.\"",
        ),
        (
            "Enchantment",
            "Creatures you control have \"{T}: Add {G}.\"",
        ),
        ("Enchantment", "Lands you control have \"{T}: Add {C}.\""),
        (
            "Enchantment",
            "All Slivers have \"{2}: Regenerate this permanent.\"",
        ),
        (
            "Creature — Zombie",
            "Other Zombies have \"{B}: Regenerate this permanent.\"",
        ),
    ] {
        let source = source(type_line, text);
        let card = compiler.compile(&source, &ruleset).unwrap();
        let selector = card
            .abilities
            .iter()
            .find_map(|ability| {
                if let [crate::EffectSpec::StaticGrantAbility { selector, .. }] =
                    ability.spec.effects.as_slice()
                {
                    Some(selector)
                } else {
                    None
                }
            })
            .unwrap_or_else(|| panic!("{text}"));
        assert_ne!(
            selector.object_relation,
            crate::StaticObjectRelation::AttachedToSource,
            "{text}"
        );
        assert!(
            card.abilities.iter().any(|ability| !ability.intrinsic),
            "{text}: {:?}",
            card.abilities
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn a_granted_keyword_and_a_death_trigger_share_the_host() {
    let text = "Enchant creature you control\nEnchanted creature has toxic 2.\nWhen enchanted creature dies, return that card to the battlefield under your control.";
    let node = compile(&source("Enchantment — Aura", text));
    assert_eq!(node.abilities.len(), 4);
    assert_eq!(
        node.abilities[3].trigger_captures.as_deref(),
        Some([crate::TriggerCapture::ZoneChangeSuccessor].as_slice())
    );
}

#[test]
fn host_death_reads_one_predecessor_for_properties_and_controller() {
    use vizier_rules::{Operation, QueryKind, ValueType};
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for (text, property, reads_controller) in [
        (
            "Enchant creature you control\nWhen enchanted creature dies, create X 1/1 white Soldier creature tokens, where X is its power.",
            QueryKind::ObjectPower,
            false,
        ),
        (
            "Enchant creature\nWhen enchanted creature dies, this Aura deals damage equal to that creature's toughness to the creature's controller.",
            QueryKind::ObjectToughness,
            true,
        ),
        (
            "Enchant creature\nWhen enchanted creature dies, you gain X life and draw X cards, where X is its toughness.",
            QueryKind::ObjectToughness,
            false,
        ),
    ] {
        let card = source("Enchantment — Aura", text);
        let (path, result) = grammar.compile_with_path(&card, &rules);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let compiled = result.unwrap();
        let ability = &compiled.abilities[1];
        assert_eq!(
            ability.trigger_captures.as_deref(),
            Some([crate::TriggerCapture::ZoneChangePredecessor].as_slice())
        );
        let mut objects = ability
            .program
            .parameters
            .iter()
            .filter(|p| p.value_type == ValueType::Object);
        let host = *objects.next().unwrap();
        assert_eq!(objects.next(), None);
        let reads =
            |query| {
                ability.program.operations.iter().any(|op| matches!(
            op, Operation::Query { kind, inputs, .. } if *kind == query && inputs == &[host]
        ))
            };
        assert!(reads(property));
        assert_eq!(reads(QueryKind::Controller), reads_controller);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn successor_return_keeps_its_entry_counter() {
    use super::CompilePath;
    use vizier_rules::{ActionKind, Operation};
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"df8fe368-00eb-42fa-89d6-794fc61f8f8c", "name":"Unholy Indenture",
        "layout":"normal", "mana_cost":"{2}{W}", "type_line":"Enchantment — Aura",
        "oracle_text":"Enchant creature\nWhen enchanted creature dies, return that card to the battlefield under your control with a +1/+1 counter on it.",
        "keywords":["Enchant"]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = &card.abilities[1];
    assert_eq!(
        ability.trigger_captures.as_deref(),
        Some([crate::TriggerCapture::ZoneChangeSuccessor].as_slice())
    );
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        Operation::If { then_operations, .. } if then_operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::CounteredObjectRelocation, inputs, .. } if inputs.len() == 10)))));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn restrictions_on_the_enchanted_permanent_preserve_the_enchant_filter() {
    use crate::PermanentType::{Artifact, Creature, Planeswalker};
    for (text, types, restrictions) in [
        (
            "Enchant artifact or creature\nEnchanted permanent doesn't untap during its controller's untap step.",
            vec![Artifact, Creature],
            1,
        ),
        (
            "Enchant artifact, creature, or planeswalker\nEnchanted permanent can't attack or block, and its activated abilities can't be activated.",
            vec![Artifact, Creature, Planeswalker],
            3,
        ),
        (
            "Enchant creature or planeswalker\nEnchanted permanent can't attack or block, and its activated abilities can't be activated.",
            vec![Creature, Planeswalker],
            3,
        ),
    ] {
        let card = compile(&source("Enchantment — Aura", text));
        // Each restriction is a contribution of its own.
        assert_eq!(card.abilities.len(), 1 + restrictions, "{text}");
        let [target] = card.abilities[0].spec.targets.as_slice() else {
            panic!("one enchant target")
        };
        assert_eq!(
            target.predicate,
            crate::TargetSpecPredicate::PermanentTypes(types)
        );
        assert!(card.abilities[1..].iter().all(|ability| {
            ability
                .program
                .operations
                .iter()
                .any(|op| matches!(op, vizier_rules::Operation::EmitRestriction { .. }))
        }));
    }
}

#[test]
fn attached_combat_rules_keep_the_host_and_restriction() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{Operation, RestrictionKind};

    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (text, restriction) in [
        (
            "Enchant creature\nEnchanted creature gets +0/+2 and assigns combat damage equal to its toughness rather than its power.",
            RestrictionKind::AssignCombatDamageUsingToughness,
        ),
        (
            "Enchant creature\nEnchanted creature gets +0/+2 and assigns combat damage equal to its toughness rather than its power.\nEnchanted creature has \"{2}{W}: Untap this creature.\"",
            RestrictionKind::AssignCombatDamageUsingToughness,
        ),
    ] {
        let input = source("Enchantment — Aura", text);
        let (path, result) = compiler.compile_with_path(&input, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        assert!(
            card.abilities.iter().any(|ability| {
                ability.program.operations.iter().any(
            |op| matches!(op, Operation::EmitRestriction { kind, .. } if *kind == restriction)
        )
            }),
            "{text}"
        );
        assert!(
            card.abilities.iter().any(|ability| {
                let attached_creature = |selector: &crate::StaticPermanentSelector| {
                    selector.attached_to_source()
                        && selector.permanent_types == [crate::PermanentType::Creature]
                };
                ability.static_selector.as_ref().is_some_and(attached_creature)
                    || ability.spec.effects.iter().any(|effect| matches!(effect,
                        crate::EffectSpec::StaticSelectedPermanentEffects { selector, .. } if attached_creature(selector)))
            }),
            "{text}"
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn attached_artifact_lock_keeps_typed_selector_and_all_rules() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{Operation, RestrictionKind};
    let text = "Enchant artifact\nEnchanted artifact can't attack or block, and its activated abilities can't be activated.";
    let input = source("Enchantment — Aura", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    // Each restriction is a contribution of its own, in the printed order.
    let [_, attacking, blocking, abilities] = card.abilities.as_slice() else {
        panic!("expected three restrictions: {:?}", card.abilities);
    };
    for (ability, restriction) in [
        (attacking, RestrictionKind::CantAttack),
        (blocking, RestrictionKind::CantBlockAttackerPowerAtLeast),
        (abilities, RestrictionKind::CantActivateAbilities),
    ] {
        let selector = match ability.spec.effects.as_slice() {
            [crate::EffectSpec::StaticSelectedPermanentEffects { selector, .. }] => selector,
            _ => ability.static_selector.as_ref().expect("selector"),
        };
        assert!(selector.attached_to_source());
        assert_eq!(selector.permanent_types, [crate::PermanentType::Artifact]);
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::EmitRestriction { kind, .. } if *kind == restriction
        )));
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn unsupported_attached_combat_operands_remain_refused() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "Enchant land\nEnchanted land gets +0/+2 and assigns combat damage equal to its toughness rather than its power.";
    let audits = compiler
        .audit_nodes(&source("Enchantment — Aura", text))
        .unwrap();
    assert!(
        audits.iter().any(|audit| !audit.refusals.is_empty()),
        "{text}: {audits:?}"
    );
}

/// "Can block only creatures with reach" forbids each block of an attacker
/// without reach (rule 509.1b).
#[test]
fn an_attached_block_rule_tests_each_attacker() {
    use vizier_content_magic::StaticOperation;
    use vizier_rules::ObjectPredicate;
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(
            &source(
                "Enchantment — Aura",
                "Enchant creature\nEnchanted creature can block only creatures with reach.",
            ),
            &crate::default_ruleset().unwrap(),
        );
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card.abilities.last().unwrap();
    assert!(
        ability
            .static_selector
            .as_ref()
            .unwrap()
            .attached_to_source()
    );
    // "Creatures with reach": every attacker is a creature (rule 508.1a), and
    // the description keeps that test beside the keyword.
    let reach = ObjectPredicate::All(vec![
        ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit()),
        ObjectPredicate::Keyword(crate::GrantedKeyword::Reach.runtime_tag()),
    ]);
    let operations = vizier_content_magic::decode_static_operations(&ability.program).unwrap();
    assert!(
        matches!(
            operations.as_slice(),
            [StaticOperation::CantBlockDescribed {
                attackers: ObjectPredicate::Not(allowed),
                operands,
            }] if operands.is_empty() && **allowed == reach
        ),
        "{operations:?}"
    );
}

#[test]
fn attached_player_mana_and_next_spell_cascade_compile() {
    use super::CompilePath;
    use vizier_rules::{ActionKind, Operation, SpellAbility, SpellChange};
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"8f351961-69e3-4637-b010-d13f19daca39",
        "name":"Bigger on the Inside", "layout":"normal", "mana_cost":"{3}{R}{G}",
        "type_line":"Enchantment — Aura", "keywords":["Enchant"],
        "oracle_text":"Enchant artifact or land\nEnchanted permanent has \"{T}: Target player adds two mana of any one color. The next spell they cast this turn has cascade.\" (When they cast their next spell, they exile cards from the top of their library until they exile a nonland card that costs less. They may cast it without paying its mana cost. They put the exiled cards on the bottom in a random order.)"
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let activation = card
        .abilities
        .iter()
        .find(|ability| {
            ability
                .program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ChangeSpell { .. }))
        })
        .unwrap();
    assert!(!activation.intrinsic);
    assert_eq!(activation.spec.targets.len(), 1);
    assert_eq!(
        activation.spec.targets[0].predicate,
        crate::TargetSpecPredicate::Player
    );
    // The target player chooses the color as the ability resolves, then
    // the effect waits for that player's next spell.
    let [target] = activation.program.parameters.as_slice() else {
        panic!("target player");
    };
    let operations = &activation.program.operations;
    assert!(operations.iter().any(|op| matches!(
        op,
        Operation::Choose { player, .. } if player == target
    )));
    assert!(operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction { kind: ActionKind::ProduceColoredMana, inputs, .. }
            if inputs.first() == Some(target)
    )));
    assert!(operations.iter().any(|op| matches!(
        op,
        Operation::ChangeSpell { inputs, next: Some(next), changes }
            if inputs.as_slice() == [*target]
                && next.this_turn
                && changes.as_slice() == [SpellChange::GrantAbility(SpellAbility::Cascade)]
    )));
    let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
    assert!(catalog.abilities.iter().any(|ability| {
        ability
            .link
            .is_some_and(|link| link.role == vizier_content_magic::GRANTED_SPELL_LINK_ROLE)
    }));
}

#[test]
fn attached_combat_restrictions_keep_their_subject_and_direction() {
    use vizier_rules::{Operation, RestrictionKind};
    let rules = crate::default_ruleset().unwrap();
    for (text, restriction) in [
        (
            "Enchant creature\nEnchanted creature can't block.",
            RestrictionKind::CantBlockAttackerPowerAtLeast,
        ),
        (
            "Enchant creature\nEnchanted creature gets +1/+0 and can't be blocked.",
            RestrictionKind::CantBeBlockedByBlockerPowerAtLeast,
        ),
    ] {
        let input = source("Enchantment — Aura", text);
        let card = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile(&input, &rules)
            .unwrap();
        let ability = card.abilities.iter().find(|a|
            a.program.operations.iter().any(|operation| matches!(operation, Operation::EmitRestriction { kind, .. } if *kind == restriction))
        ).unwrap();
        assert!(
            ability
                .static_selector
                .as_ref()
                .unwrap()
                .attached_to_source()
        );
        crate::compile_catalog(
            &rules,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap();
    }
}

#[test]
fn each_protection_color_is_granted_to_the_attached_creature() {
    use crate::{ManaColor, StaticOperation};
    let input = source(
        "Enchantment — Aura",
        "Enchant creature\nEnchanted creature has protection from green and from blue.",
    );
    let rules = crate::default_ruleset().unwrap();
    let card = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&input, &rules)
        .unwrap();
    let colors: Vec<_> = card
        .abilities
        .iter()
        .filter_map(|ability| {
            if let Ok(StaticOperation::ProtectionFromColor {
                color,
                source_attachment_exempt: false,
            }) = crate::decode_static_operation(&ability.program)
            {
                assert!(
                    ability
                        .static_selector
                        .as_ref()
                        .unwrap()
                        .attached_to_source()
                );
                Some(color)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(colors, [ManaColor::Green, ManaColor::Blue]);
    crate::compile_catalog(
        &rules,
        vec![card],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
}
