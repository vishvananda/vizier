//! Owner of `ir::ActivationLimits`: when and how often the ability may be
//! activated (rule 602.5) and who may activate it (rule 602.2).

use std::borrow::Cow;

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{IntegerComparison, Program};

use super::condition_frame::{self, Frame};
use super::context::{Lowered, Lowering, NodeCapability, Refused};
use super::{activation_cost, vocabulary};
use crate::{
    ActivationAuthority, ActivationCondition, ActivationConditionValue, ActivationCostAdjustment,
    ActivationObjectCount, ActivationTiming, ActivationTracking, TriggerStep,
};

const TYPE: &str = "ActivationLimits";
const CONDITION: &str = "activation condition";

/// The restrictions an activation records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeLimits {
    pub timing: ActivationTiming,
    pub conditions: Vec<ActivationCondition>,
    /// The read-only program of a condition that no fixed form states.
    pub condition_program: Option<Program>,
    pub graveyard_subtype: Option<String>,
    pub tracking: ActivationTracking,
    pub authority: ActivationAuthority,
    /// Must be discharged by a payment that taps this same attachment.
    pub attached_untapped: bool,
    /// The ability's own change to its generic mana cost.
    pub cost_adjustment: Option<ActivationCostAdjustment<Program>>,
    /// "Spend only black mana on X": the kinds of mana that pay the X of the
    /// activation cost (rule 601.2h).
    pub x_mana: Option<crate::ManaKindSet>,
}

