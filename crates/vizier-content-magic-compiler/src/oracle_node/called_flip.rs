//! A called flip publishes one Boolean to the linked resolution (CR 705).
//! Only the sampled branch runs. The outer ability owns the decision and costs.
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, Operation, ProgramKind, ValueType};

use super::super::{
    bindings::{Bindings, Extent, Resolution, Scope},
    context::{Lowered, Lowering, NodeCapability},
    frame::{NodeAbility, NodeBody},
    group::{self, PartRole},
    operation,
};

/// Bind the deployed until-loss procedure. Its payoff is supplied by a later
/// node; no producer inspects the syntax of that node.
pub(in crate::oracle_node) fn series(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    protocol: ir::CoinProtocol,
    repetition: &ir::CoinRepetition,
) -> Lowered<()> {
    if !matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) || !matches!(protocol, ir::CoinProtocol::Called)
        || !matches!(repetition, ir::CoinRepetition::Until(ir::CoinStop::Lose))
        || scope.resolution != Resolution::Triggered
        || !scope.source_entry
        || scope.bindings.announces()
        || !scope.emitter.program_is_empty()
        || scope.scheduled.is_some()
        || scope.final_step
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("called coin series operands"),
        ));
    }
    let Some(result) = scope.result else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no result of these flips"),
        ));
    };
    let ability = scope.ability();
    let kind = ActionKind::StartCalledCoinSeries;
    scope.emitter.require(Capability::CoreAction(kind));
    scope.emitter.push(Operation::ApplyAction {
        kind,
        inputs: vec![ability],
        continuation_slot: None,
        item_bound: 1,
    });
    scope.called_series = Some(result);
    Ok(())
}

/// Consume a series' typed count as a source counter proposal. The deployed
/// resolver validates precisely this payoff before offering a coin call.
pub(in crate::oracle_node) fn series_counters(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    placements: &[ir::CounterPlacement],
) -> Lowered<()> {
    let Some(result) = scope.called_series.take() else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no payoff of a coin series of this form"),
        ));
    };
    let [placement] = placements else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no payoff of a coin series of this form"),
        ));
    };
    let valid_count = super::super::values::called_series_wins(&placement.amount, result);
    if !scope.final_step
        || !valid_count
        || placement.selection.is_some()
        || !matches!(
            placement.recipients,
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
    {
        return Err(lowering.refuse(
            "CounterPlacement",
            placement,
            NodeCapability::Engine("no payoff of a coin series of this form"),
        ));
    }
    let counter = super::super::vocabulary::counter_kind(lowering, &placement.kind)?;
    let mut linked = Scope::default();
    let wins = linked.emitter.parameter(ValueType::Int);
    let source = linked.emitter.parameter(ValueType::Target);
    let kind = linked.emitter.constant(counter.runtime_tag());
    linked.emitter.require(Capability::CounterChangeProposal);
    linked.emitter.push(Operation::ProposeEvent {
        kind: vizier_rules::ProposalKind::CounterChange,
        inputs: vec![source, kind, wins],
    });
    let mut body = NodeBody::from_program(linked.emitter.finish(ProgramKind::TriggerResolution));
    body.keywords
        .extend(crate::GrantedKeyword::from_counter(counter));
    schedule(scope, body);
    Ok(())
}

fn schedule(scope: &mut Scope, body: NodeBody) {
    scope.scheduled = Some(Box::new(group::part(
        NodeAbility::Spell(body),
        PartRole::RandomOutcome,
    )));
}

/// Whether the linked resolution can run this flip. Every other flip is a
/// receipt that ordinary instructions read.
pub(in crate::oracle_node) fn takes(
    scope: &Scope,
    player: &ir::PlayerRef,
    protocol: ir::CoinProtocol,
) -> bool {
    scope.delayed_coin_target
        || ante_offer(scope)
        || scope.coins.final_payoff() && operands(scope, player, protocol)
}

fn operands(scope: &Scope, player: &ir::PlayerRef, protocol: ir::CoinProtocol) -> bool {
    matches!(player, ir::PlayerRef::AbilityController)
        && matches!(protocol, ir::CoinProtocol::Called)
        && matches!(
            scope.resolution,
            Resolution::Activated | Resolution::Triggered
        )
        && !scope.spell_mode
        && (!scope.bindings.announces()
            || (scope.resolution == Resolution::Activated || scope.delayed_coin_target)
                && scope.bindings.single_target().is_some_and(|target| {
                    target.register.value_type == ValueType::Target
                        || (scope.bindings.opponent_targets.contains(&target.register)
                            && ante_offer(scope))
                }))
        && if scope.bindings.announces() {
            scope.emitter.body_is_empty()
        } else {
            scope.emitter.program_is_empty()
        }
        && scope.scheduled.is_none()
        && scope.called_flip.is_none()
        && !scope.final_step
}

