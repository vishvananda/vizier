//! Activation zones, static conditions and attachment scope.

use super::NodeCapability;
use crate::gather::Gather as _;
use crate::{AbilityZone, CompiledCard, EffectCondition, EffectSpec};

fn source(type_line: &str, keywords: &[&str], text: &str) -> crate::CardSource {
    let mut card = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f301",
        "name": "Scoped Probe",
        "layout": "normal",
        "mana_cost": "{2}{G}",
        "type_line": type_line,
        "oracle_text": text,
        "keywords": keywords,
    });
    if type_line.contains("Creature") {
        card["power"] = "2".into();
        card["toughness"] = "2".into();
    }
    serde_json::from_value(card).expect("card source")
}

fn compile(source: &crate::CardSource) -> CompiledCard {
    let ruleset = crate::default_ruleset().unwrap();
    crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(source, &ruleset)
        .unwrap()
}

#[test]
fn rendered_conditions_preserve_counter_thresholds_and_source_exclusion() {
    let rules = crate::default_ruleset().unwrap();
    for (kind, text, words) in [
        (
            "Artifact",
            "{T}: You gain 2 life. Activate only if there are three or more brick counters on this artifact.",
            &["three", "brick counters", "this artifact"][..],
        ),
        (
            "Creature — Human",
            "This creature gets +1/+1 as long as you control another green creature.",
            &["another green creature"][..],
        ),
        (
            "Creature — Human",
            "This creature gets +4/+4 as long as there are no cards in your graveyard.",
            &["no cards in your graveyard"][..],
        ),
    ] {
        let card = compile(&source(kind, &[], text));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let card = &catalog.cards[0];
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_face(card.id, card.faces[0]);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let plain = rendered.plain_text(&catalog).unwrap();
        for word in words {
            assert!(plain.contains(*word), "{word:?} missing in {plain:?}");
        }
    }
}

#[test]
fn attached_subtype_and_supertype_guards_select_the_attached_host() {
    use crate::oracle_node::CompilePath;
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Equipped creature gets +1/+1.\nAs long as equipped creature is a Human, it gets an additional +1/+0.\nEquip {2}",
        "Equipped creature gets +3/+0.\nAs long as equipped creature is a Human, it has lifelink.\nEquip {3}",
        "Equipped creature gets +2/+2.\nAs long as equipped creature is legendary, it has hexproof.\nEquip {1}",
        "Enchant creature\nEnchanted creature gets +3/+3.\nAs long as enchanted creature is a Human, it has trample.",
    ] {
        let aura = text.starts_with("Enchant");
        let card = source(
            if aura {
                "Enchantment — Aura"
            } else {
                "Artifact — Equipment"
            },
            &[],
            text,
        );
        let (path, node) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}");
        let node = node.unwrap();
        let selector = node.abilities[if aura { 2 } else { 1 }]
            .static_selector
            .as_ref()
            .unwrap();
        assert_eq!(
            selector.object_relation,
            crate::StaticObjectRelation::AttachedToSource
        );
        if text.contains("legendary") {
            assert_eq!(
                selector.supertype,
                Some(vizier_content_magic::Supertype::Legendary)
            );
        } else {
            assert_eq!(selector.subtypes, ["Human"]);
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let actual = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&actual, &linked).unwrap();
    }
}

#[test]
fn cycling_functions_in_the_hand_and_discards_the_source() {
    for (keywords, text) in [
        (&["Cycling"][..], "Cycling {2}"),
        (&["Cycling"], "Cycling {U}"),
        (&["Cycling"], "Cycling {1}{B}"),
    ] {
        let source = source("Creature — Beast", keywords, text);
        let node = compile(&source);
        assert_eq!(node.abilities[0].spec.active_zones, [AbilityZone::Hand]);
        assert_eq!(
            node.abilities[0]
                .spec
                .activation
                .as_ref()
                .expect("activation")
                .source_disposition,
            crate::ActivationSourceDisposition::Cycle,
            "{text}"
        );
    }
}