/// The activation's timing, conditions, tracking and activators. An
/// activated keyword and a modifier the catalog has no field for are
/// refused with the slot that holds each.
///
/// A timing restriction is checked as the ability is activated (rule
/// 602.5b), before its costs are paid. "Once each turn" counts activations,
/// whether or not they resolve (rule 602.5d). Without "each turn", the
/// limit is per object: a new object is a new object (rule 400.7).
pub fn lower_limits(lowering: &mut Lowering, limits: &ir::ActivationLimits) -> Lowered<NodeLimits> {
    let ir::ActivationLimits {
        once,
        once_each_turn,
        sorcery,
        condition,
        activators,
        keyword,
        modifiers,
    } = limits;
    let refuse = |lowering: &mut Lowering, slot| {
        Err(lowering.refuse(TYPE, limits, NodeCapability::Slot(slot)))
    };
    if *once && *once_each_turn {
        return refuse(lowering, "activation limits");
    }
    let mut authority = match activators {
        None => ActivationAuthority::Controller,
        Some(ir::PlayerSet::All) => ActivationAuthority::AnyPlayer,
        Some(_) => return refuse(lowering, "activators"),
    };
    let mut maximum = None;
    let mut snow_maximum = None;
    let mut cost_adjustment = None;
    let mut x_mana = None;
    let mut as_an_instant = false;
    match modifiers.as_slice() {
        [] => {}
        [
            ir::Change::ActivationRule(ir::ActivationRule::RestrictMana {
                portion: ir::ManaCostPortion::X,
                color: Some(color),
            }),
        ] => {
            let kind = lowering.field("modifiers", |lowering| {
                vocabulary::mana_kind(lowering, color)
            })?;
            x_mana = Some(crate::ManaKindSet::from_kinds([kind]));
        }
        // "You" in the amount or the condition is the activating player, so
        // only the controller may activate the ability.
        [
            ir::Change::ActivationRule(ir::ActivationRule::Cost {
                modifier,
                condition,
            }),
        ] if activators.is_none() => {
            cost_adjustment = Some(lowering.field("modifiers", |lowering| {
                activation_cost::lower(lowering, modifier, condition.as_ref())
            })?);
        }
        [
            ir::Change::ActivationRule(ir::ActivationRule::OnlyBy(ir::PlayerSet::OpponentsOf(
                ir::PlayerRef::AbilityController,
            ))),
        ] if activators.is_none() => {
            authority = ActivationAuthority::OpponentsOfSourceController;
        }
        [
            ir::Change::ActivationRule(ir::ActivationRule::OnlyBy(ir::PlayerSet::One(
                ir::PlayerRef::ControllerOf(object),
            ))),
        ] if activators.is_none() && super::activation::attached_cost_object(lowering, object) => {
            authority = ActivationAuthority::AttachedController;
        }
        [
            ir::Change::ActivationRule(ir::ActivationRule::OnlyBy(ir::PlayerSet::One(
                ir::PlayerRef::OwnerOf(object),
            ))),
        ] if activators.is_none() && matches!(object.as_ref(), ir::ObjectRef::Source) => {
            authority = ActivationAuthority::SourceOwner;
        }
        [ir::Change::ActivationRule(ir::ActivationRule::MaxPerTurn(ir::Expr::Constant(count)))]
            if !*once && !*once_each_turn =>
        {
            maximum = u32::try_from(*count).ok().filter(|count| *count > 0);
            if maximum.is_none() {
                return Err(unheld(lowering, limits, modifiers));
            }
        }
        [
            ir::Change::ActivationRule(ir::ActivationRule::MaxPerTurn(ir::Expr::CountObjects(
                objects,
            ))),
        ] if !*once && !*once_each_turn && activators.is_none() => {
            snow_maximum = snow_basic_land(objects);
            if snow_maximum.is_none() {
                return Err(unheld(lowering, limits, modifiers));
            }
        }
        // No other window combines with it.
        [ir::Change::ActivationRule(ir::ActivationRule::AnyTimeOfInstant)]
            if !*sorcery && condition.is_none() && keyword.is_none() =>
        {
            as_an_instant = true;
        }
        _ => return Err(unheld(lowering, limits, modifiers)),
    }
    let attached = condition.as_ref().and_then(attached_condition);
    let graveyard_subtype = condition.as_ref().and_then(graveyard_subtype);
    if graveyard_subtype.is_some() && authority != ActivationAuthority::Controller {
        return refuse(lowering, "activation condition controller");
    }
    let (mut timing, mut conditions, condition_program) = match condition {
        None => (
            if *sorcery {
                ActivationTiming::Sorcery
            } else {
                ActivationTiming::Any
            },
            Vec::new(),
            None,
        ),
        Some(_) if graveyard_subtype.is_some() => (
            if *sorcery {
                ActivationTiming::Sorcery
            } else {
                ActivationTiming::Any
            },
            Vec::new(),
            None,
        ),
        Some(_) if attached.is_some() => (
            if *sorcery {
                ActivationTiming::Sorcery
            } else {
                ActivationTiming::Any
            },
            attached.as_ref().unwrap().1.clone(),
            None,
        ),
        Some(condition) => lower_condition(lowering, limits, condition, *sorcery)?,
    };
    if as_an_instant {
        timing = ActivationTiming::Instant;
    }
    // This timing tests the activator's upkeep; the AST names the ability
    // controller. They coincide only for controller-only activations.
    if authority != ActivationAuthority::Controller
        && matches!(
            condition,
            Some(ir::Condition::PlayerState {
                player: ir::PlayerRef::AbilityController,
                state: ir::PlayerState::InTheirUpkeep,
            })
        )
    {
        return refuse(lowering, "activation condition controller");
    }
    if authority != ActivationAuthority::Controller
        && timing == ActivationTiming::ContinuouslyControlledSinceTurnStart
    {
        return refuse(lowering, "activation condition controller");
    }
    // These runtime conditions observe the activator. The AST requires
    // the ability controller, so another activation authority is unsafe.
    if authority != ActivationAuthority::Controller
        && conditions.iter().any(|condition| {
            matches!(
                condition.value,
                crate::ActivationConditionValue::ActivatorObjectCount(_)
                    | crate::ActivationConditionValue::ActivatorHandSize
                    | crate::ActivationConditionValue::ActivatorHasCitysBlessing
                    | crate::ActivationConditionValue::ActivatorCreatureTotalPower
                    | crate::ActivationConditionValue::ActivatorDistinctCreaturePowerCount
                    | crate::ActivationConditionValue::CreatureCardsAboveSource
                    | crate::ActivationConditionValue::ActivatorControlsCreaturePowerAtLeast(_)
                    | crate::ActivationConditionValue::ActivatorControlsCreatureWithFlying
                    | crate::ActivationConditionValue::ActivatorControlsSnowMountain
                    | crate::ActivationConditionValue::ActivatorAttackedThisTurn
                    | crate::ActivationConditionValue::ActivatorSpellsCastThisTurn(_)
                    | crate::ActivationConditionValue::ActivatorGraveyardCardTypes
                    | crate::ActivationConditionValue::MaximumOpponentPoison
            )
        })
    {
        return refuse(lowering, "activation condition controller");
    }
    let tracking = match keyword {
        Some(ir::ActivatedKeyword::Forecast)
            if *once_each_turn
                && !*once
                && !*sorcery
                && activators.is_none()
                && modifiers.is_empty()
                && (condition.is_none()
                    || matches!(
                        condition,
                        Some(ir::Condition::PlayerState {
                            player: ir::PlayerRef::AbilityController,
                            state: ir::PlayerState::InTheirUpkeep,
                        })
                    )) =>
        {
            timing = ActivationTiming::during_step(TriggerStep::Upkeep, true);
            ActivationTracking::OnceEachTurn
        }
        Some(ir::ActivatedKeyword::Exhaust) if *once => ActivationTracking::Exhaust,
        Some(ir::ActivatedKeyword::PowerUp) if *once => ActivationTracking::PowerUp,
        Some(ir::ActivatedKeyword::Boast)
            if *once_each_turn
                && !*sorcery
                && activators.is_none()
                && condition.is_none()
                && modifiers.is_empty() =>
        {
            conditions.push(boast_condition());
            ActivationTracking::OnceEachTurn
        }
        Some(
            ir::ActivatedKeyword::Exhaust
            | ir::ActivatedKeyword::PowerUp
            | ir::ActivatedKeyword::Boast
            | ir::ActivatedKeyword::Forecast,
        ) => {
            return refuse(lowering, "activated keyword");
        }
        None if *once_each_turn => ActivationTracking::OnceEachTurn,
        None if *once => ActivationTracking::OncePerObject,
        None => snow_maximum.map_or_else(
            || maximum.map_or(ActivationTracking::None, ActivationTracking::AtMostEachTurn),
            ActivationTracking::AtMostEachTurnByControlledSnowBasicLand,
        ),
    };
    Ok(NodeLimits {
        timing,
        conditions,
        condition_program,
        graveyard_subtype,
        tracking,
        authority,
        attached_untapped: attached.is_some_and(|(untapped, _)| untapped),
        cost_adjustment,
        x_mana,
    })
}