/// A called coin producer records its exact receipt. The runtime operation is
/// emitted only after a consumer has validated its linked continuation.
pub(in crate::oracle_node) fn flip(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    player: &ir::PlayerRef,
    protocol: ir::CoinProtocol,
) -> Lowered<()> {
    let result = scope.result.filter(|id| *id != u32::MAX);
    if !operands(scope, player, protocol) || result.is_none() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("called coin operands"),
        ));
    }
    scope.called_flip = result;
    Ok(())
}

/// Consume only the matching receipt. The branch operations are lowered by
/// their owners into the runtime's linked Boolean continuation.
pub(in crate::oracle_node) fn conditional(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Lowered<()> {
    let receipt = scope
        .called_flip
        .take()
        .expect("coin consumer requires producer");
    let ir::Condition::CoinFlip { result, outcome } = condition else {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("no payoff of a called flip of this form"),
        ));
    };
    if result.0 != receipt || !scope.final_step {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("no payoff of a called flip of this form"),
        ));
    }
    let (won, lost) = match outcome {
        ir::CoinOutcome::Won => (then, otherwise),
        ir::CoinOutcome::Lost => (otherwise, then),
        ir::CoinOutcome::Heads | ir::CoinOutcome::Tails => {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine("no payoff of a called flip of this form"),
            ));
        }
    };
    if scope.delayed_coin_target {
        if !won.instructions.is_empty() {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine("no payoff of a delayed flip but the sacrifice on a loss"),
            ));
        }
        let target = scope
            .bindings
            .target(0, 0)
            .ok_or_else(|| {
                lowering.refuse(
                    "Condition",
                    condition,
                    NodeCapability::Engine(
                        "no payoff of a delayed flip but the sacrifice on a loss",
                    ),
                )
            })?
            .register;
        let mut branch = Scope {
            resolution: Resolution::Triggered,
            delayed_coin_target: true,
            ..Scope::default()
        };
        let captured = branch.emitter.parameter(ValueType::Target);
        branch.bindings.bind_target(0, 0, captured, true);
        branch.emitter.begin_body();
        lowering.field("lost", |lowering| {
            super::super::body::lower_program(lowering, &mut branch, lost)
        })?;
        if branch.delayed_coin_sacrifice != Some(captured) || !branch.emitter.body_is_empty() {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine("no payoff of a delayed flip but the sacrifice on a loss"),
            ));
        }
        let kind = ActionKind::CoinFlipTargetSacrifice;
        scope.emitter.require(Capability::CoreAction(kind));
        scope.emitter.push(Operation::ApplyAction {
            kind,
            inputs: vec![target],
            continuation_slot: None,
            item_bound: 1,
        });
        return Ok(());
    }
    if ante_offer(scope) {
        let program = loss_program(won, lost).ok_or_else(|| {
            lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine("no payoff of an ante flip of this form"),
            )
        })?;
        sample(scope, NodeBody::from_program(program));
        return Ok(());
    }
    let kind = match scope.resolution {
        Resolution::Activated => ProgramKind::Resolution,
        Resolution::Triggered => ProgramKind::TriggerResolution,
        Resolution::Spell | Resolution::Other => {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine("called coin frame"),
            ));
        }
    };
    let mut linked = Scope {
        resolution: scope.resolution,
        // An outcome is one side of a condition, as an "If" branch is.
        extent: Extent::Branch,
        source_event: scope.source_event,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    linked.controller();
    linked.source_object().expect("linked source binding");
    let target_binding = scope.bindings.single_target();
    let targeted = target_binding.is_some();
    if scope.bindings.single_permanent_target() {
        linked.ability();
    }
    let sampled = linked.emitter.parameter(ValueType::Bool);
    if targeted {
        let target = linked.emitter.parameter(ValueType::Target);
        linked.bindings.bind_target(
            0,
            0,
            target,
            target_binding.expect("announced target").permanent,
        );
        linked.bindings.first_target_type = scope.bindings.first_target_type;
        if scope
            .bindings
            .spell_targets
            .contains(&target_binding.expect("announced target").register)
        {
            linked.bindings.spell_targets.insert(target);
        }
    }
    let then_operations = lowering.field("won", |l| branch(l, &mut linked, won))?;
    let else_operations = lowering.field("lost", |l| branch(l, &mut linked, lost))?;
    if then_operations.is_empty() && else_operations.is_empty() {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("no flip with two empty outcomes"),
        ));
    }
    linked.emitter.push(Operation::If {
        condition: sampled,
        then_operations,
        else_operations,
    });
    let program = linked.emitter.finish(kind);
    for capture in &program.captures {
        scope.emitter.capture(*capture);
    }
    scope.continuous = linked.continuous;
    let mut body = NodeBody::from_program(program);
    body.tokens = linked.tokens;
    body.keyword_actions = linked.keyword_actions;
    sample(scope, body);
    Ok(())
}

