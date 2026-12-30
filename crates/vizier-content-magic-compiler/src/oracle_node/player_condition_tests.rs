//! Continuous player-state conditions update as their inputs change (rule 604.1).
use super::CompilePath;

#[test]
fn blessing_spell_guard_reads_live_controller_state() {
    use vizier_rules::{Capability, Operation, QueryKind};

    let source = super::tests::probe_source(
        "Sorcery",
        "Draw two cards. If you have the city's blessing, draw three cards instead.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(!card.card.keywords.iter().any(|keyword| keyword == "Ascend"));
    let ability = &card.abilities[0];
    assert!(ability.display.is_some());
    assert!(
        ability
            .program
            .required_capabilities
            .contains(&Capability::StateQuery)
    );
    assert!(matches!(ability.program.operations.as_slice(), [
        Operation::Query { out, kind: QueryKind::PlayerHasCitysBlessing, inputs },
        Operation::If { condition, then_operations, else_operations },
        Operation::Return,
    ] if out == condition && inputs.len() == 1 && !then_operations.is_empty() && !else_operations.is_empty()));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn ascend_requires_the_controller_at_unconditional_spell_entry() {
    use super::bindings::{Extent, Resolution, Scope};
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{Operation, ValueType};

    let spell = || Scope {
        resolution: Resolution::Spell,
        extent: Extent::Step,
        ..Scope::default()
    };
    let lower = |scope: &mut Scope, actor| {
        let operation = ir::Operation::Keyword {
            actor,
            action: ir::KeywordAction::Ascend,
        };
        super::operation::lower_operation(&mut Lowering::default(), scope, &operation)
    };
    let controller = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let mut scope = spell();
    lower(&mut scope, controller.clone()).unwrap();
    assert_eq!(scope.resolution_keyword.unwrap().name, "Ascend");
    assert!(scope.emitter.program_is_empty());
    assert!(lower(&mut scope, controller.clone()).is_err());
    assert!(lower(&mut spell(), ir::PlayerSet::All).is_err());

    let mut prior = spell();
    prior.emitter.constant(2);
    let mut targeted = spell();
    let target = targeted.emitter.target(ValueType::Target);
    targeted.bindings.bind_target(0, 0, target, false);
    targeted.emitter.push(Operation::ValidateTarget {
        target,
        target_spec: 1,
    });
    targeted.emitter.begin_body();
    lower(&mut targeted, controller.clone()).unwrap();
    assert_eq!(targeted.resolution_keyword.unwrap().name, "Ascend");
    for mut scope in vec![
        Scope {
            resolution: Resolution::Other,
            ..spell()
        },
        Scope {
            resolution: Resolution::Triggered,
            ..spell()
        },
        Scope {
            resolution: Resolution::Activated,
            ..spell()
        },
        Scope {
            extent: Extent::Branch,
            ..spell()
        },
        Scope {
            optional_resolution: true,
            ..spell()
        },
    ]
    .into_iter()
    .chain([prior])
    {
        assert!(lower(&mut scope, controller.clone()).is_err());
        assert!(scope.resolution_keyword.is_none());
    }
}

#[test]
fn targeted_ascend_compiles_through_node_and_keeps_the_target() {
    use vizier_rules::Operation;

    let text = "Ascend\nTarget creature gets +1/+1 until end of turn.";
    let source = super::tests::probe_source("Instant", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let [ability] = card.abilities.as_slice() else {
        panic!("one spell ability");
    };
    assert_eq!(ability.spec.targets.len(), 1);
    assert!(matches!(
        ability.program.operations.first(),
        Some(Operation::ValidateTarget { .. })
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).unwrap(), text);
}

/// A frame other than spell entry reads the blessing as a player fact, which
/// every resolving evaluator answers. It does not read it after an effect.
#[test]
fn blessing_condition_reads_the_player_fact_outside_spell_entry() {
    use super::bindings::{Resolution, Scope};
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;

    let condition = ir::Condition::PlayerState {
        player: ir::PlayerRef::AbilityController,
        state: ir::PlayerState::CitysBlessing,
    };
    for resolution in [
        Resolution::Other,
        Resolution::Triggered,
        Resolution::Activated,
    ] {
        let mut scope = Scope {
            resolution,
            ..Scope::default()
        };
        assert!(
            super::flow::lower_condition(&mut Lowering::default(), &mut scope, &condition).is_ok()
        );
    }
}

#[test]
fn node_static_comparisons_keep_their_exact_conditions() {
    for (text, expected) in [
        (
            "As long as you have 5 or less life, this creature gets +2/+2.",
            crate::EffectCondition::SourceControllerLifeAtMost(5),
        ),
        (
            "As long as you have 6 or more life, this creature gets +3/+3.",
            crate::EffectCondition::Not(Box::new(
                crate::EffectCondition::SourceControllerLifeAtMost(5),
            )),
        ),
        (
            "This creature gets +2/+2 as long as you have no cards in hand.",
            crate::EffectCondition::SourceControllerHandEmpty,
        ),
        (
            "This creature gets +1/+2 as long as you have one or fewer cards in hand.",
            crate::EffectCondition::Not(Box::new(
                crate::EffectCondition::SourceControllerHandSizeAtLeast(2),
            )),
        ),
        (
            "As long as you have two or more cards in hand, this creature gets +3/+3.",
            crate::EffectCondition::SourceControllerHandSizeAtLeast(2),
        ),
        (
            "This creature gets +2/+0 as long as you've drawn two or more cards this turn.",
            crate::EffectCondition::SourceControllerCardsDrawnThisTurnAtLeast(2),
        ),
        (
            "Infusion — This creature gets +2/+0 as long as you gained life this turn.",
            crate::EffectCondition::SourceControllerGainedLifeThisTurn,
        ),
        (
            "As long as this creature is equipped, it gets +1/+1 and has flying.",
            crate::EffectCondition::SourceEquipped,
        ),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000f891", "name":"Condition Probe",
            "layout":"normal", "mana_cost":"{1}", "type_line":"Creature — Human",
            "power":"2", "toughness":"2", "oracle_text":text,
        }))
        .unwrap();
        let ruleset = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, CompilePath::Node, "{text}");
        let node = result.unwrap();
        assert_eq!(
            node.abilities[0].static_condition.as_ref(),
            Some(&expected),
            "{text}"
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn life_gain_history_condition_builds_a_valid_catalog() {
    let card: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f896", "name":"Infusion Probe",
        "layout":"normal", "mana_cost":"{1}", "type_line":"Creature — Human",
        "power":"2", "toughness":"2", "keywords":["Infusion"],
        "oracle_text":"Infusion — This creature gets +2/+0 as long as you gained life this turn.",
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, node) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node);
    let node = node.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn own_main_phase_reads_only_the_spell_being_resolved() {
    use super::bindings::{Resolution, Scope};
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{Operation, QueryKind};

    for resolution in [
        Resolution::Other,
        Resolution::Triggered,
        Resolution::Activated,
    ] {
        let mut scope = Scope {
            resolution,
            ..Scope::default()
        };
        let condition = ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::State(ir::ObjectState::CastDuringOwnMainPhase),
        };
        assert!(
            super::flow::lower_condition(&mut Lowering::default(), &mut scope, &condition).is_err()
        );
    }

    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f892", "name":"Cast History",
        "layout":"normal", "mana_cost":"{2}{W}{U}", "type_line":"Instant",
        "oracle_text":"Draw two cards.\nAddendum — If you cast this spell during your main phase, you gain 2 life.",
        "keywords":["Addendum"]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let card = result.unwrap();
    let operations = &card.abilities[0].program.operations;
    assert!(
        operations.windows(2).any(|pair| matches!(pair, [
        Operation::Query { out, kind: QueryKind::SpellCastDuringOwnMainPhase, inputs },
        Operation::If { condition, .. }
    ] if inputs.is_empty() && out == condition)),
        "{operations:?}"
    );
}

