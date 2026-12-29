//! Node lowering of body bindings: graveyard card targets, "other", the
//! designations, fight and attach.

use vizier_rules::{ActionKind, ObjectPredicate, Operation};

fn source(type_line: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f101",
        "name": "Node Probe",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": type_line,
        "oracle_text": text,
        "power": type_line.contains("Creature").then_some("2"),
        "toughness": type_line.contains("Creature").then_some("2"),
        "keywords": [],
    }))
    .expect("card source")
}

fn compile(type_line: &str, text: &str) -> crate::CompiledCard {
    let ruleset = crate::default_ruleset().expect("ruleset");
    crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile(&source(type_line, text), &ruleset)
        .expect("node lowering")
}

/// Whether the first ability applies `kind`.
fn applies(card: &crate::CompiledCard, kind: ActionKind) -> bool {
    format!("{:?}", card.abilities[0].program.operations)
        .contains(&format!("ApplyAction {{ kind: {kind:?}"))
}

#[test]
fn entry_attach_uses_the_source_and_its_target() {
    let node = compile(
        "Artifact — Equipment",
        "When this Equipment enters, attach it to target creature you control.",
    );
    assert!(node.abilities[0].display.is_some());
    assert!(applies(&node, ActionKind::AttachSourceToTarget));
}

#[test]
fn an_entry_fight_reads_the_source_object() {
    let node = compile(
        "Creature",
        "When this creature enters, it fights target creature you don't control.",
    );
    assert!(node.abilities[0].display.is_some());
    assert!(applies(&node, ActionKind::Fight));
}

/// "Other" removes the source from the selected set (rule 201.5).
#[test]
fn other_creatures_exclude_the_source_from_the_set() {
    for text in [
        "When this creature enters, put a +1/+1 counter on each other creature you control.",
        "When this creature enters, it deals 4 damage to each other creature.",
        "When this creature enters, other creatures you control gain vigilance until end of turn.",
    ] {
        let node = compile("Creature", text);
        assert!(node.abilities[0].display.is_some(), "{text}");
        let mut excluded = false;
        for operation in &node.abilities[0].program.operations {
            if let Operation::SelectMatching {
                predicate, inputs, ..
            } = operation
            {
                predicate.visit(&mut |part| {
                    if let ObjectPredicate::Not(inner) = part
                        && let ObjectPredicate::SameObject(index) = inner.as_ref()
                    {
                        assert_eq!(
                            inputs[usize::from(*index)].value_type,
                            vizier_rules::ValueType::Object
                        );
                        excluded = true;
                    }
                });
            }
        }
        assert!(excluded, "{text}");
    }
}

/// Rule 115.4. "Opponent" limits the player alternative. An explicitly
/// named planeswalker is still an independent legal recipient.
#[test]
fn printed_player_and_planeswalker_targets_keep_their_domains() {
    use super::CompilePath;
    use crate::TargetSpecPredicate::{
        OpponentPlayer, OpponentPlayerOrPlaneswalker, PlayerOrPlaneswalker,
    };
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    for (set, id, predicate) in [
        (
            include_str!("../../../../fixtures/cards/sets/CHK/candidates.jsonl"),
            "2837888c-bfa8-4955-9334-0605ad409f7e",
            PlayerOrPlaneswalker,
        ),
        (
            include_str!("../../../../fixtures/cards/sets/M20/candidates.jsonl"),
            "c1d5a631-a963-43a4-a5c0-1ba23bd88d0f",
            OpponentPlayerOrPlaneswalker,
        ),
        (
            include_str!("../../../../fixtures/cards/sets/ZNR/candidates.jsonl"),
            "27a66362-f2f5-4d46-9faf-a73752753304",
            OpponentPlayer,
        ),
    ] {
        let source =
            serde_json::from_str(set.lines().find(|row| row.contains(id)).unwrap()).unwrap();
        let (path, result) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, CompilePath::Node, "{id}");
        let node = result.unwrap();
        let old = compiler.compile(&source, &ruleset).unwrap();
        let ability = &node.abilities[0];
        assert_eq!(ability.spec.targets[0].predicate, predicate);
        assert_eq!(ability.spec.targets, old.abilities[0].spec.targets);
        assert_eq!(ability.program, old.abilities[0].program);
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        crate::build_catalog(vec![node], &linked).unwrap();
    }
}