pub(in crate::oracle_node) fn sample_repeating(scope: &mut Scope, body: NodeBody) {
    sample_with_repetition(scope, body, true);
}

fn sample(scope: &mut Scope, body: NodeBody) {
    sample_with_repetition(scope, body, false);
}

fn sample_with_repetition(scope: &mut Scope, body: NodeBody, repeating_value: bool) {
    schedule(scope, body);
    let ability = scope.ability();
    let repeating = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: repeating,
        value: repeating_value,
    });
    let kind = ActionKind::ResolveRandomBinaryOutcome;
    scope.emitter.require(Capability::CoreAction(kind));
    scope.emitter.push(Operation::ApplyAction {
        kind,
        inputs: vec![ability, repeating],
        continuation_slot: None,
        item_bound: 1,
    });
}

fn ante_offer(scope: &Scope) -> bool {
    scope.payment.as_ref().is_some_and(|p| {
        matches!(
            p.cost,
            crate::ResolutionPaymentCostSpec::AnteTopCardOfLibrary
        )
    })
}

#[derive(PartialEq, Eq)]
enum Loser {
    Target,
    Controller,
}

fn loss_recipient(program: &ir::Program) -> Option<Loser> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Keyword {
                    actor: ir::PlayerSet::One(actor),
                    action: ir::KeywordAction::LoseGame,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    if matches!(actor, ir::PlayerRef::AbilityController) {
        Some(Loser::Controller)
    } else if matches!(
        actor,
        ir::PlayerRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    ) {
        Some(Loser::Target)
    } else {
        None
    }
}

/// The linked resolution receives a locked player target, an independent
/// controller and the one sampled Boolean. Only its winning branch needs
/// to project the target to a player.
fn loss_program(won: &ir::Program, lost: &ir::Program) -> Option<vizier_rules::Program> {
    if loss_recipient(won)? != Loser::Target || loss_recipient(lost)? != Loser::Controller {
        return None;
    }
    let mut emit = crate::oracle_node::emit::Emitter::default();
    let target = emit.parameter(ValueType::Target);
    let controller = emit.parameter(ValueType::Player);
    let outcome = emit.parameter(ValueType::Bool);
    let opponent = emit.register(ValueType::Player);
    let eliminate = |player| Operation::ApplyAction {
        kind: ActionKind::LoseGame,
        inputs: vec![player],
        continuation_slot: None,
        item_bound: 1,
    };
    emit.require(Capability::StateQuery);
    emit.require(Capability::CoreAction(ActionKind::LoseGame));
    emit.push(Operation::If {
        condition: outcome,
        then_operations: vec![
            Operation::Query {
                out: opponent,
                kind: vizier_rules::QueryKind::TargetController,
                inputs: vec![target],
            },
            eliminate(opponent),
        ],
        else_operations: vec![eliminate(controller)],
    });
    Some(emit.finish(ProgramKind::TriggerResolution))
}

/// Lower each instruction of one outcome with its ordinary owner and the
/// linked outcome bindings. The engine runs an outcome without a pause, so an
/// owner that emits a decision or schedules a later body is refused.
fn branch(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
) -> Lowered<Vec<Operation>> {
    scope.emitter.open_block();
    if !program.instructions.is_empty()
        && let Some(target) = scope.bindings.sole_target(0)
        && !target.permanent
    {
        scope.emitter.require(Capability::TargetValidation);
        scope.emitter.push(Operation::ValidateTarget {
            target: target.register,
            target_spec: 1,
        });
    }
    for instruction in &program.instructions {
        let ir::Instruction::Effect { operation, .. } = instruction else {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("a coin outcome holds only effects without a decision"),
            ));
        };
        if let ir::Operation::CreateContinuousEffect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        } = operation
        {
            if matches!(
                affected,
                ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
            ) && matches!(
                changes.as_slice(),
                [ir::Change::Rule(ir::RuleChange::Prohibit(
                    ir::ObjectAction::Block(ir::ObjectFilter::Any)
                ))]
            ) && matches!(duration, ir::Duration::EndOfTurn)
                && matches!(evaluation, ir::EffectEvaluation::LiveObjects)
                && scope.resolution == Resolution::Triggered
                && scope.source_event
            {
                super::super::continuous::random_source_rule(
                    lowering,
                    scope,
                    operation,
                    &super::super::continuous::Effect {
                        source,
                        affected,
                        changes,
                        duration,
                        evaluation,
                    },
                )?;
                continue;
            }
            // A target keeps its validation inside the outcome. Another
            // subject has the ordinary owner.
            if matches!(
                affected,
                ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { .. }))
            ) {
                super::super::continuous::random_target_pump(
                    lowering,
                    scope,
                    operation,
                    &super::super::continuous::Effect {
                        source,
                        affected,
                        changes,
                        duration,
                        evaluation,
                    },
                )?;
                continue;
            }
        }
        if let ir::Operation::Keyword {
            actor,
            action:
                action @ (ir::KeywordAction::RemoveFromCombat { .. }
                | ir::KeywordAction::RemoveFromCombatUnblocking { .. }),
        } = operation
        {
            if scope.resolution != Resolution::Triggered || !scope.source_event {
                return Err(lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Engine("no combat source in this coin outcome"),
                ));
            }
            super::super::keyword_action::lower_keyword(lowering, scope, operation, actor, action)?;
            continue;
        }
        // A sacrifice with no choice needs no continuation (rule 701.21a).
        if matches!(operation, ir::Operation::Sacrifice { choose: None, .. }) {
            operation::sacrifice_without_choice(lowering, scope, operation)?;
            continue;
        }
        // A combat trigger's source can have departed, so it is read as an
        // object and not validated as a live target.
        if let ir::Operation::SetTapped {
            objects: ir::ObjectSet::One(ir::ObjectRef::Source),
            tapped,
        } = operation
            && scope.resolution == Resolution::Triggered
            && scope.source_event
        {
            super::super::operation::set_coin_source_tapped(lowering, scope, *tapped)?;
            continue;
        }
        if matches!(operation, ir::Operation::PayCost { .. }) {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("a coin outcome holds only effects without a decision"),
            ));
        }
        operation::lower_operation(lowering, scope, operation)?;
    }
    let operations = scope.emitter.close_block();
    if let Some(part) = super::super::flow::unsupported_in_branch(&operations) {
        return Err(lowering.refuse("Program", program, NodeCapability::Engine(part)));
    }
    if scope.scheduled.is_some() || operations.iter().any(suspends) {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("a coin outcome makes no decision and schedules no body"),
        ));
    }
    Ok(operations)
}