#[test]
fn permanent_condition_tests_its_own_validated_target_before_effects() {
    use super::bindings::Scope;
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ObjectPredicate, Operation, ProgramKind, QueryKind, ValueType};

    let condition = ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        },
        filter: ir::ObjectFilter::Tapped,
    };
    let read = |scope: &mut Scope| {
        super::flow::lower_condition(&mut Lowering::default(), scope, &condition)
    };
    let bound = |permanent| {
        let mut scope = Scope::default();
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, permanent);
        scope
    };
    assert!(read(&mut Scope::default()).is_err());
    assert!(read(&mut bound(false)).is_err());
    let mut multiple = bound(true);
    let other = multiple.emitter.target(ValueType::Target);
    multiple.bindings.bind_target(1, 0, other, true);
    read(&mut multiple).unwrap();

    let mut scope = bound(true);
    let holds = read(&mut scope).unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(
        matches!(program.operations.as_slice(), [
        Operation::Query { kind: QueryKind::TargetObject, out: bound, .. },
        Operation::AsObjectSet { out: set, input },
        Operation::SelectMatching { out: matched, objects, predicate: ObjectPredicate::Tapped, maximum: 1, .. },
        Operation::Query { kind: QueryKind::ObjectInSet, inputs, out },
        Operation::Return,
    ] if input == bound && objects == set && inputs.as_slice() == [*bound,*matched] && *out == holds),
        "{program:?}"
    );
}