#[test]
fn printed_graveyard_intersections_and_counterspells_keep_their_candidates() {
    use super::CompilePath;
    use crate::{PermanentType, TargetSpecPredicate};
    use vizier_content_magic::TargetObjectDomain;
    use vizier_rules::ObjectPredicate;

    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let printed = |set: &str, id: &str| {
        let source =
            serde_json::from_str(set.lines().find(|row| row.contains(id)).unwrap()).unwrap();
        let (path, result) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, CompilePath::Node, "{id}");
        let node = result.unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        crate::build_catalog(vec![node.clone()], &linked).unwrap();
        (source, node)
    };
    let (_, trawler) = printed(
        include_str!("../../../../fixtures/cards/sets/BNG/candidates.jsonl"),
        "0282b5c0-e792-4099-a3fa-329eda11fb44",
    );
    assert_eq!(trawler.abilities.len(), 2);
    for ability in &trawler.abilities {
        let TargetSpecPredicate::ObjectMatching {
            domain: TargetObjectDomain::ControllerGraveyard,
            predicate: ObjectPredicate::All(types),
            ..
        } = &ability.spec.targets[0].predicate
        else {
            panic!("both types in your graveyard");
        };
        assert_eq!(types.len(), 2);
        for kind in [PermanentType::Creature, PermanentType::Enchantment] {
            assert!(types.contains(&ObjectPredicate::CardTypes(kind.runtime_bit())));
        }
    }
    let (_, negate) = printed(
        include_str!("../../../../fixtures/cards/sets/M20/candidates.jsonl"),
        "3407fe41-fdd3-4119-8f70-4bc4590a379f",
    );
    let counter = &negate.abilities[0];
    assert_eq!(
        counter.spec.targets[0].predicate,
        TargetSpecPredicate::SpellNoncreature
    );
    for domain in [
        TargetObjectDomain::Permanent,
        TargetObjectDomain::Graveyard,
        TargetObjectDomain::ControllerGraveyard,
    ] {
        assert_eq!(
            TargetObjectDomain::from_predicate_tag(domain.predicate_tag()),
            Some(domain)
        );
    }
    assert_eq!(TargetObjectDomain::from_predicate_tag(255), None);
}

#[test]
fn numeric_target_on_printed_defeat_reads_current_power() {
    use super::CompilePath;
    use vizier_rules::{IntegerComparison, ObjectNumber, ObjectPredicate};

    let source = serde_json::from_str(
        include_str!("../../../../fixtures/cards/sets/DTK/candidates.jsonl")
            .lines()
            .find(|row| row.contains("21645448-ecbd-4036-b9ed-47cd903079e4"))
            .unwrap(),
    )
    .unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    let crate::TargetSpecPredicate::ObjectMatching {
        domain: vizier_content_magic::TargetObjectDomain::Permanent,
        predicate: ObjectPredicate::All(properties),
        inputs,
    } = &node.abilities[0].spec.targets[0].predicate
    else {
        panic!("Defeat requires both a creature and its power limit")
    };
    assert!(inputs.is_empty());
    assert_eq!(properties.len(), 2);
    assert!(properties.contains(&ObjectPredicate::CardTypes(
        crate::PermanentType::Creature.runtime_bit()
    )));
    assert!(properties.contains(&ObjectPredicate::Compare {
        number: ObjectNumber::Power,
        comparison: IntegerComparison::LessThanOrEqual,
        value: 2,
    }));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    crate::build_catalog(vec![node], &linked).unwrap();
}

#[test]
fn numeric_target_refuses_unread_properties_tests_and_comparisons() {
    use oracle_ir_grammar::model::ir::{Comparison, Expr, NumberTest, ObjectFilter, Property};
    let compare = |comparison| NumberTest::Compare {
        comparison,
        value: Expr::Constant(2),
    };
    for (property, test, form) in [
        (
            Property::Loyalty,
            compare(Comparison::Equal),
            "Property::Loyalty",
        ),
        (
            Property::ManaValue,
            compare(Comparison::SameParity),
            "Comparison::SameParity",
        ),
        (
            Property::Toughness,
            NumberTest::AnyOf(vec![compare(Comparison::SameParity)]),
            "Comparison::SameParity",
        ),
    ] {
        let mut lowering = super::context::Lowering::default();
        assert!(
            super::filter::lower_filter(
                &mut lowering,
                &mut super::bindings::Scope::default(),
                &ObjectFilter::Property { property, test },
            )
            .is_err()
        );
        let refusals = lowering.into_refusals();
        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].form, form);
    }
    // "Toughness 2 or 3": a candidate passes one of the comparisons.
    let either = ObjectFilter::Property {
        property: Property::Toughness,
        test: NumberTest::AnyOf(vec![
            compare(Comparison::Equal),
            compare(Comparison::Greater),
        ]),
    };
    let lowered = super::filter::lower_filter(
        &mut super::context::Lowering::default(),
        &mut super::bindings::Scope::default(),
        &either,
    )
    .expect("number alternatives");
    let toughness = |comparison| vizier_rules::ObjectPredicate::Compare {
        number: vizier_rules::ObjectNumber::Toughness,
        comparison,
        value: 2,
    };
    assert_eq!(
        lowered.predicate,
        Some(vizier_rules::ObjectPredicate::Any(vec![
            toughness(vizier_rules::IntegerComparison::Equal),
            toughness(vizier_rules::IntegerComparison::GreaterThan),
        ]))
    );
    assert!(lowered.inputs.is_empty());
}