/// Whether the operation, or one that it holds, waits for a player.
fn suspends(operation: &Operation) -> bool {
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        then_operations.iter().chain(else_operations).any(suspends)
    } else if let Operation::ForEach { operations, .. }
    | Operation::Simultaneous { operations, .. }
    | Operation::ProposeZoneMoveThen { operations, .. } = operation
    {
        operations.iter().any(suspends)
    } else {
        matches!(
            operation,
            Operation::Choose { .. }
                | Operation::PayCost { .. }
                | Operation::ApplyAction {
                    continuation_slot: Some(_),
                    ..
                }
        )
    }
}

#[test]
fn called_flip_binds_one_sample_and_rejects_an_unrelated_result() {
    use serde_json::json;
    let program = json!({"instructions":[
        {"kind":"Effect","args":{"result":4,"operation":{"kind":"FlipCoin","args":{
            "player":{"kind":"AbilityController"},"protocol":"Called"}}}},
        {"kind":"If","args":{"condition":{"kind":"CoinFlip","args":{"result":4,"outcome":"Lost"}},
            "then":{"instructions":[{"kind":"Effect","args":{"result":5,"operation":{
                "kind":"DealDamage","args":{"source":{"kind":"Source"},"amount":{"kind":"Constant","args":3},
                "additional":[],"rider":null,"preventable":true,
                "recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"AbilityController"}}}
            }}}}]},"otherwise":{"instructions":[]}}}
    ]});
    let check = |value: serde_json::Value| {
        let ir: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        let result = super::lower_program(&mut Lowering::default(), &mut scope, &ir);
        if result.is_err() {
            assert!(scope.scheduled.is_none());
            return false;
        }
        let NodeAbility::Spell(body) = scope.scheduled.unwrap().ability else {
            panic!("linked resolution")
        };
        assert!(matches!(&body.program.operations[..],[
            Operation::If{then_operations,else_operations,..},Operation::Return
        ] if then_operations.is_empty() && !else_operations.is_empty()));
        true
    };
    assert!(check(program.clone()));
    // Another player's flip is an ordinary receipt, not a linked resolution.
    let mut active = program.clone();
    *active
        .pointer_mut("/instructions/0/args/operation/args/player/kind")
        .unwrap() = json!("Active");
    let ir: ir::Program = serde_json::from_value(active).unwrap();
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    super::lower_program(&mut Lowering::default(), &mut scope, &ir).unwrap();
    assert!(scope.scheduled.is_none());
    for (path, value) in [
        (
            "/instructions/0/args/operation/args/protocol",
            json!("Uncalled"),
        ),
        ("/instructions/1/args/condition/args/result", json!(3)),
        (
            "/instructions/1/args/condition/args/outcome",
            json!("Heads"),
        ),
    ] {
        let mut changed = program.clone();
        *changed.pointer_mut(path).unwrap() = value;
        assert!(!check(changed), "{path}");
    }
}