#[test]
fn cant_be_countered_functions_on_the_stack() {
    let text = "This spell can't be countered.\nDestroy all creatures.";
    let node = compile(&source("Sorcery", &[], text));
    // The spell's own body belongs to the spell owners.
    assert_eq!(node.abilities[0].spec.active_zones, [AbilityZone::Stack]);
}

#[test]
fn a_swamp_condition_is_an_object_set_the_catalog_holds() {
    let text = "This creature gets +1/+1 as long as you control a Swamp.";
    let node = compile(&source("Creature — Human", &[], text));
    let Some(EffectCondition::ObjectSetNonEmpty(selector)) = &node.abilities[0].static_condition
    else {
        panic!("a nonempty object set");
    };
    assert_eq!(selector.required_subtypes, ["Swamp"]);
    assert_eq!(
        selector.controller,
        Some(crate::EffectRecipient::AbilityController)
    );
}

#[test]
fn an_aura_with_a_qualified_host_names_its_type() {
    let text = "Enchant creature you control\nEnchanted creature gets +1/+1.";
    let source = source("Enchantment — Aura", &["Enchant"], text);
    let audits = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .audit_nodes(&source)
        .expect("readable faces");
    assert!(
        audits.iter().all(super::AbilityAudit::admitted),
        "{audits:?}"
    );
}

#[test]
fn what_the_catalog_cannot_hold_is_refused_with_its_slot() {
    let slot = |type_line: &str, text: &str| {
        let audits = crate::OracleGrammarCompiler::shared()
            .expect("grammar")
            .audit_nodes(&source(type_line, &[], text))
            .expect("readable faces");
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .map(|refusal| refusal.capability)
            .gather::<Vec<_>>()
    };
    // A count the catalog has no condition for.
    assert!(
        slot(
            "Creature — Human",
            "This creature gets +1/+1 as long as you control a creature with power 4 or greater."
        )
        .contains(&NodeCapability::Engine(
            "a static guard cannot read this while layers apply"
        ))
    );
    // A pump of a noncreature source.
    assert!(
        slot(
            "Artifact",
            "This artifact gets +1/+1 as long as you control a Swamp."
        )
        .iter()
        .any(|capability| matches!(capability, NodeCapability::Engine(_)))
    );
}

#[test]
fn protection_keeps_only_its_source_and_uses_the_recorded_color() {
    for (choice, color) in [
        ("", "green"),
        ("As this Aura enters, choose a color.\n", "the chosen color"),
    ] {
        let text = format!(
            "Enchant creature\n{choice}Enchanted creature has protection from {color}. This effect doesn't remove this Aura."
        );
        let node = compile(&source("Enchantment — Aura", &["Enchant"], &text));
        let actual = node.abilities.last().unwrap();
        assert!(actual.spec.effects.is_empty());
        assert!(
            actual
                .static_selector
                .as_ref()
                .is_some_and(crate::StaticPermanentSelector::attached_to_source)
        );
    }
    let text = "Enchant creature\nEnchanted creature has protection from the chosen color. This effect doesn't remove this Aura.";
    let source = source("Enchantment — Aura", &["Enchant"], text);
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &crate::default_ruleset().unwrap());
    assert!(result.is_err(), "{path:?}");
}

#[test]
fn qualified_land_mana_retains_the_domain_and_colorless_choice() {
    for (kind, lands, count) in [
        ("color", "a land an opponent controls", 5),
        ("color", "a basic land you control", 5),
        ("color", "a land you control", 5),
        ("type", "a land you control", 6),
    ] {
        let text = format!("{{T}}: Add one mana of any {kind} that {lands} could produce.");
        let node = compile(&source("Artifact", &[], &text));
        let actual = &node.abilities[0];
        assert!(actual.spec.effects.is_empty());
        let activation = actual.spec.activation.as_ref().unwrap();
        assert!(activation.mana_ability && activation.taps_source);
        assert_eq!(activation.mana_kind_choices.len(), count);
    }
}