#[test]
fn a_computed_property_bound_tests_the_resolving_target_only() {
    use super::bindings::{Resolution, Scope};
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{IntegerComparison, Operation, ProgramKind, QueryKind, ValueType};

    let filter = ir::ObjectFilter::Property {
        property: ir::Property::ManaValue,
        test: ir::NumberTest::compare(
            ir::Comparison::LessOrEqual,
            ir::Expr::ManaSpent {
                object: ir::ObjectRef::Source,
                filter: ir::SpentManaFilter {
                    colors: None,
                    snow: false,
                },
                aggregation: ir::SpentManaAggregation::DistinctColors,
            },
        ),
    };
    let condition = |slot| ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Target {
            slot: ir::TargetSlot(slot),
            index: 0,
        },
        filter: filter.clone(),
    };
    let bound = || {
        let mut scope = Scope {
            resolution: Resolution::Spell,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, true);
        (scope, target)
    };
    let read = |scope: &mut Scope, slot| {
        super::flow::lower_condition(&mut Lowering::default(), scope, &condition(slot))
    };
    assert!(
        super::filter::lower_filter(&mut Lowering::default(), &mut bound().0, &filter).is_err()
    );
    assert!(read(&mut bound().0, 1).is_err());
    let (mut activation, _) = bound();
    activation.resolution = Resolution::Activated;
    read(&mut activation, 0).unwrap();
    let activation_program = activation.emitter.finish(ProgramKind::Resolution);
    assert!(
        activation_program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::Query { kind: QueryKind::ActivationManaColorsSpent, inputs, .. }
                    if inputs.is_empty()
            ))
    );

    // A second test of the target reads the bound through the shared predicate.
    let (mut again, _) = bound();
    read(&mut again, 0).unwrap();
    read(&mut again, 0).unwrap();
    let program = again.emitter.finish(ProgramKind::Resolution);
    assert!(
        program.operations.iter().any(|operation| matches!(
            operation,
            Operation::SelectMatching {
                predicate: vizier_rules::ObjectPredicate::CompareInput { .. },
                ..
            }
        )),
        "{program:?}"
    );

    let (mut scope, target) = bound();
    let result = read(&mut scope, 0).unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(
        matches!(program.operations.as_slice(), [
        Operation::Query { kind: QueryKind::TargetManaValue, out: mana_value, inputs },
        Operation::Query { kind: QueryKind::SpellManaColorsSpent, out: paid, .. },
        Operation::CompareInt { left, right, comparison: IntegerComparison::LessThanOrEqual, out },
        Operation::Return,
    ] if inputs.as_slice() == [target] && mana_value == left && paid == right && *out == result),
        "{program:?}"
    );
}