#[test]
fn coin_combat_operand_refuses_unbound_objects_and_actors() {
    use serde_json::json;
    let effect = json!({"instructions":[{"kind":"Effect","args":{
    "result":1,"operation":{"kind":"Keyword","args":{
        "actor":{"kind":"One","args":{"kind":"AbilityController"}},
        "action":{"RemoveFromCombat":{"object":{"kind":"Source"}}}
    }}}}]});
    let lower = |value: serde_json::Value| {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            bindings: Bindings::with_source(),
            resolution: Resolution::Triggered,
            source_event: true,
            ..Scope::default()
        };
        scope.source_object();
        branch(&mut Lowering::default(), &mut scope, &program).is_ok()
    };
    assert!(lower(effect.clone()));
    let mut other_object = effect.clone();
    *other_object
        .pointer_mut("/instructions/0/args/operation/args/action/RemoveFromCombat/object/kind")
        .unwrap() = json!("EventSubject");
    assert!(!lower(other_object));
    let mut other_actor = effect;
    *other_actor
        .pointer_mut("/instructions/0/args/operation/args/actor/args/kind")
        .unwrap() = json!("Active");
    assert!(!lower(other_actor));
}

#[test]
fn called_flip_unblocks_only_historical_sole_blockers() {
    use super::super::CompilePath;
    use vizier_rules::{CapturedRuleKind, CombatMembershipKind, SelectorKind};

    let source: crate::CardSource =
        serde_json::from_str(crate::rule_operand_render_tests::YDWEN_EFREET_SOURCE).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let [primary, linked] = card.abilities.as_slice() else {
        panic!("random pair")
    };
    assert_eq!(
        primary.link.as_ref().unwrap().group,
        linked.link.as_ref().unwrap().group
    );
    let [
        Operation::If {
            then_operations,
            else_operations,
            ..
        },
        Operation::Return,
    ] = linked.program.operations.as_slice()
    else {
        panic!("random branch")
    };
    assert!(then_operations.is_empty());
    assert!(else_operations.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: SelectorKind::ObjectsInSetBlockedOnlyByObjectThisCombat,
            ..
        }
    )));
    for membership in [
        CombatMembershipKind::Remove,
        CombatMembershipKind::BecomeUnblocked,
    ] {
        assert!(else_operations.iter().any(|op| matches!(op, Operation::ConstCombatMembership { value, .. } if *value == membership)));
    }
    assert!(else_operations.iter().any(|op| matches!(
        op,
        Operation::ConstCapturedRule {
            value: CapturedRuleKind::CantBlock,
            ..
        }
    )));
    let linked_rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked_rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked_rules).unwrap();
}

#[test]
fn unblocking_source_requires_bound_trigger_source() {
    let operation: ir::Operation =
        serde_json::from_value(serde_json::json!({"kind":"Keyword","args":{
            "actor":{"kind":"One","args":{"kind":"AbilityController"}},
            "action":{"RemoveFromCombatUnblocking":{"object":{"kind":"Source"}}}
        }}))
        .unwrap();
    for (resolution, source_event) in [
        (Resolution::Activated, true),
        (Resolution::Triggered, false),
    ] {
        let mut scope = Scope {
            resolution,
            source_event,
            bindings: Bindings::with_source(),
            ..Scope::default()
        };
        assert!(
            operation::lower_operation(&mut Lowering::default(), &mut scope, &operation).is_err()
        );
    }
}

#[test]
fn called_series_compiles_and_links_counter_payoff() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"ba7cc6be-e575-4592-ada7-bbad3ae2225b",
        "name":"Crazed Firecat", "layout":"normal", "mana_cost":"{5}{R}{R}",
        "type_line":"Creature — Elemental Cat", "power":"4", "toughness":"4",
        "oracle_text":"When this creature enters, flip a coin until you lose a flip. Put a +1/+1 counter on this creature for each flip you won.",
        "keywords":[]
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::super::CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let [primary, payoff] = card.abilities.as_slice() else {
        panic!("series and payoff")
    };
    assert!(matches!(
        primary.program.operations.as_slice(),
        [
            Operation::ApplyAction {
                kind: ActionKind::StartCalledCoinSeries,
                ..
            },
            Operation::Return
        ]
    ));
    assert_eq!(
        payoff
            .program
            .parameters
            .iter()
            .map(|r| r.value_type)
            .collect::<Vec<_>>(),
        vec![ValueType::Int, ValueType::Target]
    );
    assert!(matches!(
        payoff.program.operations.as_slice(),
        [
            Operation::ConstInt { .. },
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::CounterChange,
                ..
            },
            Operation::Return
        ]
    ));
    assert_eq!(
        primary.link.as_ref().unwrap().group,
        payoff.link.as_ref().unwrap().group
    );
    let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
}