/// The untapped predicate can be represented only by a matching tap payment.
/// Keep that obligation until activation composes the cost and limits.
fn attached_condition(condition: &ir::Condition) -> Option<(bool, Vec<ActivationCondition>)> {
    use ir::ObjectFilter as Filter;
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::AttachedTo(source),
        filter,
    } = condition
    else {
        return None;
    };
    if !matches!(source.as_ref(), ir::ObjectRef::Source) {
        return None;
    }
    let untapped = |filter: &Filter| matches!(filter, Filter::Not(inner) if matches!(inner.as_ref(), Filter::Tapped));
    if untapped(filter) {
        return Some((true, Vec::new()));
    }
    let white = |filter: &Filter| matches!(filter, Filter::Color(ir::ManaColor::White));
    let needs_untapped = if white(filter) {
        false
    } else if let Filter::AllOf(parts) = filter {
        let [a, b] = parts.as_slice() else {
            return None;
        };
        if !(untapped(a) && white(b) || white(a) && untapped(b)) {
            return None;
        }
        true
    } else {
        return None;
    };
    Some((
        needs_untapped,
        vec![ActivationCondition {
            value: ActivationConditionValue::AttachedObjectIsWhite,
            comparison: IntegerComparison::GreaterThanOrEqual,
            operand: 1,
        }],
    ))
}

/// Boast requires this incarnation to have attacked this turn (702.142a).
pub(crate) fn boast_condition() -> ActivationCondition {
    ActivationCondition {
        value: ActivationConditionValue::SourceAttackedThisTurn,
        comparison: IntegerComparison::GreaterThanOrEqual,
        operand: 1,
    }
}

type LoweredCondition = (ActivationTiming, Vec<ActivationCondition>, Option<Program>);

/// A condition checked as the ability is activated: a window of the turn, a
/// fact with a fixed form, or else a condition program. A window replaces the
/// timing, so it cannot combine with "only as a sorcery".
fn lower_condition(
    lowering: &mut Lowering,
    limits: &ir::ActivationLimits,
    condition: &ir::Condition,
    sorcery: bool,
) -> Lowered<LoweredCondition> {
    if !sorcery && let Some((timing, guard)) = guarded_condition(condition) {
        return Ok((timing, vec![guard], None));
    }
    if !sorcery && let Some(timing) = attack_timing(condition) {
        return Ok((timing, Vec::new(), None));
    }
    if !sorcery
        && matches!(
            condition,
            ir::Condition::ObjectMatches {
                object: ir::ObjectRef::Source,
                filter: ir::ObjectFilter::State(ir::ObjectState::ControlledSinceMostRecentTurn),
            }
        )
    {
        return Ok((
            ActivationTiming::ContinuouslyControlledSinceTurnStart,
            Vec::new(),
            None,
        ));
    }
    let base = if sorcery {
        ActivationTiming::Sorcery
    } else {
        ActivationTiming::Any
    };
    if let Some(fact) = fixed_form(condition) {
        return Ok((base, vec![fact], None));
    }
    let window = if let Some(timing) = step_window(condition) {
        Some(timing)
    } else if matches!(condition, ir::Condition::AllOf(parts) if matches!(parts.as_slice(),
        [ir::Condition::Window(ir::TurnWindow::BeforeAttackersDeclared), ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController)]
        | [ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController), ir::Condition::Window(ir::TurnWindow::BeforeAttackersDeclared)]))
    {
        Some(ActivationTiming::ActivatorTurnBeforeAttackers)
    } else if matches!(
        condition,
        ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController)
    ) {
        Some(ActivationTiming::ControllerTurn)
    } else {
        None
    };
    if let Some(timing) = window {
        if sorcery {
            return Err(lowering.refuse(
                TYPE,
                limits,
                NodeCapability::Engine("activation condition of this form"),
            ));
        }
        return Ok((timing, Vec::new(), None));
    }
    let (timing, rest) = match split_window(condition) {
        Some(_) if sorcery => {
            return Err(lowering.refuse(
                TYPE,
                limits,
                NodeCapability::Engine("activation condition of this form"),
            ));
        }
        Some((timing, rest)) => (timing, Cow::Owned(rest)),
        None => (base, Cow::Borrowed(condition)),
    };
    if let Some(fact) = fixed_form(&rest) {
        return Ok((timing, vec![fact], None));
    }
    let program = condition_program(lowering, limits, &rest)?;
    Ok((timing, vec![program_holds()], Some(program)))
}

/// Refuse a change that the catalog activation cannot hold, by what the
/// engine would need for it.
fn unheld(
    lowering: &mut Lowering,
    limits: &ir::ActivationLimits,
    modifiers: &[ir::Change],
) -> Refused {
    use ir::ActivationRule as Rule;
    let gap = match modifiers {
        [ir::Change::ActivationRule(rule)] => match rule {
            Rule::XNotZero | Rule::XAtMost(_) | Rule::XIs(_) => "a bound on the X of an activation",
            Rule::AnyTimeOfInstant => "a mana ability that a payment cannot activate",
            Rule::RestrictMana { .. } => "a mana restriction on an ability",
            Rule::ManaInstead(_) => "a second mana production of an ability",
            Rule::CantBeCopied => "an ability that cannot be copied",
            Rule::OnlyBy(_) => "this set of activators",
            Rule::MaxPerTurn(_) => "this number of activations each turn",
            Rule::Cost { .. } => "a cost change with other activators",
        },
        _ => "this combination of activation changes",
    };
    lowering.refuse(TYPE, limits, NodeCapability::Engine(gap))
}