#[test]
fn printed_stromkirk_mentor_binds_another_vampire_on_announcement() {
    use super::CompilePath;
    use crate::TargetSpecPredicateInput;
    let source = serde_json::from_str(
        include_str!("../../../../fixtures/cards/sets/SOI/candidates.jsonl")
            .lines()
            .find(|row| row.contains("17cbeec4-b180-48e9-9156-42271f918a9d"))
            .unwrap(),
    )
    .unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    let crate::TargetSpecPredicate::ObjectMatching {
        domain: vizier_content_magic::TargetObjectDomain::Permanent,
        predicate: ObjectPredicate::All(filters),
        inputs,
    } = &node.abilities[0].spec.targets[0].predicate
    else {
        panic!("Mentor must target another Vampire you control")
    };
    let index = |input| {
        u16::try_from(
            inputs
                .iter()
                .position(|candidate| *candidate == input)
                .unwrap(),
        )
        .unwrap()
    };
    assert_eq!(inputs.len(), 3);
    assert!(filters.contains(&ObjectPredicate::Not(Box::new(
        ObjectPredicate::SameObject(index(TargetSpecPredicateInput::Source))
    ))));
    assert!(filters.contains(&ObjectPredicate::ControlledBy(index(
        TargetSpecPredicateInput::Controller
    ))));
    assert!(filters.contains(&ObjectPredicate::Subtype(index(
        TargetSpecPredicateInput::Subtype("Vampire".to_owned())
    ))));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    crate::build_catalog(vec![node], &linked).unwrap();
}

/// Expected object predicates after the old specialized targets retire.
pub(crate) fn creature_with_power_at_most(bound: i64) -> crate::TargetSpecPredicate {
    crate::TargetSpecPredicate::ObjectMatching {
        domain: vizier_content_magic::TargetObjectDomain::Permanent,
        predicate: ObjectPredicate::All(vec![
            ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit()),
            ObjectPredicate::Compare {
                number: vizier_rules::ObjectNumber::Power,
                comparison: vizier_rules::IntegerComparison::LessThanOrEqual,
                value: bound,
            },
        ]),
        inputs: Vec::new(),
    }
}

pub(crate) fn attacking_or_blocking_creature() -> crate::TargetSpecPredicate {
    crate::TargetSpecPredicate::ObjectMatching {
        domain: vizier_content_magic::TargetObjectDomain::Permanent,
        predicate: ObjectPredicate::All(vec![
            ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit()),
            ObjectPredicate::Any(vec![ObjectPredicate::Attacking, ObjectPredicate::Blocking]),
        ]),
        inputs: Vec::new(),
    }
}

pub(crate) fn another_creature() -> crate::TargetSpecPredicate {
    crate::TargetSpecPredicate::ObjectMatching {
        domain: vizier_content_magic::TargetObjectDomain::Permanent,
        predicate: ObjectPredicate::All(vec![
            ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit()),
            ObjectPredicate::Not(Box::new(ObjectPredicate::SameObject(0))),
        ]),
        inputs: vec![crate::TargetSpecPredicateInput::Source],
    }
}

#[test]
fn printed_indrik_binds_its_target_before_the_optional_fight() {
    use super::CompilePath;
    let source = serde_json::from_str(
        include_str!("../../../../fixtures/cards/sets/GRN/candidates.jsonl")
            .lines()
            .find(|row| row.contains("88aa032d-dc11-4cae-81f3-ce66353963e0"))
            .unwrap(),
    )
    .unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    assert!(node.abilities[0].trigger_optional);
    assert_eq!(node.abilities[0].spec.targets.len(), 1);
    assert!(applies(&node, ActionKind::Fight));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    assert!(
        catalog.abilities[0]
            .traits
            .contains(&crate::AbilityTrait::OptionalResolution)
    );
}

#[test]
fn announced_x_requires_the_spells_variable_cost() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut card = source("Sorcery", "You gain X life and draw X cards.");
    let unbound = compiler.audit_nodes(&card).unwrap();
    assert!(
        unbound
            .iter()
            .flat_map(|ability| &ability.refusals)
            .any(|r| r.form == "Expr::AnnouncedX")
    );
    card.mana_cost = Some("{X}{X}".into());
    let node = compiler.compile(&card, &ruleset).unwrap();
    let ability = &node.abilities[0];
    assert!(ability.display.is_some());
    assert_eq!(
        ability
            .program
            .parameters
            .iter()
            .filter(|r| r.value_type == vizier_rules::ValueType::Int)
            .count(),
        1
    );
}

#[test]
fn doubling_reads_the_same_axis_of_the_same_creature() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (kind, text, doubled) in [
        (
            "Instant",
            "Double the power of target creature until end of turn.",
            true,
        ),
        (
            "Creature",
            "{0}: Double this creature's power and toughness until end of turn.",
            true,
        ),
        (
            "Creature",
            "{T}: Target creature gets +X/+X until end of turn, where X is this creature's power.",
            false,
        ),
        (
            "Instant",
            "Target creature gets +2/+2 until end of turn.",
            false,
        ),
    ] {
        let card = source(kind, text);
        let readings = compiler.audit_nodes(&card).unwrap();
        let node = readings[0]
            .lowered
            .as_ref()
            .unwrap_or_else(|| panic!("{text} {readings:?}"));
        assert_eq!(node.keyword_actions().contains("Double"), doubled, "{text}");
    }
}