#[test]
fn turn_damage_totals_require_an_exact_measure_window_and_recipient() {
    use super::bindings::Scope;
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{Operation, ProgramKind, QueryKind};

    let damage = |players| ir::DamageEvent {
        source_kind: ir::ObjectKind::Any,
        sources: ir::ObjectFilter::Any,
        recipients: ir::DamageRecipients::Players(players),
        kind: ir::DamageKind::Any,
        grouping: ir::DamageGrouping::SourceRecipient,
        subject: ir::DamageSubject::Recipient,
    };
    let total = |event| ir::Expr::EventHistory {
        event: Box::new(ir::EventSpec::Damage(event)),
        measure: ir::HistoryMeasure::TotalAmount,
        window: ir::HistoryWindow::ThisTurn,
    };
    let lower = |scope: &mut Scope, expr: &ir::Expr| {
        super::values::lower_int(&mut Lowering::default(), scope, expr)
    };
    let one = ir::PlayerSet::One(ir::PlayerRef::Active);
    for (players, expected) in [
        (one.clone(), QueryKind::PlayerDamageThisTurn),
        (
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::Active),
            QueryKind::OpponentsDamageThisTurn,
        ),
    ] {
        let mut scope = Scope::default();
        let expr = total(damage(players));
        let result = lower(&mut scope, &expr).unwrap();
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert!(matches!(program.operations.as_slice(), [
            Operation::Query { kind: QueryKind::ActivePlayer, out: active, .. },
            Operation::Query { kind, inputs, out },
            Operation::Return,
        ] if inputs.as_slice() == [*active] && *out == result && *kind == expected));
    }
    // Life gain does not add to the recorded damage. A subsequent damage
    // proposal makes that register unsafe for another history read.
    let mut scope = Scope::default();
    let expr = total(damage(ir::PlayerSet::One(ir::PlayerRef::AbilityController)));
    let amount = lower(&mut scope, &expr).unwrap();
    let player = scope.controller();
    scope.emitter.push(Operation::ProposeEvent {
        kind: vizier_rules::ProposalKind::LifeChange,
        inputs: vec![player, amount],
    });
    assert_eq!(lower(&mut scope, &expr).unwrap(), amount);
    assert!(lower(&mut scope, &total(damage(one.clone()))).is_err());
    scope.emitter.push(Operation::ProposeEvent {
        kind: vizier_rules::ProposalKind::Damage,
        inputs: vec![player, amount],
    });
    assert!(lower(&mut scope, &expr).is_err());
    let mut other = total(damage(one.clone()));
    let ir::Expr::EventHistory { window, .. } = &mut other else {
        unreachable!()
    };
    *window = ir::HistoryWindow::LastTurn;
    assert!(lower(&mut Scope::default(), &other).is_err());
    let mut occurrences = total(damage(one.clone()));
    let ir::Expr::EventHistory { measure, .. } = &mut occurrences else {
        unreachable!()
    };
    *measure = ir::HistoryMeasure::Occurrences;
    // The number of times, and the combat damage, are facts of the player.
    let combat = total(ir::DamageEvent {
        kind: ir::DamageKind::Combat,
        ..damage(one.clone())
    });
    // The history of the turn holds the source of each damage.
    let permanents = total(ir::DamageEvent {
        source_kind: ir::ObjectKind::Permanent,
        ..damage(one.clone())
    });
    for expr in [occurrences, combat, permanents] {
        assert!(lower(&mut Scope::default(), &expr).is_ok(), "{expr:?}");
    }
    for expr in [
        total(damage(ir::PlayerSet::All)),
        total(ir::DamageEvent {
            kind: ir::DamageKind::Prevented,
            ..damage(one.clone())
        }),
        total(ir::DamageEvent {
            sources: ir::ObjectFilter::Tapped,
            ..damage(one)
        }),
    ] {
        assert!(lower(&mut Scope::default(), &expr).is_err(), "{expr:?}");
    }
}