#[test]
fn called_series_refuses_wrong_receipts_and_outcomes() {
    let parse = |source: &str, outcome: &str| -> ir::Operation {
        serde_json::from_value(serde_json::json!({"kind":"PutCounters","args":{"placements":[{
            "recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}},
            "kind":{"PowerToughness":[1,1]}, "selection":null,
            "amount":{"kind":"CountCoinOutcomes","args":{"source":if source == "latest" { serde_json::json!("Latest") } else { serde_json::json!({"Receipt":3}) },"outcome":outcome}}
        }]}})).unwrap()
    };
    for op in [parse("receipt", "Won"), parse("latest", "Lost")] {
        let mut scope = Scope {
            called_series: Some(4),
            final_step: true,
            ..Scope::default()
        };
        assert!(operation::lower_operation(&mut Lowering::default(), &mut scope, &op).is_err());
    }
}

#[test]
fn called_series_refuses_unrelated_producers() {
    let parse = |protocol: &str, stop: &str, player: &str| -> ir::Operation {
        serde_json::from_value(serde_json::json!({"kind":"FlipCoinSeries","args":{
            "players":{"kind":"One","args":{"kind":player}},
            "protocol":protocol,"repetition":{"Until":stop}
        }}))
        .unwrap()
    };
    for op in [
        parse("Uncalled", "Lose", "AbilityController"),
        parse("Called", "PlayerStops", "AbilityController"),
    ] {
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            source_entry: true,
            result: Some(4),
            ..Scope::default()
        };
        assert!(operation::lower_operation(&mut Lowering::default(), &mut scope, &op).is_err());
        assert!(scope.scheduled.is_none());
    }
    // The active player can flip a series: its count is a captured result.
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        source_entry: true,
        result: Some(4),
        ..Scope::default()
    };
    let op = parse("Called", "Lose", "Active");
    operation::lower_operation(&mut Lowering::default(), &mut scope, &op).unwrap();
    assert!(scope.scheduled.is_none());
}

#[test]
fn called_flip_producer_binds_only_controller_called_receipts() {
    let op: ir::Operation = serde_json::from_value(serde_json::json!({"kind":"FlipCoin","args":{
        "player":{"kind":"AbilityController"},"protocol":"Called"
    }}))
    .unwrap();
    // The linked resolution takes a flip whose only reader is the final
    // branch on it.
    let payoff: ir::Program = serde_json::from_value(serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":7,"operation":{"kind":"FlipCoin","args":{
            "player":{"kind":"AbilityController"},"protocol":"Called"}}}},
        {"kind":"If","args":{"condition":{"kind":"CoinFlip","args":{"result":7,"outcome":"Won"}},
            "then":{"instructions":[]},"otherwise":{"instructions":[]}}}
    ]}))
    .unwrap();
    // A flip that no later text names has the largest number. The linked
    // resolution has no branch to take it, and the general action does.
    for (id, linked_accepts, general_accepts) in [
        (Some(7), true, true),
        (Some(u32::MAX), false, true),
        // A flip that keeps no result is a general action too.
        (None, false, true),
    ] {
        for linked in [true, false] {
            let accepted = if linked {
                linked_accepts
            } else {
                general_accepts
            };
            let mut scope = Scope {
                resolution: Resolution::Activated,
                result: id,
                ..Scope::default()
            };
            if linked {
                let (flip, rest) = payoff.instructions.split_first().unwrap();
                scope.coins.observe(flip, rest);
            }
            assert_eq!(
                operation::lower_operation(&mut Lowering::default(), &mut scope, &op).is_ok(),
                accepted,
                "{id:?} {linked}"
            );
            // Another flip is a general action whose heads are captured.
            assert_eq!(scope.called_flip, id.filter(|_| linked && accepted));
            if linked || accepted {
                // The linked producer emits nothing before its consumer.
                assert_eq!(scope.emitter.program_is_empty(), linked);
            }
            if !linked && accepted {
                assert!(matches!(
                    scope.emitter.current_block(),
                    [
                        ..,
                        Operation::ApplyAction {
                            kind: vizier_rules::ActionKind::FlipCalledCoins,
                            ..
                        },
                        Operation::LoadCapture {
                            capture_tag: vizier_rules::DIE_RESULT_CAPTURE,
                            ..
                        },
                    ]
                ));
            }
        }
    }
}

#[test]
fn activated_coin_pump_binds_target_and_both_captured_modifiers() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000000f06",
        "name":"Node Probe", "layout":"normal", "mana_cost":"{R}",
        "type_line":"Creature — Orc Warrior", "power":"1", "toughness":"1",
        "oracle_text":"{1}: Flip a coin. If you win the flip, target Orc creature gets +2/+0 until end of turn. If you lose the flip, it gets -0/-2 until end of turn."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let [primary, linked] = card.abilities.as_slice() else {
        panic!("random pair")
    };
    assert_eq!(
        primary.link.as_ref().unwrap().group,
        linked.link.as_ref().unwrap().group
    );
    assert_eq!(primary.continuous_programs.len(), 1);
    assert_eq!(primary.program.captures, linked.program.captures);
    let [
        Operation::If {
            then_operations,
            else_operations,
            ..
        },
        Operation::Return,
    ] = linked.program.operations.as_slice()
    else {
        panic!("random branch")
    };
    for (ops, power, toughness) in [(then_operations, 2, 0), (else_operations, 0, -2)] {
        let constants: Vec<_> = ops
            .iter()
            .filter_map(|op| {
                if let Operation::ConstInt { value, .. } = op {
                    Some(*value)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(constants, [power, toughness]);
        assert!(
            ops.iter()
                .any(|op| matches!(op, Operation::ValidateTarget { target_spec: 1, .. }))
        );
        assert!(ops.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                ..
            }
        )));
    }
    let linked_rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked_rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked_rules).unwrap();
}