/// The captured modifiers are the operands of the continuous contribution.
fn captured_value(program: &vizier_rules::Program, tag: u16) -> vizier_rules::Register {
    let values = program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::Capture { capture_tag, value } = operation
                && *capture_tag == tag
            {
                Some(*value)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let [value] = values.as_slice() else {
        panic!("expected one capture for tag {tag}: {program:?}");
    };
    *value
}

#[test]
fn printed_double_power_captures_the_signed_read() {
    use vizier_rules::{ContributionKind, QueryKind};

    let card_source: crate::CardSource = serde_json::from_str(
        include_str!("../../../../fixtures/cards/sets/M21/candidates.jsonl")
            .lines()
            .find(|row| row.contains("4eaa100c-f1ef-4a2b-9370-5dad7f3a95f2"))
            .unwrap(),
    )
    .unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let readings = compiler.audit_nodes(&card_source).unwrap();
    let node = readings[0].lowered.as_ref().unwrap();
    assert!(node.keyword_actions().contains("Double"));
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&card_source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    let program = &ability.program;
    let affected = captured_value(program, 0);
    let power = captured_value(program, 1);
    let toughness = captured_value(program, 2);
    assert!(
        program.operations.iter().any(|op| matches!(op,
            Operation::Query { kind: QueryKind::TargetPower, out, inputs }
                if *out == power && inputs.as_slice() == [affected]
        )),
        "negative power must be captured as read: {program:?}"
    );
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ConstInt { out, value: 0 } if *out == toughness
    )));
    assert!(
        !program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::CheckedSubtractFloorZero { .. })),
        "a negative power must not be clamped: {program:?}"
    );
    assert!(
        ability
            .continuous_programs
            .iter()
            .any(|p| p.operations.iter().any(|op| matches!(
                op,
                Operation::EmitContribution {
                    kind: ContributionKind::ModifyPowerToughness,
                    ..
                }
            )))
    );
}

#[test]
fn calculated_power_bonus_is_not_a_double_keyword_action() {
    let text = "Target creature gets +X/+0 until end of turn, where X is its power.";
    let card = source("Instant", text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let readings = compiler.audit_nodes(&card).unwrap();
    let node = readings[0]
        .lowered
        .as_ref()
        .unwrap_or_else(|| panic!("{text}: {readings:?}"));
    assert!(!node.keyword_actions().contains("Double"), "{text}");
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let lowered_card = result.unwrap();
    let program = &lowered_card.abilities[0].program;
    let affected = captured_value(program, 0);
    let raw_power = program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::Query {
                kind: vizier_rules::QueryKind::TargetPower,
                inputs,
                out,
            } = op
                && inputs.as_slice() == [affected]
            {
                Some(*out)
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("the bonus must read the affected creature: {program:?}"));
    let power = captured_value(program, 1);
    assert!(
        program.operations.iter().any(|op| matches!(op,
            Operation::CheckedSubtractFloorZero { out, left, right }
                if *out == power && *left == raw_power && program.operations.iter().any(|constant|
                    matches!(constant, Operation::ConstInt { out, value: 0 } if out == right))
        )),
        "the calculated bonus must use that read: {program:?}"
    );
    let toughness = captured_value(program, 2);
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ConstInt { out, value: 0 } if *out == toughness
    )));
}

#[test]
fn double_power_and_toughness_reads_both_before_creating_the_effect() {
    use vizier_rules::QueryKind;

    let text = "{0}: Double this creature's power and toughness until end of turn.";
    let card = source("Creature", text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let readings = compiler.audit_nodes(&card).unwrap();
    let node = readings[0].lowered.as_ref().unwrap();
    assert!(node.keyword_actions().contains("Double"));
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let lowered_card = result.unwrap();
    let program = &lowered_card.abilities[0].program;
    let power = captured_value(program, 1);
    let toughness = captured_value(program, 2);
    let read = |kinds: &[QueryKind], value| {
        program
            .operations
            .iter()
            .enumerate()
            .find_map(|(index, op)| {
                if let Operation::Query { kind, out, inputs } = op
                    && kinds.contains(kind)
                    && *out == value
                {
                    Some((index, inputs.clone()))
                } else {
                    None
                }
            })
            .unwrap_or_else(|| panic!("missing signed read: {program:?}"))
    };
    let (power_at, power_subject) = read(&[QueryKind::ObjectPower, QueryKind::TargetPower], power);
    let (toughness_at, toughness_subject) = read(
        &[QueryKind::ObjectToughness, QueryKind::TargetToughness],
        toughness,
    );
    assert_eq!(
        power_subject, toughness_subject,
        "both reads use the same creature"
    );
    assert_ne!(power, toughness);
    let create = program
        .operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    ..
                }
            )
        })
        .expect("continuous effect creation");
    assert!(
        power_at < create && toughness_at < create,
        "both values are read before the change: {program:?}"
    );
    assert!(
        !program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::CheckedSubtractFloorZero { .. })),
        "both captured values retain their signs: {program:?}"
    );
}

#[test]
fn printed_counter_filtered_draw_keeps_named_quantity_predicate() {
    use vizier_rules::{CounterKind, IntegerComparison, ObjectPredicate, Operation};
    let source = serde_json::from_str(
        include_str!("../../../../fixtures/cards/sets/KLD/candidates.jsonl")
            .lines()
            .find(|line| line.contains("d7f49243-a96e-499f-b2d7-8e9842432420"))
            .unwrap(),
    )
    .unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    let card = result.unwrap();
    let mut found = false;
    for operation in &card.abilities[0].program.operations {
        if let Operation::SelectMatching { predicate, .. } = operation {
            predicate.visit(&mut |part| {
                if *part
                    == (ObjectPredicate::CounterCount {
                        kind: Some(CounterKind::PlusOnePlusOne),
                        comparison: IntegerComparison::GreaterThan,
                        value: 0,
                    })
                {
                    found = true;
                }
            });
        }
    }
    assert!(found, "draw must count objects with the specified counter");
}