#[test]
fn attached_events_keep_the_host_observed_at_trigger_time() {
    for text in [
        "When enchanted creature is dealt damage, destroy it.",
        "Whenever enchanted creature deals damage, this Aura deals that much damage to that creature.",
        "Whenever enchanted creature becomes tapped, you draw a card.",
        "When enchanted creature leaves the battlefield, create a 1/1 white Spirit creature token with flying.",
    ] {
        let printed = format!("Enchant creature\n{text}");
        let node = compile(&source("Enchantment — Aura", &["Enchant"], &printed));
        let actual = node.abilities.last().unwrap();
        assert!(
            crate::catalog_builder::display::is_node_lowered(actual),
            "{text}"
        );
        assert!(actual.spec.effects.is_empty());
        assert_eq!(
            actual.program.kind,
            vizier_rules::ProgramKind::TriggerResolution
        );
    }
}

#[test]
fn attached_creature_condition_keeps_a_permanent_host() {
    let text = "Enchant artifact or creature\nAs long as enchanted permanent is a creature, it gets +2/+1.";
    let node = compile(&source("Enchantment — Aura", &["Enchant"], text));
    let ability = &node.abilities[1];
    let selector = ability.static_selector.as_ref().unwrap();
    assert!(selector.attached_to_source());
    assert!(selector.permanent_types.is_empty());
    assert_eq!(
        ability.static_condition,
        Some(EffectCondition::AttachedObjectHasPermanentType(
            crate::PermanentType::Creature
        ))
    );
}

#[test]
fn forecast_hand_activation_lowers_program_and_payment() {
    use super::CompilePath;
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (type_line, text) in [
        (
            "Instant",
            "Forecast — {2}{W}, Reveal this card from your hand: Tap target untapped creature. (Activate only during your upkeep and only once each turn.)",
        ),
        (
            "Instant",
            "Forecast — {W}, Reveal this card from your hand: Target creature gets +1/+1 until end of turn. (Activate only during your upkeep and only once each turn.)",
        ),
        (
            "Sorcery",
            "Forecast — {2}{U}, Reveal this card from your hand: Each player draws a card. (Activate only during your upkeep and only once each turn.)",
        ),
    ] {
        let card = source(type_line, &["Forecast"], text);
        let (path, node) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}");
        let node = node.unwrap();
        assert_eq!(node.abilities.len(), 1);
        let actual = &node.abilities[0];
        assert_eq!(actual.spec.active_zones, [AbilityZone::Hand]);
        // Forecast changes how the cost is paid, while ordinary
        // node lowering still owns the target and the resolving effect.
        let effect = text.split_once(": ").unwrap().1.split_once(" (").unwrap().0;
        let plain = source("Artifact", &[], &format!("{{1}}: {effect}"));
        let (path, plain) = compiler.compile_with_path(&plain, &rules);
        assert_eq!(path, CompilePath::Node);
        let plain = plain.unwrap();
        assert_eq!(actual.spec.targets, plain.abilities[0].spec.targets);
        assert_eq!(actual.program, plain.abilities[0].program);
        assert_eq!(
            actual.continuous_programs,
            plain.abilities[0].continuous_programs
        );
        let activation = node.abilities[0].spec.activation.as_ref().unwrap();
        assert_eq!(
            activation.timing,
            crate::ActivationTiming::during_step(crate::TriggerStep::Upkeep, true)
        );
        assert_eq!(activation.tracking, crate::ActivationTracking::OnceEachTurn);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn forecast_creature_source_keeps_target_binding() {
    use super::CompilePath;
    let card = source(
        "Creature — Human Rebel",
        &["Forecast"],
        "Forecast — {1}{W}, Reveal this creature from your hand: Target creature gains shadow until end of turn. (Activate only during your upkeep and only once each turn.)",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, node) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node);
    let node = node.unwrap();
    assert_eq!(
        node.abilities[0].spec.additional_costs,
        vec![crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::ForecastReveal {
                creature_word: false
            }
        )]
    );
    assert_eq!(node.abilities[0].spec.active_zones, [AbilityZone::Hand]);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert!(
        rendered
            .plain_text(&catalog)
            .unwrap()
            .contains("Reveal this creature from your hand")
    );
}