#[test]
fn life_gain_totals_can_repeat_until_the_first_event() {
    use super::bindings::Scope;
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{Operation, ProgramKind, QueryKind};

    let total = ir::Expr::EventHistory {
        event: Box::new(ir::EventSpec::Player {
            event: ir::PlayerEvent::GainsLife,
            players: ir::PlayerSet::One(ir::PlayerRef::Active),
            objects: None,
        }),
        measure: ir::HistoryMeasure::TotalAmount,
        window: ir::HistoryWindow::ThisTurn,
    };
    let lower = |scope: &mut Scope, expr: &ir::Expr| {
        super::values::lower_int(&mut Lowering::default(), scope, expr)
    };
    let mut scope = Scope::default();
    let out = lower(&mut scope, &total).unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(matches!(program.operations.as_slice(), [
        Operation::Query { kind: QueryKind::ActivePlayer, out: active, .. },
        Operation::Query { kind: QueryKind::PlayerLifeGainedThisTurn, inputs, out: actual },
        Operation::Return,
    ] if inputs.as_slice() == [*active] && *actual == out));
    let mut scope = Scope::default();
    let player = scope.controller();
    let amount = lower(&mut scope, &total).unwrap();
    lower(&mut scope, &total).unwrap();
    scope.emitter.push(Operation::ProposeEvent {
        kind: vizier_rules::ProposalKind::LifeChange,
        inputs: vec![player, amount],
    });
    assert!(lower(&mut scope, &total).is_err());
    let mut wrong_window = total.clone();
    let ir::Expr::EventHistory { window, .. } = &mut wrong_window else {
        unreachable!()
    };
    *window = ir::HistoryWindow::LastTurn;
    assert!(lower(&mut Scope::default(), &wrong_window).is_err());
    let mut wrong_event = total.clone();
    let ir::Expr::EventHistory { event, .. } = &mut wrong_event else {
        unreachable!()
    };
    let ir::EventSpec::Player { players, .. } = event.as_mut() else {
        unreachable!()
    };
    *players = ir::PlayerSet::All;
    assert!(lower(&mut Scope::default(), &wrong_event).is_err());
}

#[test]
fn player_counts_require_exact_operands_before_effects() {
    use super::bindings::Scope;
    use super::context::Lowering;
    use ir::{
        EventZone::Graveyard, HistoryMeasure::Occurrences, HistoryWindow::ThisTurn,
        ObjectFilter::Any,
    };
    use oracle_ir_grammar::model::{ir, mtg_types::CardType};
    use vizier_rules::{Operation, ProposalKind};

    let controller = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let cast = |players, spells, measure, window| ir::Expr::EventHistory {
        event: Box::new(ir::EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            players,
            spells,
        }),
        measure,
        window,
    };
    let types = |players, zone, filter| ir::Expr::CountDistinct {
        objects: Box::new(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players { zone, players },
            kind: ir::ObjectKind::Card,
            filter,
        }),
        property: ir::DistinctProperty::CardTypes,
    };
    let lower = |scope: &mut Scope, expr: &ir::Expr| {
        super::values::lower_int(&mut Lowering::default(), scope, expr)
    };
    let creatures = || ir::ObjectFilter::CardType(CardType::Creature);
    for expr in [
        ir::Expr::PartySize(ir::PlayerRef::Active),
        cast(
            controller.clone(),
            Any,
            ir::HistoryMeasure::TotalAmount,
            ThisTurn,
        ),
        cast(
            controller.clone(),
            Any,
            Occurrences,
            ir::HistoryWindow::LastTurn,
        ),
        types(controller.clone(), ir::EventZone::Hand, Any),
    ] {
        assert!(lower(&mut Scope::default(), &expr).is_err(), "{expr:?}");
    }
    // The count of casts reads recorded facts of the named player, so it can
    // repeat for each player. A count of cards on the table reads the game
    // when it is asked, so it can follow a draw.
    for (expr, repeats, follows) in [
        (
            cast(controller.clone(), Any, Occurrences, ThisTurn),
            true,
            true,
        ),
        (types(controller.clone(), Graveyard, Any), false, true),
        (types(ir::PlayerSet::All, Graveyard, Any), false, true),
        (types(controller, Graveyard, creatures()), false, true),
        (
            ir::Expr::PartySize(ir::PlayerRef::AbilityController),
            false,
            false,
        ),
    ] {
        let mut scope = Scope::default();
        let player = scope.controller();
        scope.loop_player = Some((1, player));
        assert_eq!(lower(&mut scope, &expr).is_ok(), repeats, "{expr:?}");
        scope.loop_player = None;
        let amount = lower(&mut scope, &expr).unwrap();
        scope.emitter.push(Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: vec![player, amount],
        });
        assert_eq!(lower(&mut scope, &expr).is_ok(), follows, "{expr:?}");
    }
}