#[test]
fn target_player_or_controller_reads_the_recipient_before_damage() {
    use super::CompilePath;
    use vizier_rules::{ProposalKind, QueryKind, ValueType};
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = source(
        "Artifact",
        "{1}, {T}: This artifact deals 1 damage to any target. That permanent's controller or that player creates a 1/1 green Squirrel creature token.",
    );
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let compiled = result.unwrap();
    let ability = &compiled.abilities[0];
    let ops = &ability.program.operations;
    let query = ops.iter().position(|op| matches!(
        op, Operation::Query {kind: QueryKind::TargetController, out, inputs}
        if out.value_type == ValueType::Player && matches!(inputs.as_slice(), [target] if target.value_type == ValueType::Target)
    )).unwrap();
    let damage = ops
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    ..
                }
            )
        })
        .unwrap();
    assert!(query < damage);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn active_player_is_a_turn_query_independent_of_the_controller() {
    use super::{bindings::Scope, context::Lowering, players::lower_player};
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ProgramKind, QueryKind, ValueType};
    let mut scope = Scope::default();
    let controller = scope.controller();
    let active =
        lower_player(&mut Lowering::default(), &mut scope, &ir::PlayerRef::Active).unwrap();
    assert_ne!(controller, active);
    assert_eq!(active.value_type, ValueType::Player);
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert_eq!(program.parameters, [controller]);
    assert!(matches!(program.operations.as_slice(), [
        Operation::Query { out, kind: QueryKind::ActivePlayer, inputs }, Operation::Return
    ] if *out == active && inputs.is_empty()));
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
}

#[test]
fn player_target_set_requires_one_announced_player() {
    use super::{bindings::Scope, context::Lowering, players::lower_single_player};
    use oracle_ir_grammar::model::ir;
    use vizier_rules::ValueType;
    let mut scope = Scope::default();
    let set = ir::PlayerSet::Targets(ir::TargetSlot(0));
    let read = |scope: &mut Scope| lower_single_player(&mut Lowering::default(), scope, &set);
    assert!(read(&mut scope).is_err());
    let player = scope.emitter.parameter(ValueType::Player);
    scope.bindings.bind_target(0, 0, player, false);
    assert_eq!(read(&mut scope).unwrap(), player);
    let second = scope.emitter.parameter(ValueType::Player);
    scope.bindings.bind_target(0, 1, second, false);
    assert!(read(&mut scope).is_err());
    let mut object_scope = Scope::default();
    let target = object_scope.emitter.parameter(ValueType::Target);
    object_scope.bindings.bind_target(0, 0, target, true);
    assert!(read(&mut object_scope).is_err());
}

