//! Count activations of this ability, then register a delayed action on
//! its source. The immediate effect still happens below the threshold.
use super::{
    NodeAbility, NodeBody,
    activation::{self, NodeActivation},
    frame::NodeActivated,
    group, vocabulary,
};
use crate::compiler_schedule::{
    self,
    resolution::{self, Immediate, Recipient, Registration},
};
use oracle_ir_grammar::model::ir::{
    self, Expr::Constant, Instruction, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet,
};
use vizier_rules::{
    CaptureKind, CaptureSpec, DurationKind, ScheduleBoundaryKind, ScheduleStep, ValueType,
};

fn single_operation(program: &ir::Program) -> Option<&Operation> {
    let [Instruction::Effect { operation, .. }] = program.instructions.as_slice() else {
        return None;
    };
    Some(operation)
}

pub(crate) fn sacrifice_threshold(followup: &Instruction) -> Option<u32> {
    let Instruction::If {
        condition:
            ir::Condition::Compare {
                left: ir::Expr::TimesActivatedThisTurn,
                test:
                    ir::NumberTest::Compare {
                        comparison: ir::Comparison::GreaterOrEqual,
                        value: Constant(threshold),
                    },
            },
        then,
        otherwise,
    } = followup
    else {
        return None;
    };
    if !otherwise.instructions.is_empty()
        || !matches!(
            single_operation(super::delayed::next_end_step(single_operation(then)?)?),
            Some(Operation::Sacrifice {
                objects: ObjectSet::One(ObjectRef::Source),
                players: PlayerSet::One(PlayerRef::AbilityController),
                choose: None,
            })
        )
    {
        return None;
    }
    u32::try_from(*threshold)
        .ok()
        .filter(|threshold| *threshold > 0)
}

pub(super) fn lower(
    cost: &NodeActivation,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<NodeAbility> {
    if let [
        Instruction::Effect {
            operation: immediate,
            ..
        },
        Instruction::Effect {
            operation: delayed @ Operation::CreateDelayedTrigger { .. },
            ..
        },
    ] = body.instructions.as_slice()
    {
        return attack_requirement(cost, announcement, immediate, delayed);
    }
    if announcement.modes.is_some() || !announcement.targets.is_empty() {
        return None;
    }
    let [Instruction::Effect { operation, .. }, guard] = body.instructions.as_slice() else {
        return None;
    };
    let threshold = sacrifice_threshold(guard)?;
    let mut activation = activation::empty();
    let mana = cost.mana_cost.as_ref()?;
    if mana.symbols.contains(&crate::ManaSymbol::Variable) {
        return None;
    }
    activation.mana_cost = Some(mana.clone());
    if &activation != cost {
        return None;
    }
    activation.tracking = crate::ActivationTracking::ThisAbilityThisTurn;

    let (immediate, continuous) = immediate_effect(operation)?;
    let program = resolution::lower(
        Recipient::Source,
        immediate,
        Registration::Boundary {
            boundary: ScheduleBoundaryKind::any(ScheduleStep::End),
            activation_threshold: Some(threshold),
        },
        DurationKind::UntilEndOfTurn,
    )?;
    let scheduled = group::scheduled_part(
        crate::TriggerStep::End,
        compiler_schedule::linked_controlled_sacrifice_program(),
    );
    Some(NodeAbility::Activated(NodeActivated {
        activation,
        body: NodeBody {
            continuous,
            scheduled: Some(Box::new(scheduled)),
            ..NodeBody::from_program(program)
        },
        mana_ability: matches!(immediate, Immediate::Mana { .. }),
        keyword: None,
        equip: false,
    }))
}

fn immediate_effect(operation: &Operation) -> Option<(Immediate, Vec<vizier_rules::Program>)> {
    if let Operation::AddMana {
        players: PlayerSet::One(PlayerRef::AbilityController),
        mana:
            ir::ManaProduction::Amount {
                color,
                amount: Constant(amount),
            },
        restriction: None,
    } = operation
    {
        return Some((
            Immediate::Mana {
                color: vocabulary::fixed_color(color)?,
                amount: u32::try_from(*amount).ok().filter(|n| *n > 0)?,
            },
            Vec::new(),
        ));
    }
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let [
        ir::Change::Pump {
            power: Constant(power),
            toughness: Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    let capture = CaptureSpec {
        tag: compiler_schedule::SCHEDULED_OBJECT_CAPTURE,
        kind: CaptureKind::SourceAtCreation,
        value_type: ValueType::Object,
    };
    Some((
        Immediate::Continuous {
            capture_target_power: false,
            controller_capture: None,
        },
        vec![
            crate::compiler_continuous_effect::constant_power_toughness_contribution_for_capture(
                *power, *toughness, capture,
            ),
        ],
    ))
}

use super::targets::{self, first_local_target as target_ref, first_target};

pub(crate) fn attack_rule(immediate: &Operation) -> bool {
    use ir::{EffectSubjects, ObjectAction, RequirementAmount, RuleChange};
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::LiveObjects,
    } = immediate
    else {
        return false;
    };
    if !first_target(objects)
        || !matches!(
            changes.as_slice(),
            [ir::Change::Rule(RuleChange::RequireCombat {
                action: ObjectAction::Attack(ir::AttackDefenders::Any),
                amount: RequirementAmount::AtLeast(ir::Expr::Constant(1)),
            })]
        )
    {
        return false;
    }
    true
}

pub(crate) fn delayed_attack_history(program: &ir::Program) -> bool {
    use ir::{Condition, EventSpec, Expr, ObjectEvent, ObjectFilter as Filter};
    let [
        ir::Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object,
                    filter: Filter::Condition(condition),
                },
            then,
            otherwise,
        },
    ] = program.instructions.as_slice()
    else {
        return false;
    };
    let Condition::Not(condition) = condition.as_ref() else {
        return false;
    };
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event,
                measure: ir::HistoryMeasure::Occurrences,
                window: ir::HistoryWindow::ThisTurn,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = condition.as_ref()
    else {
        return false;
    };
    target_ref(object)
        && otherwise.instructions.is_empty()
        && matches!(
            event.as_ref(),
            EventSpec::Object {
                event: ObjectEvent::Attacks,
                objects: Filter::SameObject(ObjectRef::Candidate)
            }
        )
        && matches!(single_operation(then), Some(Operation::Destroy { objects, regeneration: true })
            if first_target(objects))
}

