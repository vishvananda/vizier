//! Conditions that require binding the object before any change of zone.
use super::bindings::{Resolution, Scope};
use ir::{Condition, Instruction, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet};
use oracle_ir_grammar::model::ir;

/// Rule 701.8. The conditional reads the receipt of this destruction,
/// which stays empty if it was prevented or replaced by regeneration.
pub(super) fn destroyed_then(program: &ir::Program) -> Option<(&ObjectRef, bool, &ir::Program)> {
    let [
        Instruction::Effect {
            operation:
                Operation::Destroy {
                    objects: ObjectSet::One(destroyed),
                    regeneration,
                },
            result,
        },
        Instruction::If {
            condition:
                Condition::Compare {
                    left: ir::Expr::CountObjects(objects),
                    test:
                        ir::NumberTest::Compare {
                            comparison: ir::Comparison::Greater,
                            value: ir::Expr::Constant(0),
                        },
                },
            then,
            otherwise,
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    if result.0 == u32::MAX
        || !otherwise.instructions.is_empty()
        || !matches!(objects.as_ref(), ObjectSet::Transition { result: id, phase: ir::ObjectPhase::After } if id.0 == result.0)
    {
        return None;
    }
    Some((destroyed, *regeneration, then))
}

pub(super) fn source_destroyed_damage(program: &ir::Program) -> Option<(bool, i64)> {
    let (ObjectRef::Source, regeneration, then) = destroyed_then(program)? else {
        return None;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::DealDamage {
                    source: ObjectRef::Source,
                    recipients:
                        ir::Recipients::Players(PlayerSet::One(PlayerRef::AbilityController)),
                    amount: ir::Expr::Constant(amount @ 1..),
                    preventable: true,
                    additional,
                    rider: None,
                },
            ..
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    additional.is_empty().then_some((regeneration, *amount))
}

fn first(object: &ObjectRef) -> bool {
    matches!(
        object,
        ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    )
}

use super::frame::NodeBody;

pub(super) fn single_target(
    scope: &Scope,
    target: &crate::TargetSpec,
    program: &ir::Program,
) -> Option<NodeBody> {
    let resolution = scope.resolution;
    let bindings = &scope.bindings;
    if resolution == Resolution::Spell
        && scope.variable_x
        && let Some(body) = super::damage_payment::gain(target, program)
    {
        return Some(body);
    }
    if resolution == Resolution::Spell
        && scope.variable_x
        && let Some(body) = destruction_damage(scope, target, program)
    {
        return Some(body);
    }
    if (target.minimum, target.maximum) != (1, 1) {
        return None;
    }
    // The choice belongs to the rule application itself. Keep the target
    // on the trigger and ask the controller only when it resolves (603.5).
    if resolution == Resolution::Triggered
        && bindings.single_permanent_target()
        && let [
            Instruction::Optional {
                decider: PlayerRef::AbilityController,
                body,
            },
        ] = program.instructions.as_slice()
        && let [
            Instruction::Effect {
                operation:
                    Operation::Keyword {
                        actor: PlayerSet::One(PlayerRef::AbilityController),
                        action: ir::KeywordAction::Goad { object },
                    },
                ..
            },
        ] = body.instructions.as_slice()
        && first(object)
    {
        let mut resolution = NodeBody::from_program(
            crate::compiler_rule_effect_procedure::optional_target_program(
                vizier_rules::CapturedRuleKind::Goad,
                vizier_rules::DurationKind::Permanent,
            ),
        );
        resolution.keyword_actions.insert("Goad");
        return Some(resolution);
    }
    if resolution == Resolution::Spell
        && bindings.single_permanent_target()
        && bindings.first_target_type == Some(crate::PermanentType::Land)
    {
        return snow_land(program).map(NodeBody::from_program);
    }
    if resolution == Resolution::Activated
        && matches!(
            target.predicate,
            crate::TargetSpecPredicate::ZoneCards {
                zone: crate::AbilityZone::Graveyard,
                ..
            }
        )
    {
        return tapped_exile(program).map(NodeBody::from_program);
    }
    None
}

/// The check refers to the former permanent, as does the controller
/// receiving damage (608.2h). Read both before attempting destruction.
fn snow_land(program: &ir::Program) -> Option<vizier_rules::Program> {
    use crate::compiler_snow_land::{SnowLandRider, destroy_then_if_snow};
    let [
        Instruction::Effect {
            operation:
                Operation::Destroy {
                    objects: ObjectSet::One(destroyed),
                    regeneration,
                },
            ..
        },
        Instruction::If {
            condition: Condition::ObjectMatches { object, filter },
            then,
            otherwise,
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    if !first(destroyed)
        || !first(object)
        || !super::scoped::snow_land(filter)
        || !otherwise.instructions.is_empty()
    {
        return None;
    }
    let [Instruction::Effect { operation, .. }] = then.instructions.as_slice() else {
        return None;
    };
    let (rider, amount) = if let Operation::DealDamage {
        source: ObjectRef::Source,
        recipients: ir::Recipients::Players(PlayerSet::One(PlayerRef::ControllerOf(land))),
        amount: ir::Expr::Constant(n),
        preventable: true,
        rider: None,
        additional,
    } = operation
        && additional.is_empty()
        && first(land)
    {
        (SnowLandRider::Damage, *n)
    } else if let Operation::GainLife {
        players: PlayerSet::One(PlayerRef::AbilityController),
        amount: ir::Expr::Constant(n),
    } = operation
    {
        (SnowLandRider::Life, *n)
    } else {
        return None;
    };
    (amount > 0).then(|| destroy_then_if_snow(*regeneration, rider, amount))
}

/// The source supplies a separate object parameter alongside the announced
/// graveyard target. A single test guards both actions.
fn tapped_exile(program: &ir::Program) -> Option<vizier_rules::Program> {
    let [
        Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object: ObjectRef::Source,
                    filter: ir::ObjectFilter::Tapped,
                },
            then,
            otherwise,
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::One(object),
                    destination:
                        ir::MovementDestination::Exile {
                            visibility: ir::ExileVisibility::FaceUp,
                            arrival,
                        },
                    qualifiers,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::SetTapped {
                    objects: ObjectSet::One(ObjectRef::Source),
                    tapped: false,
                },
            ..
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    (otherwise.instructions.is_empty()
        && first(object)
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && qualifiers.is_empty())
    .then(crate::compiler_activated::tapped_exile_untap)
}

/// Turn replacements and untap restrictions are evaluated by the turn
/// procedure, never as a trigger after the step has started.
pub(super) fn turn_rule(
    condition: &Condition,
    then: &[ir::Ability],
) -> Option<super::static_ability::NodeStatic> {
    let Condition::ObjectMatches { object, filter } = condition else {
        return None;
    };
    let program = if matches!(object, ObjectRef::Source)
        && matches!(filter,ir::ObjectFilter::Not(excluded) if matches!(excluded.as_ref(),ir::ObjectFilter::Tapped))
        && let [
            ir::Ability::Static {
                kind: ir::StaticKind::Ordinary,
                affected: ir::EffectSubjects::Players(ir::PlayerSet::All),
                changes,
            },
        ] = then
    {
        untap_limit(
            &ir::PlayerSet::All,
            changes,
            crate::SourceTapCondition::Untapped,
        )?
    } else if matches!(object, ObjectRef::Source)
        && matches!(filter, ir::ObjectFilter::Tapped)
        && skip_turn(then)
    {
        crate::compiler_effects::constant_restriction_program(
            vec![],
            vizier_rules::RestrictionKind::OptionalSkipTurnWhileTapped,
        )
    } else {
        crate::compiler_static::static_untap_restriction_program(untap_subject(
            object, filter, then,
        )?)
    };
    Some(super::static_ability::NodeStatic {
        contribution: None,
        effects: vec![],
        program,
        zones: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    })
}

fn untap_subject(
    object: &ObjectRef,
    filter: &ir::ObjectFilter,
    then: &[ir::Ability],
) -> Option<crate::UntapRestrictionSubject> {
    use crate::UntapRestrictionSubject as Subject;
    let [
        ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Objects(ObjectSet::One(affected)),
            changes,
        },
    ] = then
    else {
        return None;
    };
    let [
        ir::Change::Rule(ir::RuleChange::UntapStep {
            players: PlayerSet::One(PlayerRef::ControllerOf(controller)),
            behavior: ir::UntapBehavior::Skip,
        }),
    ] = changes.as_slice()
    else {
        return None;
    };
    if !matches!(controller.as_ref(), ObjectRef::Affected) {
        return None;
    }
    let ir::ObjectFilter::History {
        event: ir::ObjectHistory::Attacked,
        window: ir::ObjectWindow::LastTurnOf(player),
    } = filter
    else {
        return None;
    };
    if matches!(
        (object, affected, player),
        (
            ObjectRef::Source,
            ObjectRef::Source,
            PlayerRef::AbilityController
        )
    ) {
        return Some(Subject::SourceIfAttackedDuringControllersLastTurn);
    }
    let attached = |object: &ObjectRef| matches!(object,ObjectRef::AttachedTo(source) if matches!(source.as_ref(),ObjectRef::Source));
    (attached(object) && attached(affected) && matches!(player,PlayerRef::ControllerOf(candidate) if matches!(candidate.as_ref(),ObjectRef::Candidate))).then_some(Subject::AttachedObjectIfAttackedDuringControllersLastTurn)
}

/// The cancellation is the cost of the optional action. Only the matching
/// payment receipt can authorize untapping the source (614.10).
fn skip_turn(then: &[ir::Ability]) -> bool {
    let [
        ir::Ability::Replacement {
            active: ir::ReplacementActive::Battlefield,
            event:
                ir::ReplacementEvent::Player {
                    event: ir::ReplacedPlayerEvent::BeginTurn,
                    players: PlayerSet::One(PlayerRef::AbilityController),
                },
            body,
        },
    ] = then
    else {
        return false;
    };
    let [
        Instruction::Effect {
            result,
            operation:
                Operation::PayCost {
                    player: PlayerRef::AbilityController,
                    cost,
                    optional: true,
                },
        },
        Instruction::If {
            condition: Condition::PaymentChosen(payment),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let [
        ir::CostPart::PlayerAction {
            player: PlayerRef::AbilityController,
            body: action,
        },
    ] = cost.parts.as_slice()
    else {
        return false;
    };
    result.0 == payment.0
        && otherwise.instructions.is_empty()
        && matches!(
            action.instructions.as_slice(),
            [Instruction::Effect {
                operation: Operation::ModifyEvent {
                    change: ir::EventChange::Cancel
                },
                ..
            }]
        )
        && matches!(
            then.instructions.as_slice(),
            [Instruction::Effect {
                operation: Operation::SetTapped {
                    objects: ObjectSet::One(ObjectRef::Source),
                    tapped: false
                },
                ..
            }]
        )
}

pub(super) fn untap_limit(
    players: &ir::PlayerSet,
    changes: &[ir::Change],
    tap: crate::SourceTapCondition,
) -> Option<vizier_rules::Program> {
    use vizier_content_magic::StaticPlayerReference as Players;
    let [
        ir::Change::PlayerRule(ir::PlayerRule::UntapLimit {
            permanents,
            amount: ir::Expr::Constant(amount),
        }),
    ] = changes
    else {
        return None;
    };
    let players = if matches!(players, ir::PlayerSet::All) {
        Players::EachPlayer
    } else if matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        Players::Opponents
    } else if matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        Players::SourceController
    } else {
        return None;
    };
    let maximum = u16::try_from(*amount).ok().filter(|amount| *amount > 0)?;
    Some(crate::compiler_static::untap_limit_program(
        untap_limited(permanents)?,
        players,
        maximum,
        tap,
    ))
}

/// Each permanent, a permanent type, or the nonbasic permanents of a type.
fn untap_limited(filter: &ir::ObjectFilter) -> Option<vizier_content_magic::UntapLimited> {
    let limited = |permanent_type, nonbasic| vizier_content_magic::UntapLimited {
        permanent_type,
        nonbasic,
    };
    if matches!(filter, ir::ObjectFilter::Any) {
        return Some(limited(None, false));
    }
    if let ir::ObjectFilter::CardType(kind) = filter {
        return Some(limited(
            Some(super::vocabulary::permanent_type(kind)?),
            false,
        ));
    }
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return None;
    };
    let [
        ir::ObjectFilter::CardType(kind),
        ir::ObjectFilter::Not(excluded),
    ] = parts.as_slice()
    else {
        return None;
    };
    let ir::ObjectFilter::Supertype(supertype) = excluded.as_ref() else {
        return None;
    };
    (super::vocabulary::supertype(supertype) == vizier_content_magic::Supertype::Basic)
        .then(|| super::vocabulary::permanent_type(kind))
        .flatten()
        .map(|kind| limited(Some(kind), true))
}

/// Count only actual battlefield-to-graveyard moves (rules 701.7 and
/// 614.6). The action takes the legal target set and reads the receipts
/// after destruction. The same land word must govern both clauses.
fn destruction_damage(
    scope: &Scope,
    target: &crate::TargetSpec,
    program: &ir::Program,
) -> Option<NodeBody> {
    use ir::{EventZone, Expr, ObjectFilter as Filter, Recipients};
    let crate::TargetSpecPredicate::PermanentSubtype(name) = &target.predicate else {
        return None;
    };
    let [
        Instruction::Effect {
            result,
            operation:
                Operation::Destroy {
                    objects: ObjectSet::Targets(slot),
                    regeneration: true,
                },
        },
        Instruction::Effect {
            operation:
                Operation::DealDamage {
                    source: ObjectRef::Source,
                    recipients: Recipients::Union(recipients),
                    amount: Expr::CountObjects(counted),
                    preventable: true,
                    rider: None,
                    additional,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let group = scope.bindings.group(slot.0)?;
    if target.count_binding != crate::TargetCountBinding::ExactlyChosenX
        || !target.distinct
        || !group.permanent
        || group.maximum != target.maximum
        || result.0 == u32::MAX
        || !additional.is_empty()
    {
        return None;
    }
    let ([
        Recipients::Objects(creatures),
        Recipients::Players(PlayerSet::All),
    ]
    | [
        Recipients::Players(PlayerSet::All),
        Recipients::Objects(creatures),
    ]) = recipients.as_slice()
    else {
        return None;
    };
    if !matches!(
        creatures,
        ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: Filter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
        }
    ) {
        return None;
    }
    let filter =
        super::selected_move::matching_departures(counted, result.0, &EventZone::Graveyard)?;
    let filter = if let Filter::AllOf(filters) = filter {
        let ([subtype, Filter::OwnedBy(PlayerSet::All)]
        | [Filter::OwnedBy(PlayerSet::All), subtype]) = filters.as_slice()
        else {
            return None;
        };
        subtype
    } else {
        filter
    };
    let Filter::Subtype(subtype) = filter else {
        return None;
    };
    if super::vocabulary::basic_land_type_name(subtype)? != name {
        return None;
    }
    Some(NodeBody::from_program(
        crate::compiler_damage::destruction_count_damage_program(group.maximum),
    ))
}