#[test]
fn a_spell_can_read_the_amount_of_life_gained_this_turn() {
    let text = "You gain life equal to the amount of life you gained this turn.";
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f897", "name":"Life Total Probe",
        "layout":"normal", "mana_cost":"{1}", "type_line":"Instant", "oracle_text":text,
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}

#[test]
fn nonhand_cast_history_and_observation_share_the_origin_filter() {
    use super::NodeAbility;
    use vizier_rules::{Operation, QueryKind};
    let spells = super::tests::audit(
        "Instant",
        "Draw a card for each spell you've cast this turn from anywhere other than your hand.",
    );
    let Some(NodeAbility::Spell(body)) = &spells[0].lowered else {
        panic!("{spells:?}")
    };
    let [controller] = body.program.parameters.as_slice() else {
        panic!("{body:?}")
    };
    assert!(matches!(body.program.operations.as_slice(), [
        Operation::Query { kind: QueryKind::PlayerNonhandSpellsCastThisTurn, inputs, out },
        Operation::ProposeEvent { kind: vizier_rules::ProposalKind::Draw, inputs: draw },
        Operation::Return,
    ] if inputs == &[*controller] && draw == &[*controller,*out]));
    let triggers = super::tests::audit(
        "Creature — Human",
        "Whenever you cast a spell from anywhere other than your hand, draw a card.",
    );
    let Some(NodeAbility::Triggered(triggered)) = &triggers[0].lowered else {
        panic!("{triggers:?}")
    };
    assert_eq!(
        triggered.trigger.spec.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert_eq!(
        triggered.trigger.spec.observation_condition,
        Some(crate::TriggerObservationCondition::SpellCastOutsideHand)
    );
}

#[test]
fn opponent_poison_guards_entry_sacrifice_at_resolution() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f201",
        "name":"Guard Probe", "layout":"normal", "mana_cost":"{3}{B}",
        "type_line":"Creature — Horror", "power":"6", "toughness":"6", "keywords":["Corrupted"],
        "oracle_text":"Corrupted — When this creature enters, sacrifice a creature unless an opponent has three or more poison counters."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    let sacrifice = trigger.resolution_sacrifice.as_ref().unwrap();
    assert_eq!(
        sacrifice.unless_opponent_counters,
        Some(vizier_content_magic::OpponentCounterThreshold {
            counter: crate::CounterKind::Poison,
            count: 3,
        })
    );
    assert_eq!(
        sacrifice.predicate,
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
    );
    assert_eq!(sacrifice.minimum, 1);
    assert!(matches!(
        ability.program.operations.as_slice(),
        [vizier_rules::Operation::Return]
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn opponent_counter_guard_refuses_mismatched_binding_and_branch() {
    use super::bindings::{Extent, Resolution, Scope};
    use oracle_ir_grammar::model::ir;
    let mut instruction: ir::Instruction = serde_json::from_value(serde_json::json!({
        "kind":"If", "args": {
          "condition":{"kind":"Not","args":{"kind":"ExistsPlayer","args":{
            "players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}, "binding":0,
            "condition":{"kind":"Compare","args":{
              "left":{"kind":"CountCounters","args":{"recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"Bound","args":1}}},"kind":{"Named":"PoisonCounter"},"information":"CurrentOrLastKnown"}},
              "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":3}}}
            }}
          }}}, "then":{"instructions":[]}, "otherwise":{"instructions":[]}
        }
    })).unwrap();
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        extent: Extent::Whole,
        source_entry: true,
        final_step: true,
        ..Scope::default()
    };
    let mut lowering = super::context::Lowering::default();
    assert!(
        super::flow::lower_at(
            &mut lowering,
            &mut scope,
            std::slice::from_ref(&instruction),
            0
        )
        .1
        .is_err()
    );
    if let ir::Instruction::If {
        condition: ir::Condition::Not(inner),
        ..
    } = &mut instruction
        && let ir::Condition::ExistsPlayer { binding, .. } = inner.as_mut()
    {
        binding.0 = 1;
    } else {
        panic!("missing poison binding");
    }
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        extent: Extent::Whole,
        source_entry: true,
        final_step: true,
        ..Scope::default()
    };
    assert!(
        super::flow::lower_at(&mut lowering, &mut scope, &[instruction], 0)
            .1
            .is_err()
    );
}