#[test]
fn quantified_turn_and_poison_guards_compile_to_static_metadata() {
    use super::CompilePath;
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (type_line, text, expected) in [
        (
            "Creature — Cat",
            "During turns other than yours, this creature gets +0/+2.",
            EffectCondition::Not(Box::new(EffectCondition::SourceControllerIsActivePlayer)),
        ),
        (
            "Creature — Human",
            "Corrupted — As long as an opponent has three or more poison counters, this creature has double strike.",
            EffectCondition::OpponentCountersAtLeast(
                vizier_content_magic::OpponentCounterThreshold {
                    counter: crate::CounterKind::Poison,
                    count: 3,
                },
            ),
        ),
    ] {
        let card = source(type_line, &[], text);
        let (path, node) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}");
        let node = node.unwrap();
        let ability = &node.abilities[0];
        assert_eq!(ability.static_condition, Some(expected), "{text}");
        assert_eq!(
            ability.program.kind,
            vizier_rules::ProgramKind::ContinuousContribution
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn turn_guard_preserves_controlled_and_tapped_recipients() {
    use super::CompilePath;
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (type_line, text, tapped) in [
        (
            "Enchantment",
            "During your turn, creatures you control get +2/+0.\nDuring turns other than yours, creatures you control get +0/+2.",
            false,
        ),
        (
            "Creature — Elf Druid",
            "During turns other than yours, tapped creatures you control have hexproof.",
            true,
        ),
    ] {
        let card = source(type_line, &[], text);
        let (path, node) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}");
        let node = node.unwrap();
        let ability = node.abilities.last().unwrap();
        assert_eq!(
            ability.static_condition,
            Some(EffectCondition::Not(Box::new(
                EffectCondition::SourceControllerIsActivePlayer
            )))
        );
        let selector = ability.static_selector.as_ref().unwrap();
        assert_eq!(selector.tapped, tapped.then_some(true));
        assert_eq!(
            selector.controller,
            crate::StaticControllerScope::SourceController
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn conditional_attached_land_grant_uses_live_recipient_type() {
    use crate::oracle_node::CompilePath;
    let card = source(
        "Enchantment — Aura",
        &["Enchant"],
        "Enchant creature or land\nAs long as enchanted permanent is a creature, it gets +2/+2.\nAs long as enchanted permanent is a land, it has \"{T}: Add two mana of any one color.\"",
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let grant = card
        .abilities
        .iter()
        .flat_map(|a| &a.spec.effects)
        .find_map(|effect| {
            if let EffectSpec::StaticGrantAbility {
                selector,
                granted_ability_ordinal,
            } = effect
            {
                Some((selector, *granted_ability_ordinal))
            } else {
                None
            }
        })
        .expect("land grant");
    assert_eq!(
        grant.0.object_relation,
        crate::StaticObjectRelation::AttachedToSource
    );
    assert_eq!(grant.0.permanent_types, [crate::PermanentType::Land]);
    assert!(card.abilities.iter().any(|a| {
        a.ordinal == grant.1
            && !a.intrinsic
            && a.spec
                .activation
                .as_ref()
                .is_some_and(|a| a.mana_ability && a.taps_source)
    }));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn attached_subtype_guard_keeps_granted_activation_and_companion() {
    use crate::oracle_node::CompilePath;
    let card = source(
        "Enchantment — Aura",
        &["Enchant"],
        "Enchant creature\nEnchanted creature has \"{T}: This creature deals 1 damage to target creature.\"\nAs long as enchanted creature is a Wizard, it has \"{T}: This creature deals 2 damage to target creature.\"",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let (selector, ordinal) = card
        .abilities
        .iter()
        .flat_map(|a| &a.spec.effects)
        .find_map(|effect| {
            if let EffectSpec::StaticGrantAbility {
                selector,
                granted_ability_ordinal,
            } = effect
                && selector.subtypes == ["Wizard"]
            {
                Some((selector, *granted_ability_ordinal))
            } else {
                None
            }
        })
        .expect("conditional grant");
    assert_eq!(
        selector.object_relation,
        crate::StaticObjectRelation::AttachedToSource
    );
    let companion = card
        .abilities
        .iter()
        .find(|a| a.ordinal == ordinal)
        .unwrap();
    assert!(!companion.intrinsic);
    assert!(
        companion
            .spec
            .activation
            .as_ref()
            .is_some_and(|a| a.taps_source)
    );
    assert_eq!(
        companion.program.kind,
        vizier_rules::ProgramKind::Resolution
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn attached_blocking_and_count_guards_preserve_both_operands() {
    use crate::oracle_node::CompilePath;
    let card = source(
        "Enchantment — Aura",
        &["Enchant"],
        "Enchant creature\nEnchanted creature has flying.\nEnchanted creature has first strike as long as it's blocking and you control a snow land.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|a| a.static_condition == Some(EffectCondition::SourceControllerControlsSnowLand))
        .unwrap();
    let selector = ability.static_selector.as_ref().unwrap();
    assert_eq!(
        selector.object_relation,
        crate::StaticObjectRelation::AttachedToSource
    );
    assert!(selector.blocking);
    assert_eq!(
        ability.program.kind,
        vizier_rules::ProgramKind::ContinuousContribution
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn plotted_source_trigger_normal_compilation_keeps_target_and_damage() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{Operation, ProposalKind};

    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"6a0a7b02-10e6-4dbf-8356-659095519480",
        "name":"Longhorn Sharpshooter", "layout":"normal", "mana_cost":"{2}{R}",
        "type_line":"Creature — Minotaur Rogue", "power":"3", "toughness":"3",
        "oracle_text":"Reach\nWhen this card becomes plotted, it deals 2 damage to any target.\nPlot {3}{R} (You may pay {3}{R} and exile this card from your hand. Cast it as a sorcery on a later turn without paying its mana cost. Plot only as a sorcery.)",
        "keywords":["Reach", "Plot"]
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
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability
                .spec
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.event == crate::TriggerEventKind::BecomesPlotted)
        })
        .unwrap();
    assert_eq!(ability.spec.active_zones, [AbilityZone::Exile]);
    assert_eq!(
        ability.spec.trigger.as_ref().unwrap().subject,
        crate::TriggerSubject::Source
    );
    assert_eq!(ability.spec.targets.len(), 1);
    assert_eq!(
        ability.spec.targets[0].predicate,
        crate::TargetSpecPredicate::Any
    );
    let operations = &ability.program.operations;
    let (target, amount) = operations
        .iter()
        .find_map(|op| {
            if let Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs,
            } = op
                && let [target, amount] = inputs.as_slice()
            {
                return Some((*target, *amount));
            }
            None
        })
        .unwrap();
    assert!(operations.iter().any(|op| matches!(op, Operation::ValidateTarget { target: validated, .. } if *validated == target)));
    assert!(
        operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { out, value: 2 } if *out == amount))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn plotted_event_requires_exile_scope_and_source_subject() {
    use super::{context::Lowering, trigger};
    use oracle_ir_grammar::model::ir;
    let event: ir::EventSpec = serde_json::from_value(serde_json::json!({"Object":{
        "event":"Plotted", "objects":{"kind":"SameObject","args":{"kind":"Source"}}
    }}))
    .unwrap();
    let mut lowering = Lowering::default();
    assert!(trigger::lower_event(&mut lowering, &event).is_err());
    lowering.zones = Some(vec![AbilityZone::Hand]);
    assert!(trigger::lower_event(&mut lowering, &event).is_err());
    lowering.zones = Some(vec![AbilityZone::Exile]);
    assert!(trigger::lower_event(&mut lowering, &event).is_ok());
    let other: ir::EventSpec = serde_json::from_value(serde_json::json!({"Object":{
        "event":"Plotted", "objects":{"kind":"Any"}
    }}))
    .unwrap();
    assert!(trigger::lower_event(&mut lowering, &other).is_err());
}

#[test]
fn chosen_unique_color_guards_static_and_state_trigger() {
    use super::CompilePath;
    use vizier_rules::{ActionKind, Operation};
    let card: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"72eaaa73-3263-46e9-aa86-5862d3aed20a","name":"Call to Arms","layout":"normal","mana_cost":"{1}{W}","type_line":"Enchantment","oracle_text":"As this enchantment enters, choose a color and an opponent.\nWhite creatures get +1/+1 as long as the chosen color is the most common color among nontoken permanents the chosen player controls but isn't tied for most common.\nWhen the chosen color isn't the most common color among nontoken permanents the chosen player controls or is tied for most common, sacrifice this enchantment."}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let artifact = result.unwrap();
    assert_eq!(
        crate::decode_static_operation(&artifact.abilities[0].program),
        Ok(crate::StaticOperation::EntersChooseValues {
            choices: vec![
                crate::EntryValueKind::Color,
                crate::EntryValueKind::Opponent
            ]
        })
    );
    let condition = EffectCondition::ChosenColorIsUniqueMostCommonNontokenColor;
    assert_eq!(
        artifact.abilities[1].static_condition,
        Some(condition.clone())
    );
    let trigger = artifact.abilities[2].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::StateTrigger);
    assert_eq!(
        trigger.observation_condition,
        Some(crate::TriggerObservationCondition::PermanentSet(
            EffectCondition::Not(Box::new(condition))
        ))
    );
    assert!(
        artifact.abilities[2]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::SacrificeObject,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&artifact)).unwrap();
    let catalog = crate::build_catalog(vec![artifact], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let guard = catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .find_map(|contribution| contribution.condition.as_ref())
        .unwrap();
    assert_eq!(
        guard.quantifier,
        vizier_content_magic::PermanentSetQuantifier::UniqueMostCommonColor
    );
    assert_eq!(
        guard.predicate.controller,
        Some(vizier_content_magic::PermanentSetController::SourceChosenPlayer { slot: 0 })
    );
    assert_eq!(
        guard.predicate.color,
        Some(vizier_content_magic::PermanentSetColor::SourceChosenColor { slot: 0 })
    );
    assert!(guard.predicate.nontoken);
    assert!(!guard.negated);
}

#[test]
fn most_common_color_refuses_unbound_or_changed_operands() {
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    let original = serde_json::json!({"kind":"MostCommonColor","args":{
        "color":{"kind":"Vocabulary","args":{"family":"Color","form":"TheChosenColor"}},
        "objects":{"kind":"Zone","args":{"kind":"Permanent","scope":{"Shared":"Battlefield"},"filter":{"kind":"AllOf","args":[
            {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"Chosen"}}},
            {"kind":"Not","args":{"kind":"Token"}}
        ]}}},"tied":false
    }});
    let mut lowering = Lowering::default();
    let condition: ir::Condition = serde_json::from_value(original.clone()).unwrap();
    assert!(
        super::scoped::permanent_state(&mut lowering, &condition)
            .unwrap()
            .is_none()
    );
    lowering.entry_value = Some(super::replacement::EntryChoice::ColorAndOpponent);
    assert_eq!(
        super::scoped::permanent_state(&mut lowering, &condition).unwrap(),
        Some(EffectCondition::ChosenColorIsUniqueMostCommonNontokenColor)
    );
    for (pointer, value) in [
        ("/args/tied", serde_json::json!(true)),
        (
            "/args/objects/args/scope/Shared",
            serde_json::json!("Graveyard"),
        ),
        (
            "/args/objects/args/filter/args/0/args/args/kind",
            serde_json::json!("AbilityController"),
        ),
        (
            "/args/objects/args/filter/args/1/args/kind",
            serde_json::json!("Any"),
        ),
        ("/args/color/args/form", serde_json::json!("OtherColor")),
    ] {
        let mut changed = original.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        let condition: ir::Condition = serde_json::from_value(changed).unwrap();
        assert!(
            super::scoped::permanent_state(&mut lowering, &condition)
                .unwrap()
                .is_none(),
            "{pointer}"
        );
    }
}

#[test]
fn flutterfox_artifact_or_enchantment_condition_is_node_lowered() {
    let card = source(
        "Creature — Fox",
        &[],
        "As long as you control an artifact or enchantment, this creature has flying.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