#[test]
fn player_union_visits_the_second_member_only_if_the_first_did_not_match() {
    use super::tests::audit;
    use vizier_rules::{ProposalKind, QueryKind, SelectorKind};
    let rows = audit("Sorcery", "You and target opponent each draw three cards.");
    let Some(super::NodeAbility::Spell(spell)) = &rows[0].lowered else {
        panic!("{:?}", rows[0].refusals)
    };
    let ops = &spell.program.operations;
    let Some(Operation::ForEach {
        collection,
        item,
        operations,
        ..
    }) = ops
        .iter()
        .find(|op| matches!(op, Operation::ForEach { .. }))
    else {
        panic!("{ops:?}")
    };
    assert!(ops.iter().any(|op| matches!(op, Operation::Select {
        selector: SelectorKind::PlayersInTurnOrder, out, ..
    } if out == collection)));
    let [
        Operation::Query {
            kind: QueryKind::SamePlayer,
            inputs: left,
            out: first,
        },
        Operation::If {
            condition,
            then_operations: effect,
            else_operations: rest,
        },
    ] = operations.as_slice()
    else {
        panic!("{operations:?}")
    };
    assert_eq!(first, condition);
    assert_eq!(left[1], *item);
    let [
        Operation::Query {
            kind: QueryKind::SamePlayer,
            inputs: right,
            out: second,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
    ] = rest.as_slice()
    else {
        panic!("{rest:?}")
    };
    assert_eq!(second, condition);
    assert_eq!(right[1], *item);
    assert_ne!(left[0], right[0]);
    assert_eq!(then_operations, effect);
    assert!(else_operations.is_empty());
    assert!(
        matches!(effect.as_slice(),[Operation::ProposeEvent {kind:ProposalKind::Draw, inputs}] if inputs[0]==*item)
    );
}

#[test]
fn player_union_refuses_to_truncate_groups_or_unbound_members() {
    use super::{bindings::Scope, context::Lowering, players::visited_players};
    use oracle_ir_grammar::model::ir;
    for group in [
        vec![
            ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            ir::PlayerSet::All,
        ],
        vec![
            ir::PlayerSet::Targets(ir::TargetSlot(3)),
            ir::PlayerSet::Targets(ir::TargetSlot(4)),
        ],
        vec![ir::PlayerSet::One(ir::PlayerRef::AbilityController); 3],
    ] {
        assert!(
            visited_players(
                &mut Lowering::default(),
                &mut Scope::default(),
                &ir::PlayerSet::Union(group)
            )
            .is_err()
        );
    }
}

#[test]
fn each_other_player_excludes_only_the_named_player() {
    use super::tests::audit;
    use vizier_rules::QueryKind;
    let rows = audit(
        "Instant",
        "You draw two cards, then each other player draws a card.",
    );
    let Some(super::NodeAbility::Spell(spell)) = &rows[0].lowered else {
        panic!("{:?}", rows[0].refusals)
    };
    assert!(spell.program.operations.iter().any(|op| matches!(op,
        Operation::ForEach { operations, .. } if matches!(operations.as_slice(),
            [Operation::Query {kind:QueryKind::SamePlayer, out,..}, Operation::If {condition, then_operations, else_operations}]
            if out==condition && then_operations.is_empty() && !else_operations.is_empty()))));
}

#[test]
fn damage_trigger_uses_both_damaged_player_and_amount() {
    use super::tests::audit;
    use vizier_rules::ValueType;
    let rows = audit(
        "Creature — Spirit",
        "Whenever this creature deals combat damage to a player, you and that player each draw that many cards.",
    );
    let Some(super::NodeAbility::Triggered(trigger)) = &rows[0].lowered else {
        panic!("{:?}", rows[0].refusals)
    };
    let recipient = trigger.body.event_player.unwrap();
    let program = &trigger.body.program;
    let controller = vizier_content_magic::trigger_controller_parameter(program).unwrap();
    assert_ne!(controller, recipient);
    let remaining = program
        .parameters
        .iter()
        .filter(|p| **p != controller && **p != recipient)
        .collect::<Vec<_>>();
    assert!(matches!(remaining.as_slice(), [amount] if amount.value_type == ValueType::Int));
}

#[test]
fn other_opponents_test_both_memberships_in_one_damage_batch() {
    use super::tests::audit;
    use vizier_rules::{ProposalKind, QueryKind};
    let rows = audit(
        "Creature — Hydra",
        "Whenever this creature deals combat damage to an opponent, it deals that much damage to each other opponent.",
    );
    let Some(super::NodeAbility::Triggered(trigger)) = &rows[0].lowered else {
        panic!("{:?}", rows[0].refusals)
    };
    let program = &trigger.body.program;
    let Some(Operation::Simultaneous { operations, .. }) = program
        .operations
        .iter()
        .find(|op| matches!(op, Operation::Simultaneous { .. }))
    else {
        panic!("{program:?}")
    };
    let [
        Operation::ForEach {
            item, operations, ..
        },
    ] = operations.as_slice()
    else {
        panic!("{operations:?}")
    };
    let mut branch = operations.as_slice();
    let mut seen = Vec::new();
    while let [
        Operation::Query { kind, inputs, out },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
    ] = branch
    {
        assert_eq!(out, condition);
        assert_eq!(inputs[1], *item);
        if *kind == QueryKind::SamePlayer {
            assert_eq!(Some(inputs[0]), trigger.body.event_player);
            assert!(then_operations.is_empty());
            branch = else_operations;
        } else {
            assert_eq!(*kind, QueryKind::PlayersAreOpponents);
            assert_eq!(
                Some(inputs[0]),
                vizier_content_magic::trigger_controller_parameter(program)
            );
            assert!(else_operations.is_empty());
            branch = then_operations;
        }
        seen.push(*kind);
    }
    assert_eq!(seen.len(), 2);
    assert_ne!(seen[0], seen[1]);
    assert!(matches!(
        branch.last(),
        Some(Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            ..
        })
    ));
}

#[test]
fn a_permanent_gift_binds_the_recipient_only_inside_the_delivery() {
    use super::{bindings::Scope, context::Lowering, players::lower_player, tests::audit};
    use oracle_ir_grammar::model::ir;
    use vizier_rules::ProposalKind;
    let rows = audit("Creature — Raccoon Archer", "Gift a card");
    let Some(super::NodeAbility::Group(group)) = &rows[0].lowered else {
        panic!("{:?}", rows[0].refusals)
    };
    assert!(matches!(
        group.declaration,
        Some(super::NodeDeclaration::Gift(
            vizier_content_magic::GiftKind::Card
        ))
    ));
    let super::NodeAbility::Triggered(trigger) = &group.parts[0].ability else {
        panic!("entry gift")
    };
    assert_eq!(
        trigger.trigger.captures.as_deref(),
        Some([crate::TriggerCapture::GiftRecipient].as_slice())
    );
    assert_eq!(
        trigger.trigger.spec.intervening_condition,
        Some(crate::TriggerConditionSpec::SourceGiftPromised)
    );
    let program = &trigger.body.program;
    assert!(matches!(program.operations.as_slice(), [
        Operation::ConstInt {out, value:1},
        Operation::ProposeEvent{kind:ProposalKind::Draw, inputs},
        Operation::ApplyAction{kind:ActionKind::RecordGivenGift, ..},
        Operation::Return
    ] if inputs == &[program.parameters[0],*out]));
    assert!(
        lower_player(
            &mut Lowering::default(),
            &mut Scope::default(),
            &ir::PlayerRef::GiftedPlayer
        )
        .is_err()
    );
}