#[test]
fn cast_timing_preserves_the_first_target_and_guards_only_the_keyword() {
    use vizier_rules::{ActionKind, Operation};
    let text = "Target creature gets +2/+2 until end of turn.\nAddendum — If you cast this spell during your main phase, that creature gains flying until end of turn.";
    let mut source = super::tests::probe_source("Instant", text);
    source.keywords.push("Addendum".into());
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(ability.continuous_programs.len(), 2);
    let ops = &ability.program.operations;
    assert!(
        matches!(ops.as_slice(),[..,Operation::If{then_operations,else_operations,..},Operation::ApplyAction{kind:ActionKind::CreateContinuousEffect,..},Operation::Return]
        if else_operations.is_empty() && then_operations.iter().any(|op|matches!(op,Operation::Capture{capture_tag:3,..})))
    );
    // Recreate the emission order before merging both contributions.
    // A different recipient or a guard reading another result cannot be
    // moved across the creation of the continuous effect.
    let mut emitted = ability.program.clone();
    let end = emitted.operations.len() - 1;
    emitted.operations[end - 3..end].rotate_right(1);
    let Operation::ValidateTarget { target, .. } = emitted.operations[0] else {
        panic!("locked target")
    };
    let mut other = emitted.clone();
    let Operation::If {
        then_operations, ..
    } = &mut other.operations[end - 1]
    else {
        panic!("cast guard")
    };
    let Operation::Capture { value, .. } = &mut then_operations[1] else {
        panic!("keyword recipient")
    };
    value.index += 1;
    assert!(!super::continuous::finish_keyword(&mut other, target));
    let Operation::If { condition, .. } = &mut emitted.operations[end - 1] else {
        panic!("cast guard")
    };
    condition.index += 1;
    assert!(!super::continuous::finish_keyword(&mut emitted, target));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn creature_death_counts_bind_the_controller_and_all_filter_operands() {
    use super::{bindings::Scope, context::Lowering};
    use ir::ObjectFilter::*;
    use oracle_ir_grammar::model::{ir, mtg_types::CardType as Type};
    use vizier_rules::{
        CreatureDeathFilter as Filter, Operation, ProgramKind, ProposalKind, QueryKind,
    };
    let player = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let creature = CardType(Type::Creature);
    let yours = ControlledBy(player.clone());
    let owned = OwnedBy(player);
    let nontoken = Not(Box::new(Token));
    let count = |parts| ir::Expr::EventHistory {
        window: ir::HistoryWindow::ThisTurn,
        measure: ir::HistoryMeasure::Occurrences,
        event: Box::new(ir::EventSpec::ZoneChange {
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Graveyard,
            objects: AllOf(parts),
        }),
    };
    let lower = |scope: &mut Scope, expr: &ir::Expr| {
        super::values::lower_int(&mut Lowering::default(), scope, expr)
    };
    for (parts, filter) in [
        (vec![yours.clone(), creature.clone()], Filter::Controlled),
        (vec![creature.clone(), owned.clone()], Filter::Owned),
        (vec![creature.clone(), nontoken.clone()], Filter::Nontoken),
        (
            vec![yours.clone(), creature.clone(), nontoken.clone()],
            Filter::ControlledNontoken,
        ),
        (
            vec![nontoken.clone(), owned.clone(), creature.clone()],
            Filter::OwnedNontoken,
        ),
    ] {
        let mut scope = Scope::default();
        let controller = scope.controller();
        let expr = count(parts);
        let result = lower(&mut scope, &expr).unwrap();
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert!(matches!(program.operations.as_slice(),[
            Operation::ConstInt{out:tag,value},
            Operation::Query{kind:QueryKind::FilteredCreatureDeathsThisTurn,out,inputs},
            Operation::Return,
        ] if *out==result && inputs.as_slice()==[controller,*tag] && *value==i64::from(filter.tag())));
        let mut scope = Scope::default();
        scope.emitter.push(Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: vec![],
        });
        // The count of a turn includes what this resolution did before.
        assert!(lower(&mut scope, &expr).is_ok());
    }
    for parts in [
        vec![yours.clone(), nontoken.clone()],
        vec![yours.clone(), owned, creature.clone()],
        vec![creature.clone(), nontoken.clone(), nontoken],
        vec![creature.clone(), yours.clone(), yours],
        vec![creature.clone(), Token],
        vec![creature, ControlledBy(ir::PlayerSet::All)],
    ] {
        // The five counters above cannot answer these. The count of moves
        // reads the shared predicate, or the text is refused.
        let mut scope = Scope::default();
        if lower(&mut scope, &count(parts)).is_ok() {
            let program = scope.emitter.finish(ProgramKind::Resolution);
            assert!(
                program
                    .operations
                    .iter()
                    .any(|operation| matches!(operation, Operation::CountMoves { .. })),
                "{program:?}"
            );
        }
    }
}