/// The marker that an ability keeps its condition as a program.
pub(super) const fn program_holds() -> ActivationCondition {
    ActivationCondition {
        value: ActivationConditionValue::AbilityConditionProgram,
        comparison: IntegerComparison::GreaterThanOrEqual,
        operand: 1,
    }
}

/// A fact that the catalog states without a program.
fn fixed_form(condition: &ir::Condition) -> Option<ActivationCondition> {
    object_count(condition)
        .or_else(|| fixed_condition(condition))
        .or_else(|| activation_fact(condition))
        .or_else(|| snow_mountain_condition(condition))
        .or_else(|| distinct_powers(condition))
        .or_else(|| super::activation::activation_condition::lower(condition))
        .or_else(|| crate::activation_creature_total_power::lower(condition))
}

/// One window of the turn that an existing timing states.
fn step_window(condition: &ir::Condition) -> Option<ActivationTiming> {
    if matches!(
        condition,
        ir::Condition::PlayerState {
            player: ir::PlayerRef::AbilityController,
            state: ir::PlayerState::InTheirUpkeep,
        }
    ) {
        return Some(ActivationTiming::during_step(TriggerStep::Upkeep, true));
    }
    let ir::Condition::Window(window) = condition else {
        return None;
    };
    match window {
        ir::TurnWindow::Combat => Some(ActivationTiming::Combat),
        ir::TurnWindow::DeclareBlockers => Some(ActivationTiming::during_step(
            TriggerStep::DeclareBlockers,
            false,
        )),
        ir::TurnWindow::EndOfCombatStep => Some(ActivationTiming::during_step(
            TriggerStep::EndOfCombat,
            false,
        )),
        ir::TurnWindow::Upkeep => Some(ActivationTiming::during_step(TriggerStep::Upkeep, false)),
        ir::TurnWindow::BeforeAttackersDeclared => Some(ActivationTiming::BeforeAttackers),
        ir::TurnWindow::EndStep
        | ir::TurnWindow::BeforeCombatDamage
        | ir::TurnWindow::DeclareAttackers
        | ir::TurnWindow::BeforeBlockersDeclared
        | ir::TurnWindow::FirstCombat
        | ir::TurnWindow::AfterBlockersDeclared
        | ir::TurnWindow::MainPhase
        | ir::TurnWindow::BeforeCombat
        | ir::TurnWindow::AfterCombat
        | ir::TurnWindow::BeforeEndOfCombatStep
        | ir::TurnWindow::BeforeEndStep
        | ir::TurnWindow::AfterUpkeep
        | ir::TurnWindow::BeforeFirstCombat
        | ir::TurnWindow::UntapStep
        | ir::TurnWindow::DrawStep
        | ir::TurnWindow::FirstEndStep
        | ir::TurnWindow::ExtraTurn => None,
    }
}

/// "Only during <window> and only if <condition>": the window that a timing
/// states, and the other parts of the conjunction.
fn split_window(condition: &ir::Condition) -> Option<(ActivationTiming, ir::Condition)> {
    let ir::Condition::AllOf(parts) = condition else {
        return None;
    };
    let mut window = None;
    let mut rest = Vec::new();
    for part in parts {
        if let Some(timing) = step_window(part) {
            if window.replace(timing).is_some() {
                return None;
            }
        } else {
            rest.push(part.clone());
        }
    }
    let rest = if rest.len() > 1 {
        ir::Condition::AllOf(rest)
    } else {
        rest.pop()?
    };
    Some((window?, rest))
}

/// The condition as a read-only program of the ability, run for the
/// activating player, who is its "you" (rules 109.5 and 602.2a). The program
/// is asked only as the ability is activated (rule 602.5b).
fn condition_program(
    lowering: &mut Lowering,
    limits: &ir::ActivationLimits,
    condition: &ir::Condition,
) -> Lowered<Program> {
    let mut hidden = HiddenCardRead(false);
    condition.walk(&mut hidden);
    if hidden.0 {
        return Err(lowering.refuse(
            TYPE,
            limits,
            NodeCapability::Engine("activation condition of this form"),
        ));
    }
    let lowered = lowering.field("condition", |lowering| {
        condition_frame::lower(
            lowering,
            condition,
            Frame {
                slot: CONDITION,
                general: true,
                source: true,
                subject_is_source: false,
                step_player: false,
                event_object: false,
                event_object_present: false,
                // The ability is activated only from the zone its source is
                // in, so the source is read as it is now.
                live: true,
                event_spell: false,
                source_attacked: false,
            },
        )
    });
    // The frame names what it cannot lower; the limits stay refused too.
    lowered.inspect_err(|_| {
        lowering.refuse(
            TYPE,
            limits,
            NodeCapability::Engine("activation condition of this form"),
        );
    })
}