fn attack_requirement(
    activation: &NodeActivation,
    announcement: &ir::Announcement,
    immediate: &Operation,
    delayed: &Operation,
) -> Option<NodeAbility> {
    let target = targets::single_target(announcement)?;
    if !targets::target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || !targets::active_player_nonwall(&target.filter)
        || !matches!(
            activation.timing,
            crate::ActivationTiming::BeforeAttackers
                | crate::ActivationTiming::OpponentTurnBeforeAttackers
        )
        || activation.source_disposition.leaves_battlefield()
        || activation.cost_adjustment.is_some()
        || !activation.additional_costs.is_empty()
        || activation.loyalty_cost.is_some()
        || !attack_rule(immediate)
        || !delayed_attack_history(super::delayed::next_end_step(delayed)?)
    {
        return None;
    }
    let program = resolution::lower(
        Recipient::Target,
        Immediate::Rule(vizier_rules::CapturedRuleKind::AttackIfAble),
        Registration::Boundary {
            boundary: ScheduleBoundaryKind::any(ScheduleStep::End),
            activation_threshold: None,
        },
        DurationKind::UntilEndOfTurn,
    )?;
    let destroy = compiler_schedule::linked_destroy_program(
        Some(&crate::EffectCondition::ObjectDidNotAttackThisTurn),
        true,
    );
    Some(NodeAbility::Activated(NodeActivated {
        activation: activation.clone(),
        body: NodeBody {
            targets: vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::ActivePlayerContinuousCreatureWithoutSubtype(
                    "Wall".to_owned(),
                ),
            )],
            scheduled: Some(Box::new(group::scheduled_part(
                crate::TriggerStep::End,
                destroy,
            ))),
            ..NodeBody::from_program(program)
        },
        mana_ability: false,
        keyword: None,
        equip: false,
    }))
}

#[test]
fn registrations_emit_two_abilities() {
    use super::{CompilePath, tests::probe_source};
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "{1}: Add {W}. If this ability has been activated four or more times this turn, sacrifice this creature at the beginning of the next end step.",
        "{R}: This creature gets +1/+0 until end of turn. If this ability has been activated four or more times this turn, sacrifice this creature at the beginning of the next end step.",
        "{T}: Choose target non-Wall creature the active player has controlled continuously since the beginning of the turn. That creature attacks this turn if able. Destroy it at the beginning of the next end step if it didn't attack this turn. Activate only during an opponent's turn, before attackers are declared.",
        "When this creature attacks or blocks, sacrifice it at end of combat.",
        "When this creature attacks or blocks, at end of combat, sacrifice it and it deals 5 damage to you.",
    ] {
        let source = probe_source("Creature", text);
        let (path, node) = grammar.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}");
        let node = node.unwrap();
        assert_eq!(node.abilities.len(), 2);
    }
}