#[test]
fn random_pump_refuses_wrong_target_duration_and_values() {
    use serde_json::json;
    let effect = json!({"kind":"CreateContinuousEffect","args":{
        "source":{"kind":"Source"},
        "affected":{"Objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
        "changes":[{"kind":"Pump","args":{"power":{"kind":"Constant","args":2},"toughness":{"kind":"Constant","args":0}}}],
        "duration":"EndOfTurn","evaluation":"Snapshot"
    }});
    let check = |value: serde_json::Value| {
        let op: ir::Operation = serde_json::from_value(value).unwrap();
        let ir::Operation::CreateContinuousEffect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        } = &op
        else {
            panic!("effect")
        };
        let mut scope = Scope::default();
        let target = scope.emitter.parameter(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, true);
        super::super::continuous::random_target_pump(
            &mut Lowering::default(),
            &mut scope,
            &op,
            &super::super::continuous::Effect {
                source,
                affected,
                changes,
                duration,
                evaluation,
            },
        )
        .is_ok()
    };
    assert!(check(effect.clone()));
    for (path, value) in [
        ("/args/affected/Objects/args/args/index", json!(1)),
        ("/args/evaluation", json!("LiveObjects")),
        ("/args/duration", json!("EndOfCombat")),
        ("/args/changes/0/args/power", json!({"kind":"AnnouncedX"})),
    ] {
        let mut changed = effect.clone();
        *changed.pointer_mut(path).unwrap() = value;
        assert!(!check(changed), "{path}");
    }
}

#[test]
fn called_flip_consumer_keeps_both_branches_and_checks_exact_receipt() {
    let branch = |amount| -> ir::Program {
        serde_json::from_value(serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":1,"operation":{"kind":"DealDamage","args":{
            "source":{"kind":"Source"},"amount":{"kind":"Constant","args":amount},
            "additional":[],"rider":null,"preventable":true,
            "recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"AbilityController"}}}
        }}}}
    ]})).unwrap()
    };
    let test = |receipt| {
        let condition: ir::Condition = serde_json::from_value(
            serde_json::json!({"kind":"CoinFlip","args":{"result":receipt,"outcome":"Won"}}),
        )
        .unwrap();
        let mut scope = Scope {
            resolution: Resolution::Activated,
            called_flip: Some(7),
            final_step: true,
            ..Scope::default()
        };
        let result = conditional(
            &mut Lowering::default(),
            &mut scope,
            &condition,
            &branch(2),
            &branch(3),
        );
        (result, scope)
    };
    let (result, scope) = test(7);
    assert!(result.is_ok());
    let NodeAbility::Spell(body) = scope.scheduled.unwrap().ability else {
        panic!("linked outcome")
    };
    let [
        Operation::If {
            then_operations,
            else_operations,
            ..
        },
        Operation::Return,
    ] = body.program.operations.as_slice()
    else {
        panic!("conditional outcome")
    };
    for (block, value) in [(then_operations, 2), (else_operations, 3)] {
        assert!(
            block.iter().any(
                |op| matches!(op, Operation::ConstInt { value: actual, .. } if *actual == value)
            )
        );
        assert!(block.iter().any(|op| matches!(
            op,
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Damage,
                ..
            }
        )));
    }
    let (result, scope) = test(8);
    assert!(result.is_err());
    assert!(scope.scheduled.is_none());
}