/// Whether a condition asks about the characteristics of cards that its
/// activator may not see. Offering or withholding the activation would then
/// tell them about those cards. A count of all the cards is public.
pub(super) struct HiddenCardRead(pub(super) bool);

impl Visitor for HiddenCardRead {
    fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
        // "The top card of your library" (rule 401.3).
        self.0 |= super::object_test::top_of_library(object).is_some();
        true
    }

    fn object_set(&mut self, set: &ir::ObjectSet) -> bool {
        if let ir::ObjectSet::Zone { scope, filter, .. } = set
            && !matches!(filter, ir::ObjectFilter::Any)
        {
            let (zone, own) = match scope {
                ir::ZoneScope::Shared(zone) => (zone, false),
                ir::ZoneScope::Players { zone, players } => (
                    zone,
                    matches!(
                        players,
                        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
                    ),
                ),
            };
            if matches!(zone, ir::EventZone::Library) || matches!(zone, ir::EventZone::Hand) && !own
            {
                self.0 = true;
            }
        }
        true
    }
}

/// These inputs are read during activation (602.5). Keep source state,
/// activator history, and events observed across the whole game distinct.
fn activation_fact(condition: &ir::Condition) -> Option<ActivationCondition> {
    use ActivationConditionValue as Value;
    use ir::{Condition, EventSpec, Expr, ObjectFilter as F, ObjectRef, PlayerRef, PlayerSet};
    use oracle_ir_grammar::model::mtg_types::CardType;
    let minimum = |value, operand| {
        Some(ActivationCondition {
            value,
            comparison: IntegerComparison::GreaterThanOrEqual,
            operand,
        })
    };
    if let Some(threshold) = super::flow::opponent_counter_threshold(condition)
        && threshold.counter == crate::CounterKind::Poison
    {
        return minimum(Value::MaximumOpponentPoison, i64::from(threshold.count));
    }
    if let Condition::ObjectMatches {
        object: ObjectRef::Source,
        filter,
    } = condition
    {
        return if matches!(filter, F::Attacking) {
            minimum(Value::SourceIsAttacking, 1)
        } else if let F::Property {
            property: ir::Property::Power,
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::GreaterOrEqual,
                    value: Expr::Constant(power),
                },
        } = filter
        {
            minimum(Value::SourcePower, *power)
        } else {
            None
        };
    }
    let Condition::Compare {
        left,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(n),
            },
    } = condition
    else {
        return None;
    };
    if *n <= 0 {
        return None;
    }
    if let Expr::CountDistinct {
        objects,
        property: ir::DistinctProperty::CardTypes,
    } = left
        && matches!(
            objects.as_ref(),
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    zone: ir::EventZone::Graveyard,
                    players: PlayerSet::One(PlayerRef::AbilityController)
                },
                kind: ir::ObjectKind::Card,
                filter: F::Any,
            }
        )
    {
        return minimum(Value::ActivatorGraveyardCardTypes, *n);
    }
    match super::turn_history::turn_history(left)? {
        EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            players: PlayerSet::One(PlayerRef::AbilityController),
            spells,
        } => {
            let qualifier = if matches!(spells, F::Any) {
                None
            } else {
                Some(super::filter::cast_qualifier(spells)?)
            };
            minimum(Value::ActivatorSpellsCastThisTurn(qualifier), *n)
        }
        EventSpec::ZoneChange {
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Graveyard,
            objects: F::CardType(CardType::Creature),
        } if *n == 1 => minimum(Value::CreaturesDiedThisTurn, 1),
        EventSpec::Player {
            event: ir::PlayerEvent::Attacks,
            objects: None,
            players: PlayerSet::One(PlayerRef::AbilityController),
        } if *n == 1 => minimum(Value::ActivatorAttackedThisTurn, 1),
        EventSpec::Activated { .. }
        | EventSpec::Discard { .. }
        | EventSpec::ZoneChange { .. }
        | EventSpec::Object { .. }
        | EventSpec::Spell { .. }
        | EventSpec::Turn { .. }
        | EventSpec::Damage(_)
        | EventSpec::State { .. }
        | EventSpec::AnyOf(_)
        | EventSpec::Filtered { .. }
        | EventSpec::SagaChapter(_)
        | EventSpec::Primitive { .. }
        | EventSpec::FirstEachTurn(_)
        | EventSpec::Player { .. }
        | EventSpec::NthEachTurn { .. }
        | EventSpec::Pair { .. }
        | EventSpec::BecomesTarget { .. }
        | EventSpec::Attack { .. }
        | EventSpec::Batch { .. }
        | EventSpec::Counters { .. }
        | EventSpec::ClassLevel { .. }
        | EventSpec::FirstForObjectEachTurn(_)
        | EventSpec::FirstEachGame(_)
        | EventSpec::Caused { .. }
        | EventSpec::ZoneChangeFromElsewhere { .. }
        | EventSpec::NthCounter { .. }
        | EventSpec::AttackUnblocked { .. }
        | EventSpec::AllAttack(_)
        | EventSpec::OntoStack(_)
        | EventSpec::Resolves(_)
        | EventSpec::CausesTrigger { .. }
        | EventSpec::ExploresCard { .. }
        | EventSpec::TappedForManaOf { .. }
        | EventSpec::ManaAdded { .. }
        | EventSpec::TargetsChosen { .. }
        | EventSpec::ControlChanges { .. }
        | EventSpec::CountersOnPlayer { .. }
        | EventSpec::AttacksWith { .. }
        | EventSpec::AttacksAsGroup { .. }
        | EventSpec::SpellTargeting { .. }
        | EventSpec::SpellOrActivation { .. }
        | EventSpec::PaysToActivate { .. }
        | EventSpec::ObjectBecomes(_)
        | EventSpec::WhileActivating { .. }
        | EventSpec::StateWithPlayer { .. }
        | EventSpec::WithOtherObject { .. }
        | EventSpec::OptionalCostUnpaid { .. } => None,
    }
}