#[test]
fn permanent_gift_uses_one_printed_declaration_and_a_verified_entry_program() {
    use super::CompilePath;
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut card = source(
        "Creature — Raccoon Archer",
        "Gift a card (You may promise an opponent a gift as you cast this spell. If you do, when it enters, they draw a card.)\nReach\nWhen this creature enters, if the gift was promised, destroy target artifact or enchantment an opponent controls.",
    );
    card.keywords = vec!["Reach".to_owned(), "Gift".to_owned()];
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let compiled = result.unwrap();
    assert_eq!(
        compiled.card.faces[0].gift,
        Some(vizier_content_magic::GiftKind::Card)
    );
    assert!(!compiled.card.keywords.iter().any(|k| k == "Gift"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn bound_value_reuses_one_register_in_group_and_outer_instructions() {
    use super::{bindings::Scope, body, context::Lowering};
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ProgramKind, ProposalKind};

    let effect = |id, operation| ir::Instruction::Effect {
        result: ir::ResultId(id),
        operation,
    };
    let bind = |value| {
        effect(
            7,
            ir::Operation::BindValue {
                value: ir::Expr::Constant(value),
            },
        )
    };
    let draw = |id| {
        effect(
            8,
            ir::Operation::Draw {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::BoundValue(ir::ResultId(id)),
            },
        )
    };
    let gain = effect(
        9,
        ir::Operation::GainLife {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::BoundValue(ir::ResultId(7)),
        },
    );
    let lower = |instructions| {
        let mut scope = Scope::default();
        body::lower_program(
            &mut Lowering::default(),
            &mut scope,
            &ir::Program { instructions },
        )?;
        assert!(scope.bound_numbers.is_empty());
        Ok::<_, super::context::Refused>(scope.emitter.finish(ProgramKind::Resolution))
    };
    let group = ir::Instruction::Group(ir::Program {
        instructions: vec![bind(3), draw(7)],
    });
    let result = lower(vec![group, gain]).unwrap();
    assert!(
        matches!(result.operations.as_slice(), [
        Operation::ConstInt { out, value: 3 },
        Operation::ProposeEvent { kind: ProposalKind::Draw, inputs: draw },
        Operation::ProposeEvent { kind: ProposalKind::LifeChange, inputs: life },
        Operation::Return,
    ] if draw[1] == *out && life[1] == *out),
        "{result:?}"
    );
    let signed = lower(vec![bind(-1), draw(7)]).unwrap();
    assert!(
        signed
            .operations
            .iter()
            .any(|op| matches!(op, Operation::CheckedSubtractFloorZero { .. }))
    );
    assert!(lower(vec![bind(3), draw(9)]).is_err());
    assert!(lower(vec![draw(7), bind(3)]).is_err());
    assert!(lower(vec![bind(3), bind(1), draw(7)]).is_err());
}

#[test]
fn distinct_counts_preserve_the_complete_battlefield_filter() {
    use super::{bindings::Scope, context::Lowering, values};
    use ir::{DistinctProperty as Property, ObjectFilter as Filter};
    use oracle_ir_grammar::model::{ir, mtg_types::CardType};
    use vizier_rules::{ProgramKind, QueryKind};

    let lower = |property, filter| {
        let mut scope = Scope::default();
        let expr = ir::Expr::CountDistinct {
            objects: Box::new(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter,
            }),
            property,
        };
        values::lower_int(&mut Lowering::default(), &mut scope, &expr)?;
        Ok::<_, super::context::Refused>(scope.emitter.finish(ProgramKind::Resolution))
    };
    let controller = Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::Active));
    let creature = Filter::CardType(CardType::Creature);
    let land = Filter::CardType(CardType::Land);
    for (property, filter, expected) in [
        (
            Property::BasicLandTypes,
            Filter::AllOf(vec![land.clone(), controller.clone()]),
            QueryKind::ControlledBasicLandTypeCount,
        ),
        (
            Property::Powers,
            Filter::AllOf(vec![controller.clone(), creature.clone()]),
            QueryKind::ControlledCreatureDistinctPowerCount,
        ),
    ] {
        let result = lower(property, filter).unwrap();
        assert!(matches!(result.operations.as_slice(), [
            Operation::Query {kind: QueryKind::ActivePlayer, out:player, ..},
            Operation::Query {kind, inputs, ..},
            Operation::Return,
        ] if *kind == expected && inputs.as_slice()==[*player]));
    }
    // Colors are one quality of the distinct reduction, over any selection.
    for filter in [
        controller.clone(),
        Filter::AllOf(vec![controller.clone(), creature.clone()]),
    ] {
        let result = lower(Property::Colors, filter).unwrap();
        assert!(
            result.operations.iter().any(|operation| matches!(
                operation,
                Operation::AggregateObjects {
                    measure: vizier_rules::ObjectMeasure::Quality(
                        vizier_rules::ObjectQuality::Color
                    ),
                    reduction: vizier_rules::ObjectReduction::CountDistinct,
                    ..
                }
            )),
            "{result:?}"
        );
    }
    for filter in [
        controller.clone(),
        creature.clone(),
        Filter::AnyOf(vec![controller.clone(), creature.clone()]),
        Filter::AllOf(vec![controller.clone(), land]),
        Filter::AllOf(vec![controller, creature, Filter::Tapped]),
    ] {
        assert!(lower(Property::Powers, filter).is_err());
    }
}