#[test]
fn turn_gain_can_follow_one_committed_life_change_for_the_same_controller() {
    use super::{bindings::Scope, context::Lowering};
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{Operation, ProgramKind, ProposalKind, QueryKind, ValueType};

    let total = ir::Expr::EventHistory {
        window: ir::HistoryWindow::ThisTurn,
        measure: ir::HistoryMeasure::TotalAmount,
        event: Box::new(ir::EventSpec::Player {
            event: ir::PlayerEvent::GainsLife,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            objects: None,
        }),
    };
    for (proposal, other, permitted) in [
        (ProposalKind::LifeChange, false, true),
        (ProposalKind::LifeChange, true, false),
        (ProposalKind::Draw, false, false),
    ] {
        let mut scope = Scope::default();
        let controller = scope.controller();
        let player = if other {
            scope.emitter.parameter(ValueType::Player)
        } else {
            controller
        };
        let amount = scope.emitter.constant(2);
        scope.emitter.push(Operation::ProposeEvent {
            kind: proposal,
            inputs: vec![player, amount],
        });
        let result = super::values::lower_int(&mut Lowering::default(), &mut scope, &total);
        assert_eq!(result.is_ok(), permitted);
        if permitted {
            let result = result.unwrap();
            let program = scope.emitter.finish(ProgramKind::Resolution);
            assert!(matches!(program.operations.as_slice(), [
                Operation::ConstInt {value:2,..},
                Operation::ProposeEvent {kind:ProposalKind::LifeChange,..},
                Operation::Query {kind:QueryKind::PlayerLifeGainedThisTurn,inputs,out},
                Operation::Return
            ] if inputs.as_slice()==[controller] && *out==result));
        }
    }
}

#[test]
fn cast_mana_value_uses_one_spell_reference_for_both_reads() {
    use super::bindings::{Extent, Scope};
    use super::context::Lowering;
    use super::event_subject::Role;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{Operation, ProgramKind, QueryKind, ValueType};

    let read = |scope: &mut Scope, property| {
        super::values::lower_int(
            &mut Lowering::default(),
            scope,
            &ir::Expr::ObjectProperty {
                object: ir::ObjectRef::EventSubject,
                property,
                information: ir::Information::CurrentOrLastKnown,
            },
        )
    };
    let mut scope = Scope::default();
    assert!(read(&mut scope, ir::Property::ManaValue).is_err());
    scope.subject_role = Role::CastSpell;
    assert!(read(&mut scope, ir::Property::Power).is_err());
    assert!(read(&mut scope, ir::Property::Toughness).is_err());
    assert!(scope.cast_spell.is_none());
    // One step of a longer program binds the same spell.
    scope.extent = Extent::Step;
    let first = read(&mut scope, ir::Property::ManaValue).unwrap();
    let second = read(&mut scope, ir::Property::ManaValue).unwrap();
    let object = scope.cast_spell.unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert_eq!(object.value_type, ValueType::Object);
    assert_eq!(program.parameters, [object]);
    assert!(matches!(program.operations.as_slice(), [
        Operation::Query {kind:QueryKind::ObjectManaValue,inputs:a,out:left},
        Operation::Query {kind:QueryKind::ObjectManaValue,inputs:b,out:right},
        Operation::Return
    ] if a.as_slice()==[object] && b.as_slice()==[object] && *left==first && *right==second));
}