#[test]
fn called_flip_compiles_mixed_target_creature_counts() {
    use super::super::CompilePath;
    use vizier_rules::{ProposalKind, QueryKind};

    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"0709e9c8-dbe7-4806-ae75-d2e2d745d6a4",
        "name":"Goblin Lyre", "layout":"normal", "mana_cost":"{3}",
        "type_line":"Artifact",
        "oracle_text":"Sacrifice this artifact: Flip a coin. If you win the flip, this artifact deals damage to target opponent or planeswalker equal to the number of creatures you control. If you lose the flip, this artifact deals damage to you equal to the number of creatures that opponent or that planeswalker's controller controls."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let [primary, linked] = card.abilities.as_slice() else {
        panic!("linked coin outcome")
    };
    assert_eq!(
        primary.link.as_ref().unwrap().group,
        linked.link.as_ref().unwrap().group
    );
    assert!(matches!(
        primary
            .spec
            .activation
            .as_ref()
            .map(|activation| activation.source_disposition),
        Some(crate::ActivationSourceDisposition::Sacrifice)
    ));
    assert!(primary.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ResolveRandomBinaryOutcome,
            ..
        }
    )));
    assert!(matches!(
        primary.spec.targets.as_slice(),
        [crate::TargetSpec {
            predicate: crate::TargetSpecPredicate::OpponentPlayerOrPlaneswalker,
            ..
        }]
    ));
    let [
        Operation::Query {
            out: opponent,
            kind: QueryKind::TargetController,
            inputs: target,
        },
        Operation::If {
            then_operations,
            else_operations,
            ..
        },
        Operation::Return,
    ] = linked.program.operations.as_slice()
    else {
        panic!("coin branch")
    };
    let controller = linked.program.parameters[0];
    let [recipient] = target.as_slice() else {
        panic!("target parameter")
    };
    assert_eq!(recipient.value_type, vizier_rules::ValueType::Target);
    for (operations, counted, damaged) in [
        (then_operations, controller, *recipient),
        (else_operations, *opponent, controller),
    ] {
        let objects = operations
            .iter()
            .find_map(|op| {
                if let Operation::SelectMatching { out, inputs, .. } = op
                    && inputs == &[counted]
                {
                    Some(*out)
                } else {
                    None
                }
            })
            .expect("creatures of the resolved player");
        let amount = operations
            .iter()
            .find_map(|op| {
                if let Operation::Query {
                    out,
                    kind: QueryKind::ObjectSetSize,
                    inputs,
                } = op
                    && inputs == &[objects]
                {
                    Some(*out)
                } else {
                    None
                }
            })
            .expect("selected creature count");
        assert!(operations.iter().any(|op| matches!(op,Operation::ProposeEvent{kind:ProposalKind::Damage,inputs} if inputs==&[damaged,amount])));
    }
    let linked_rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked_rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked_rules).unwrap();
}

#[test]
fn called_flip_rejects_unbound_mixed_target() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"DealDamage", "args":{
            "source":{"kind":"Source"}, "recipients":{"kind":"Targets","args":0},
            "amount":{"kind":"Constant","args":1}, "preventable":true,
            "rider":null, "additional":[]
        }
    }))
    .unwrap();
    let mut scope = Scope {
        resolution: Resolution::Activated,
        ..Scope::default()
    };
    assert!(operation::lower_operation(&mut Lowering::default(), &mut scope, &operation).is_err());
}

#[test]
fn called_flip_draw_or_counter_compiles_and_links() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"ec85a375-fe38-4b11-af0e-f2b466181dd7",
        "name":"Goblin Artisans", "layout":"normal", "mana_cost":"{R}",
        "type_line":"Creature — Goblin Artificer", "power":"1", "toughness":"1",
        "oracle_text":"{T}: Flip a coin. If you win the flip, draw a card. If you lose the flip, counter target artifact spell you control that isn't the target of an ability from another creature named Goblin Artisans."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let [primary, linked] = card.abilities.as_slice() else {
        panic!("random pair")
    };
    assert!(
        matches!(primary.spec.targets.as_slice(), [crate::TargetSpec {
        predicate: crate::TargetSpecPredicate::SpellCharacteristics {
            required_types, source_controller_only: true,
            excluding_abilities_from_other_sources: Some((crate::PermanentType::Creature, name)),
        }, ..
    }] if required_types == &[crate::PermanentType::Artifact] && name == "Goblin Artisans")
    );
    assert_eq!(
        primary.link.as_ref().unwrap().group,
        linked.link.as_ref().unwrap().group
    );
    let [
        Operation::If {
            then_operations,
            else_operations,
            ..
        },
        Operation::Return,
    ] = linked.program.operations.as_slice()
    else {
        panic!("random branches")
    };
    assert!(then_operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Draw,
            ..
        }
    )));
    assert!(else_operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CounterStackObject,
            ..
        }
    )));
    let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
}

#[test]
fn a_coin_outcome_counters_with_the_ordinary_owner() {
    let program: ir::Program = serde_json::from_value(serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":1,"operation":{"kind":"Counter","args":{
            "objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}},
            "destination":{"OwnersGraveyard":{"counters":[],"states":[]}},"destination_when":null
        }}}}
    ]}))
    .unwrap();
    // Without an announced target there is no object to counter.
    assert!(branch(&mut Lowering::default(), &mut Scope::default(), &program).is_err());
    let mut scope = Scope::default();
    let target = scope.emitter.parameter(ValueType::Target);
    scope.bindings.bind_target(0, 0, target, false);
    scope.bindings.spell_targets.insert(target);
    assert!(branch(&mut Lowering::default(), &mut scope, &program).is_ok());
}