/// The catalog counts snow Mountains controlled by the activator.
fn snow_mountain_condition(condition: &ir::Condition) -> Option<ActivationCondition> {
    use ir::{
        Comparison, EventZone, Expr, NumberTest, ObjectFilter as F, ObjectKind, ObjectSet,
        PlayerRef, PlayerSet, ZoneScope,
    };
    let ir::Condition::Compare {
        left: Expr::CountObjects(objects),
        test:
            NumberTest::Compare {
                comparison: Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    let ObjectSet::Zone {
        kind: ObjectKind::Permanent,
        scope:
            ZoneScope::Players {
                zone: EventZone::Battlefield,
                players: PlayerSet::One(PlayerRef::AbilityController),
            },
        filter: F::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    if filters.len() != 2
        || !filters.iter().any(|filter| {
            matches!(
                filter,
                F::Subtype(oracle_ir_grammar::model::mtg_types::SubType::Mountain)
            )
        })
        || !filters.iter().any(|filter| {
            matches!(
                filter,
                F::Supertype(oracle_ir_grammar::model::mtg_types::SuperType::Snow)
            )
        })
    {
        return None;
    }
    Some(ActivationCondition {
        value: ActivationConditionValue::ActivatorControlsSnowMountain,
        comparison: IntegerComparison::GreaterThanOrEqual,
        operand: 1,
    })
}

/// "Activate only if you control three or more artifacts" and "...if you
/// have no cards in your graveyard": a count of the activator's own
/// objects, compared as the ability is activated.
fn object_count(condition: &ir::Condition) -> Option<ActivationCondition> {
    let (test, negated) = if let ir::Condition::Not(test) = condition {
        (test.as_ref(), true)
    } else {
        (condition, false)
    };
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(operand),
            },
    } = test
    else {
        return None;
    };
    let count = counted_objects(objects)?;
    let (comparison, operand) = if negated {
        if *operand != 1 {
            return None;
        }
        (IntegerComparison::Equal, 0)
    } else {
        (IntegerComparison::GreaterThanOrEqual, *operand)
    };
    count
        .accepts_bound(comparison, operand)
        .then_some(ActivationCondition {
            value: ActivationConditionValue::ActivatorObjectCount(count),
            comparison,
            operand,
        })
}

/// The objects an activation condition counts: the activator's graveyard, or
/// the permanents they control of a card type, basic land type, color
/// or the snow supertype.
fn counted_objects(objects: &ir::ObjectSet) -> Option<ActivationObjectCount> {
    use ir::{EventZone, ObjectFilter, ObjectKind, PlayerRef, PlayerSet, ZoneScope};
    let ir::ObjectSet::Zone {
        scope,
        kind,
        filter,
    } = objects
    else {
        return None;
    };
    let filter = match (scope, kind) {
        (
            ZoneScope::Players {
                zone: EventZone::Graveyard,
                players: PlayerSet::One(PlayerRef::AbilityController),
            },
            ObjectKind::Card,
        ) => {
            return matches!(filter, ObjectFilter::Any)
                .then_some(ActivationObjectCount::GraveyardCards);
        }
        (
            ZoneScope::Players {
                zone: EventZone::Battlefield,
                players: PlayerSet::One(PlayerRef::AbilityController),
            },
            ObjectKind::Permanent,
        ) => filter,
        (ZoneScope::Shared(EventZone::Battlefield), ObjectKind::Permanent) => {
            let ObjectFilter::AllOf(filters) = filter else {
                return None;
            };
            let ([ObjectFilter::ControlledBy(controller), filter]
            | [filter, ObjectFilter::ControlledBy(controller)]) = filters.as_slice()
            else {
                return None;
            };
            matches!(controller, PlayerSet::One(PlayerRef::AbilityController)).then_some(filter)?
        }
        _ => return None,
    };
    if let ObjectFilter::CardType(kind) = filter {
        vocabulary::permanent_type(kind).map(ActivationObjectCount::ControlledCardType)
    } else if matches!(filter, ObjectFilter::Subtype(_) | ObjectFilter::AnyOf(_)) {
        let alternatives = if let ObjectFilter::AnyOf(filters) = filter {
            filters.as_slice()
        } else {
            std::slice::from_ref(filter)
        };
        let mut mask = 0;
        for filter in alternatives {
            let ObjectFilter::Subtype(subtype) = filter else {
                return None;
            };
            let name = vocabulary::basic_land_type_name(subtype)?;
            mask |= crate::BasicLandType::ALL
                .into_iter()
                .find(|kind| kind.oracle_name() == name)?
                .runtime_bit();
        }
        Some(ActivationObjectCount::ControlledLandTypes(mask))
    } else if let ObjectFilter::Supertype(supertype) = filter {
        matches!(
            supertype,
            oracle_ir_grammar::model::mtg_types::SuperType::Snow
        )
        .then_some(ActivationObjectCount::ControlledSnowPermanents)
    } else if let ObjectFilter::Color(color) = filter {
        match color {
            ir::ManaColor::White => Some(crate::ManaColor::White),
            ir::ManaColor::Blue => Some(crate::ManaColor::Blue),
            ir::ManaColor::Black => Some(crate::ManaColor::Black),
            ir::ManaColor::Red => Some(crate::ManaColor::Red),
            ir::ManaColor::Green => Some(crate::ManaColor::Green),
            ir::ManaColor::Colorless | ir::ManaColor::Chosen => None,
        }
        .map(ActivationObjectCount::ControlledColor)
    } else {
        None
    }
}

/// A fact about the activator or the source, checked at activation.
fn fixed_condition(condition: &ir::Condition) -> Option<ActivationCondition> {
    use ir::{EventZone, Expr, ObjectFilter as Filter, PlayerRef, PlayerSet, ZoneScope};
    if matches!(
        condition,
        ir::Condition::PlayerState {
            player: PlayerRef::AbilityController,
            state: ir::PlayerState::CitysBlessing,
        }
    ) {
        return Some(ActivationCondition {
            value: ActivationConditionValue::ActivatorHasCitysBlessing,
            comparison: IntegerComparison::GreaterThanOrEqual,
            operand: 1,
        });
    }
    let (value, comparison, count) = if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter:
            Filter::Counters {
                kind: Some(kind),
                comparison,
                value: Expr::Constant(count),
            },
    } = condition
    {
        (
            ActivationConditionValue::SourceCounterCount(vocabulary::resolved_counter(kind)?),
            comparison,
            count,
        )
    } else if let ir::Condition::Compare {
        left: Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison,
                value: Expr::Constant(count),
            },
    } = condition
        && matches!(
            objects.as_ref(),
            ir::ObjectSet::Zone {
                scope: ZoneScope::Players {
                    zone: EventZone::Hand,
                    players: PlayerSet::One(PlayerRef::AbilityController),
                },
                kind: ir::ObjectKind::Card,
                filter: Filter::Any,
            }
        )
    {
        (
            ActivationConditionValue::ActivatorHandSize,
            comparison,
            count,
        )
    } else {
        return None;
    };
    (*count >= 0).then_some(ActivationCondition {
        value,
        comparison: super::search_quality::integer_comparison(comparison)?,
        operand: *count,
    })
}