#[test]
fn counters_removed_reads_only_the_named_dominating_receipt() {
    use super::{bindings::Scope, body, context::Lowering};
    use oracle_ir::counter::{CounterKind, CounterName};
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ProgramKind, ProposalKind, ValueType};
    let remove = ir::Instruction::Effect {
        result: ir::ResultId(7),
        operation: ir::Operation::RemoveCounters {
            removals: vec![ir::CounterRemoval {
                player: ir::PlayerRef::AbilityController,
                recipients: ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0,
                })),
                kind: Some(CounterKind::Named(CounterName::PoisonCounter)),
                amount: ir::CounterAmount::All,
                selection: None,
            }],
        },
    };
    let draw = |id, read| ir::Instruction::Effect {
        result: ir::ResultId(id),
        operation: ir::Operation::Draw {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::CountersRemoved(ir::ResultId(read)),
        },
    };
    let lower = |instructions, count| {
        let mut scope = Scope::default();
        for i in 0..count {
            let player = scope.emitter.parameter(ValueType::Player);
            scope.bindings.bind_target(0, i, player, false);
        }
        body::lower_program(
            &mut Lowering::default(),
            &mut scope,
            &ir::Program { instructions },
        )?;
        assert!(scope.removal.is_none());
        Ok::<_, super::context::Refused>(scope.emitter.finish(ProgramKind::Resolution))
    };
    let ordinary = lower(vec![remove.clone()], 1).unwrap();
    assert!(ordinary.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            ..
        }
    )));
    let program = lower(vec![remove.clone(), draw(8, 7), draw(9, 7)], 1).unwrap();
    let receipt = program
        .operations
        .iter()
        .find_map(|op| {
            let Operation::ProposeEventWithResult {
                kind: ProposalKind::CounterChange,
                out,
                inputs,
            } = op
            else {
                return None;
            };
            assert_eq!(out.value_type, ValueType::Int);
            assert_eq!(inputs[0].value_type, ValueType::Target);
            assert_ne!(*out, inputs[2]);
            Some(*out)
        })
        .unwrap();
    assert_eq!(
        program
            .operations
            .iter()
            .filter(|op| matches!(op,
        Operation::ProposeEvent { kind:ProposalKind::Draw, inputs } if inputs[1]==receipt))
            .count(),
        2,
        "{program:?}"
    );
    // A second announced player does not change which removal is read: the
    // draw takes the number of the removal from the first target.
    let two = lower(vec![remove.clone(), draw(8, 7)], 2).unwrap();
    let removed = two
        .operations
        .iter()
        .find_map(|op| {
            let Operation::ProposeEventWithResult {
                kind: ProposalKind::CounterChange,
                out,
                ..
            } = op
            else {
                return None;
            };
            Some(*out)
        })
        .expect("counter receipt");
    assert!(two.operations.iter().any(|op| matches!(op,
        Operation::ProposeEvent { kind:ProposalKind::Draw, inputs } if inputs[1]==removed)));
    assert!(lower(vec![remove.clone(), draw(8, 5)], 1).is_err());
    assert!(lower(vec![remove.clone(), draw(7, 7)], 1).is_err());
    assert!(lower(vec![draw(8, 7), remove.clone()], 1).is_err());
    let group = ir::Instruction::Group(ir::Program {
        instructions: vec![remove],
    });
    assert!(lower(vec![group, draw(8, 7)], 1).is_err());
}

#[test]
fn cast_x_reads_the_entry_parameter_where_the_entry_program_binds_one() {
    use super::{bindings::Scope, context::Lowering, values::lower_int};
    use oracle_ir_grammar::model::ir::{Expr, ObjectRef};
    let mut lowering = Lowering::default();
    let x = Expr::CastX(ObjectRef::Source);
    let mut entry = Scope {
        source_entry: true,
        ..Scope::default()
    };
    let amount = entry.emitter.parameter(vizier_rules::ValueType::Int);
    entry.source_cast_x = Some(amount);
    assert!(
        lower_int(
            &mut lowering,
            &mut entry,
            &Expr::CastX(ObjectRef::EventSubject)
        )
        .is_err()
    );
    assert_eq!(lower_int(&mut lowering, &mut entry, &x).unwrap(), amount);
    assert_eq!(lower_int(&mut lowering, &mut entry, &x).unwrap(), amount);
}

#[test]
fn printed_power_pump_is_not_a_double_keyword_action() {
    let card: crate::CardSource = serde_json::from_str(
        crate::published_test_sources::supported_source()
            .lines()
            .find(|line| line.contains("8b67d192-9a05-4a47-82ae-5fc4b7834d88"))
            .expect("printed Berserk"),
    )
    .expect("card source");
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    compiler
        .compile(&card, &ruleset)
        .expect("printed Berserk compiles");
    let readings = compiler.audit_nodes(&card).unwrap();
    assert!(!readings.is_empty());
    for reading in &readings {
        let node = reading.lowered.as_ref().expect("Berserk ability");
        assert!(!node.keyword_actions().contains("Double"));
    }

    let double = source(
        "Instant",
        "Double the power of target creature until end of turn.",
    );
    let readings = compiler.audit_nodes(&double).unwrap();
    let node = readings[0].lowered.as_ref().expect("true doubling lowers");
    assert!(node.keyword_actions().contains("Double"));
}