pub(crate) fn attack_timing(condition: &ir::Condition) -> Option<ActivationTiming> {
    use ir::{Condition, PlayerRef, PlayerSet, TurnWindow};
    if matches!(
        condition,
        Condition::Window(TurnWindow::BeforeAttackersDeclared)
    ) {
        return Some(ActivationTiming::BeforeAttackers);
    }
    let Condition::AllOf(parts) = condition else {
        return None;
    };
    let ([
        Condition::Window(TurnWindow::BeforeAttackersDeclared),
        opponent,
    ]
    | [
        opponent,
        Condition::Window(TurnWindow::BeforeAttackersDeclared),
    ]) = parts.as_slice()
    else {
        return None;
    };
    let Condition::ExistsPlayer {
        players: PlayerSet::OpponentsOf(PlayerRef::AbilityController),
        binding,
        condition,
    } = opponent
    else {
        return None;
    };
    matches!(condition.as_ref(), Condition::PlayerIsActive(PlayerRef::Bound(player))
                if player.0 == binding.0)
    .then_some(ActivationTiming::OpponentTurnBeforeAttackers)
}

// Only the runtime's exact snow-basic-land count is representable.
fn snow_basic_land(objects: &ir::ObjectSet) -> Option<crate::BasicLandType> {
    use ir::{
        EventZone, ObjectFilter as F, ObjectKind, ObjectSet, PlayerRef, PlayerSet, ZoneScope,
    };
    let ObjectSet::Zone {
        kind: ObjectKind::Permanent,
        scope: ZoneScope::Shared(EventZone::Battlefield),
        filter: F::AllOf(filters),
    } = objects
    else {
        return None;
    };
    if filters.len() != 3
        || !filters.iter().any(|f| {
            matches!(
                f,
                F::Supertype(oracle_ir_grammar::model::mtg_types::SuperType::Snow)
            )
        })
        || !filters.iter().any(|f| {
            matches!(
                f,
                F::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
    {
        return None;
    }
    let subtype = filters.iter().find_map(|f| {
        if let F::Subtype(subtype) = f {
            Some(subtype)
        } else {
            None
        }
    })?;
    let name = vocabulary::basic_land_type_name(subtype)?;
    crate::BasicLandType::ALL
        .into_iter()
        .find(|land| land.oracle_name() == name)
}

fn distinct_powers(condition: &ir::Condition) -> Option<ActivationCondition> {
    use ir::{
        EventZone, ObjectFilter as F, ObjectKind, ObjectSet, PlayerRef, PlayerSet, ZoneScope,
    };
    let ir::Condition::Compare {
        left:
            ir::Expr::CountDistinct {
                objects,
                property: ir::DistinctProperty::Powers,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(count),
            },
    } = condition
    else {
        return None;
    };
    let ObjectSet::Zone {
        kind: ObjectKind::Permanent,
        scope: ZoneScope::Shared(EventZone::Battlefield),
        filter: F::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    if *count < 0
        || filters.len() != 2
        || !filters.iter().any(|f| {
            matches!(
                f,
                F::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature)
            )
        })
        || !filters.iter().any(|f| {
            matches!(
                f,
                F::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
    {
        return None;
    }
    Some(ActivationCondition {
        value: ActivationConditionValue::ActivatorDistinctCreaturePowerCount,
        comparison: IntegerComparison::GreaterThanOrEqual,
        operand: *count,
    })
}

fn guarded_condition(condition: &ir::Condition) -> Option<(ActivationTiming, ActivationCondition)> {
    use ir::{Condition, ObjectFilter as F};
    let Condition::AllOf(parts) = condition else {
        return None;
    };
    let [first, second] = parts.as_slice() else {
        return None;
    };
    for (window, guard) in [(first, second), (second, first)] {
        if matches!(
            window,
            Condition::PlayerState {
                player: ir::PlayerRef::AbilityController,
                state: ir::PlayerState::InTheirUpkeep
            }
        ) && let Some(amount) = super::ordered_return::creatures_above_source(guard)
        {
            return Some((
                ActivationTiming::during_step(TriggerStep::Upkeep, true),
                ActivationCondition {
                    value: ActivationConditionValue::CreatureCardsAboveSource,
                    comparison: IntegerComparison::GreaterThanOrEqual,
                    operand: amount,
                },
            ));
        }
        let (positive, guard) = if let Condition::Not(inner) = guard {
            (false, inner.as_ref())
        } else {
            (true, guard)
        };
        let Condition::Compare {
            left: ir::Expr::CountObjects(objects),
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::GreaterOrEqual,
                    value: ir::Expr::Constant(1),
                },
        } = guard
        else {
            continue;
        };
        if positive
            && matches!(window, Condition::Window(ir::TurnWindow::DeclareBlockers))
            && matches!(objects.as_ref(), ir::ObjectSet::Matching { objects, filter: F::BlockingObject(ir::ObjectRef::Source) } if matches!(objects.as_ref(), ir::ObjectSet::Zone { scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield), kind: ir::ObjectKind::Permanent, filter: F::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature) }))
        {
            return Some((
                ActivationTiming::during_step(TriggerStep::DeclareBlockers, false),
                ActivationCondition {
                    value: ActivationConditionValue::SourceIsBlocked,
                    comparison: IntegerComparison::GreaterThanOrEqual,
                    operand: 1,
                },
            ));
        }
        if matches!(window, Condition::Window(ir::TurnWindow::Combat))
            && matches!(objects.as_ref(), ir::ObjectSet::Zone { scope: ir::ZoneScope::Players { zone: ir::EventZone::Battlefield, players: ir::PlayerSet::One(ir::PlayerRef::DefendingPlayer) }, kind: ir::ObjectKind::Permanent, filter: F::AllOf(filters) } if filters.len() == 2 && filters.iter().any(|f| matches!(f, F::CardType(oracle_ir_grammar::model::mtg_types::CardType::Land))) && filters.iter().any(|f| matches!(f, F::Supertype(oracle_ir_grammar::model::mtg_types::SuperType::Snow))))
        {
            return Some((
                ActivationTiming::Combat,
                ActivationCondition {
                    value: ActivationConditionValue::DefendingPlayerControlsSnowLand,
                    comparison: if positive {
                        IntegerComparison::GreaterThanOrEqual
                    } else {
                        IntegerComparison::Equal
                    },
                    operand: i64::from(positive),
                },
            ));
        }
    }
    None
}

fn graveyard_subtype(condition: &ir::Condition) -> Option<String> {
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Subtype(subtype),
    } = objects.as_ref()
    else {
        return None;
    };
    Some(vocabulary::creature_type_name(subtype)?.to_owned())
}

#[test]
fn controller_upkeep_requires_controller_activation_authority() {
    let mut limits = ir::ActivationLimits {
        once: false,
        once_each_turn: false,
        sorcery: false,
        condition: Some(ir::Condition::PlayerState {
            player: ir::PlayerRef::AbilityController,
            state: ir::PlayerState::InTheirUpkeep,
        }),
        activators: None,
        keyword: None,
        modifiers: vec![],
    };
    let result = lower_limits(&mut Lowering::default(), &limits).unwrap();
    assert_eq!(
        result.timing,
        ActivationTiming::during_step(TriggerStep::Upkeep, true)
    );
    limits.activators = Some(ir::PlayerSet::All);
    assert!(lower_limits(&mut Lowering::default(), &limits).is_err());
    limits.activators = None;
    limits.condition = Some(ir::Condition::PlayerState {
        player: ir::PlayerRef::Active,
        state: ir::PlayerState::InTheirUpkeep,
    });
    // Any player's upkeep is no timing of the controller, but a condition.
    let any = lower_limits(&mut Lowering::default(), &limits).unwrap();
    assert_eq!(any.timing, ActivationTiming::Any);
    assert_eq!(any.conditions.len(), 1);
}
