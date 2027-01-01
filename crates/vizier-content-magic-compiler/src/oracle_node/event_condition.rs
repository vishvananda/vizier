//! A trigger event with a condition: "during your turn", "while ...". The
//! condition is part of the event, so it is tested once, as the event
//! happens, and not again at resolution (rules 603.2 and 603.2e).
//!
//! The ordinary event owner lowers the event and the intervening "if" owner
//! lowers the condition. The ability frame sees the event without its
//! condition and binds it as it binds a trigger that has an intervening "if".

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{Program, ProgramKind};

use super::condition_frame::{self, Frame};
use super::context::{Lowered, Lowering, NodeCapability};
use super::trigger::{self, NodeTrigger};
use crate::{
    AbilityZone, TriggerControllerScope, TriggerEventKind, TriggerObservationCondition,
    TriggerSpec, TriggerSubject,
};

/// The condition of each trigger of one ability, in printed order.
pub(super) type Held = Vec<Option<Box<Program>>>;

/// "Except the first one they draw in each of their draw steps". The usage
/// record of the draw says which draw that is, so the observer tests it.
fn except_first_draw(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    mut observed: NodeTrigger,
) -> Lowered<NodeTrigger> {
    for spec in std::iter::once(&mut observed.spec).chain(&mut observed.alternatives) {
        if spec.event != TriggerEventKind::DrawCard || spec.observation_condition.is_some() {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine("draw step exception on another observed event"),
            ));
        }
        spec.observation_condition =
            Some(crate::TriggerObservationCondition::ExceptFirstDrawOfDrawStep);
    }
    Ok(observed)
}

/// "While this card is in your graveyard" of a death that an ability
/// watches from that graveyard. The ability functions nowhere else (rule
/// 113.6), and a death looks back (rule 603.10a), so a card that arrives
/// with the dying creature does not see it. The condition adds no test.
fn stated_by_function_zone(condition: &ir::Condition, observed: &NodeTrigger) -> bool {
    matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::InZone(ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            }),
        }
    ) && std::iter::once(&observed.spec)
        .chain(&observed.alternatives)
        .all(|spec| {
            spec.event == TriggerEventKind::ZoneChange
                && spec.from_zone == Some(AbilityZone::Battlefield)
                && spec.subject != TriggerSubject::Source
        })
}

/// "When this creature dies while its power is 4 or greater": a departure of
/// the source looks back (rule 603.10a), and the last known source answers the
/// same as the event happens and as the ability resolves (rule 608.2h). So
/// the condition is the intervening "if" of the departure.
pub(super) fn of_departed_source<'a>(
    event: &'a ir::EventSpec,
    intervening: Option<&'a ir::Condition>,
) -> (&'a ir::EventSpec, Option<&'a ir::Condition>) {
    if intervening.is_none()
        && let ir::EventSpec::Filtered {
            event: inner,
            condition,
        } = event
        && matches!(
            condition,
            ir::Condition::ObjectMatches {
                object: ir::ObjectRef::Source,
                filter: ir::ObjectFilter::Property { .. },
            }
        )
        && source_departs(inner)
    {
        return (inner, Some(condition));
    }
    (event, intervening)
}

fn source_departs(event: &ir::EventSpec) -> bool {
    if let ir::EventSpec::AnyOf(events) = event {
        return !events.is_empty() && events.iter().all(source_departs);
    }
    matches!(
        event,
        ir::EventSpec::ZoneChange {
            from: Some(ir::EventZone::Battlefield),
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            ..
        }
    )
}

/// "Whenever all non-Wall creatures you control attack": a declaration of
/// your creatures, in which at least one described creature attacks and none
/// stays back. It is read once, as attackers are declared (rule 508.3).
pub(super) fn all_attack(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    described: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    let you = ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    let count = |attacking: ir::ObjectFilter, comparison, value| ir::Condition::Compare {
        left: ir::Expr::CountObjects(Box::new(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::AllOf(vec![described.clone(), attacking]),
        })),
        test: ir::NumberTest::Compare {
            comparison,
            value: ir::Expr::Constant(value),
        },
    };
    let condition = ir::Condition::AllOf(vec![
        count(
            ir::ObjectFilter::Attacking,
            ir::Comparison::GreaterOrEqual,
            1,
        ),
        count(
            ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::Attacking)),
            ir::Comparison::Equal,
            0,
        ),
    ]);
    let declaration = ir::EventSpec::Batch {
        event: Box::new(ir::EventSpec::Attack {
            attackers: ir::ObjectFilter::AllOf(vec![
                ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
                you,
            ]),
            by: None,
            defenders: ir::AttackDefenders::Any,
        }),
        per: ir::BatchPer::Whole,
        count: Some((ir::Comparison::GreaterOrEqual, ir::Expr::Constant(1))),
        including: None,
    };
    filtered(lowering, event, &declaration, &condition)
}

/// "Whenever a creature you control becomes tapped, if it is the first time":
/// what the condition states about the tapped permanent is part of the
/// description of the event, because the tap observer tests it as the event
/// happens.
fn described_taps(
    inner: &ir::EventSpec,
    condition: &ir::Condition,
) -> Option<(ir::EventSpec, ir::Condition)> {
    let ir::EventSpec::FirstForObjectEachTurn(counted) = inner else {
        return None;
    };
    let ir::EventSpec::Object {
        event: ir::ObjectEvent::BecomesTapped,
        objects: ir::ObjectFilter::Any,
    } = counted.as_ref()
    else {
        return None;
    };
    let ir::Condition::AllOf(parts) = condition else {
        return None;
    };
    let [
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::EventSubject,
            filter,
        },
        rest,
    ] = parts.as_slice()
    else {
        return None;
    };
    let described = ir::EventSpec::FirstForObjectEachTurn(Box::new(ir::EventSpec::Object {
        event: ir::ObjectEvent::BecomesTapped,
        objects: filter.clone(),
    }));
    Some((described, rest.clone()))
}

/// The same event with "their turn" in its players, for a first act of the
/// turn that only your own turn counts.
fn own_turn_first(inner: &ir::EventSpec, condition: &ir::Condition) -> Option<ir::EventSpec> {
    let you = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    if !matches!(
        condition,
        ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController)
    ) {
        return None;
    }
    let ir::EventSpec::FirstEachTurn(counted) = inner else {
        return None;
    };
    // "The first combat phase on your turn": a point of your own turn.
    if let ir::EventSpec::Turn {
        point,
        players: ir::PlayerSet::All,
    } = counted.as_ref()
    {
        return Some(ir::EventSpec::FirstEachTurn(Box::new(
            ir::EventSpec::Turn {
                point: point.clone(),
                players: you,
            },
        )));
    }
    let ir::EventSpec::Player {
        event,
        players,
        objects: None,
    } = counted.as_ref()
    else {
        return None;
    };
    matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    )
    .then(|| {
        ir::EventSpec::FirstEachTurn(Box::new(ir::EventSpec::Player {
            event: *event,
            players: ir::PlayerSet::Intersection(vec![
                you,
                ir::PlayerSet::One(ir::PlayerRef::Active),
            ]),
            objects: None,
        }))
    })
}

pub(super) fn filtered(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    inner: &ir::EventSpec,
    condition: &ir::Condition,
) -> Lowered<NodeTrigger> {
    // "For the first time during each of your turns": the count of the acts
    // of your own turn.
    if let Some(in_turn) = own_turn_first(inner, condition) {
        return lowering.field("event", |lowering| trigger::lower_event(lowering, &in_turn));
    }
    if let Some((described, rest)) = described_taps(inner, condition) {
        return filtered(lowering, event, &described, &rest);
    }
    let mut observed = lowering.field("event", |lowering| trigger::lower_event(lowering, inner))?;
    if let ir::Condition::Not(excepted) = condition
        && matches!(
            excepted.as_ref(),
            ir::Condition::FirstDrawInOwnDrawStep(ir::PlayerRef::EventSubject)
        )
    {
        return except_first_draw(lowering, condition, observed);
    }
    if lowering.graveyard_only() && stated_by_function_zone(condition, &observed) {
        return Ok(observed);
    }
    let mut attacking_source = true;
    let mut any_time = true;
    for spec in std::iter::once(&observed.spec).chain(&observed.alternatives) {
        admit(lowering, event, spec)?;
        attacking_source &= spec.event == TriggerEventKind::AttackersDeclared
            && spec.additional_events.is_empty()
            && spec.subject == TriggerSubject::Source;
        any_time &= reads_after_event(spec) || keeps_source_counters(condition, spec);
    }
    // A departure looks back (rule 603.10a), and a cast is observed while its
    // costs can still change the game. There, only facts that neither changes.
    if !any_time && !unchanged_by_event(condition) {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("state condition at a look-back, cast or tap event"),
        ));
    }
    let frame = Frame {
        slot: "event condition",
        general: true,
        // The observer of an event that it reads afterwards supplies the
        // source, live on the battlefield as the event happens.
        source: any_time,
        subject_is_source: attacking_source,
        step_player: false,
        event_object: false,
        event_object_present: false,
        live: attacking_source,
        event_spell: false,
        source_attacked: attacking_source,
    };
    // "During their turn" of an event that only you can cause is your turn.
    // The condition then reads no value of the event.
    let own = std::iter::once(&observed.spec)
        .chain(&observed.alternatives)
        .all(|spec| {
            spec.controller_scope == TriggerControllerScope::SourceController
                && matches!(
                    spec.event,
                    TriggerEventKind::LifeGain
                        | TriggerEventKind::LifeChange
                        | TriggerEventKind::DrawCard
                )
        });
    let yours = ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController);
    let condition = if own
        && matches!(
            condition,
            ir::Condition::PlayerIsActive(ir::PlayerRef::EventSubject)
        ) {
        &yours
    } else {
        condition
    };
    let that_player = super::event_player::supplied(&observed);
    // "Whenever you roll a 4 or higher": the test reads the number of the act.
    let number = matches!(
        observed.spec.event,
        TriggerEventKind::PlayerAction(action) if action.has_amount()
    ) && matches!(
        condition,
        ir::Condition::Compare {
            left: ir::Expr::EventAmount,
            ..
        }
    );
    let damage = observed.spec.event == TriggerEventKind::Damage;
    let mut program = lowering.field("condition", |lowering| {
        if damage || number {
            condition_frame::lower_with_event_amount(lowering, condition, frame)
        } else if that_player {
            condition_frame::lower_with_event_player(lowering, condition, frame)
        } else {
            condition_frame::lower(lowering, condition, frame)
        }
    })?;
    program.kind = ProgramKind::TriggerEventCondition;
    for spec in std::iter::once(&mut observed.spec).chain(&mut observed.alternatives) {
        attach(spec, Box::new(program.clone()));
    }
    Ok(observed)
}

/// A state trigger whose state needs a program (rule 603.8). The state is the
/// event, so resolution does not test it again.
pub(super) fn state(lowering: &mut Lowering, condition: &ir::Condition) -> Lowered<NodeTrigger> {
    let frame = Frame {
        slot: "event condition",
        general: true,
        source: true,
        subject_is_source: false,
        step_player: false,
        event_object: false,
        event_object_present: false,
        live: false,
        event_spell: false,
        source_attacked: false,
    };
    let mut program = lowering.field("condition", |lowering| {
        condition_frame::lower(lowering, condition, frame)
    })?;
    program.kind = ProgramKind::TriggerEventCondition;
    let mut observed = trigger::spec(TriggerEventKind::StateTrigger, TriggerSubject::Any);
    observed.controller_scope = TriggerControllerScope::SourceController;
    attach(&mut observed, Box::new(program));
    Ok(NodeTrigger::single(observed, true))
}

/// Only an event whose observer tests the condition. Another observer would
/// lose the condition or never fire.
fn admit(lowering: &mut Lowering, event: &ir::EventSpec, spec: &TriggerSpec) -> Lowered<()> {
    let observed = std::iter::once(spec.event)
        .chain(spec.additional_events.iter().copied())
        .all(|kind| {
            matches!(
                kind,
                TriggerEventKind::ZoneChange
                    | TriggerEventKind::SpellCast
                    | TriggerEventKind::SpellCopied
                    | TriggerEventKind::DrawCard
                    | TriggerEventKind::LifeGain
                    | TriggerEventKind::LifeChange
                    | TriggerEventKind::AttackersDeclared
                    | TriggerEventKind::BecomesBlocking
                    | TriggerEventKind::BecomesBlocked
                    | TriggerEventKind::PermanentTapped
                    | TriggerEventKind::BecomesUntapped
                    | TriggerEventKind::AbilityActivated
                    | TriggerEventKind::StepOrPhase
                    // Each creature pays for one permanent (702.122b,
                    // 702.171c). The boundary tests the condition of the
                    // turn while the resolution retains that permanent.
                    | TriggerEventKind::ObjectAct(
                        vizier_content_magic::ObjectAct::Crews
                            | vizier_content_magic::ObjectAct::Saddles
                    )
                    | TriggerEventKind::PlayerAction(_)
            ) || kind == TriggerEventKind::Damage && damage_amount_observer(spec.subject)
        })
        // The attached and paired attack observers do not test a program.
        && (spec.event != TriggerEventKind::AttackersDeclared
            || matches!(
                spec.subject,
                TriggerSubject::Source | TriggerSubject::Any | TriggerSubject::SimultaneousMatching
            ))
        // The described-subject block observer does not test a program.
        && (!std::iter::once(spec.event)
            .chain(spec.additional_events.iter().copied())
            .any(|kind| {
                matches!(
                    kind,
                    TriggerEventKind::BecomesBlocking | TriggerEventKind::BecomesBlocked
                )
            })
            || matches!(
                spec.subject,
                TriggerSubject::Source | TriggerSubject::AttachedObject
            ));
    if !observed {
        return Err(lowering.refuse(
            "EventSpec",
            event,
            NodeCapability::Engine("program condition at this event observer"),
        ));
    }
    // These observations are read by their own observer contract, which
    // admits no program beside them.
    // The tap observer reads the first tap before it tests the condition.
    let first_tap = spec.event == TriggerEventKind::PermanentTapped
        && spec.observation_condition == Some(TriggerObservationCondition::FirstForObjectThisTurn);
    let combines = first_tap
        || (spec.intervening_condition.is_none()
            && !matches!(
                spec.observation_condition,
                Some(
                    TriggerObservationCondition::AtEvent { .. }
                        | TriggerObservationCondition::OnceEachTurn(_)
                        | TriggerObservationCondition::UseLimit(..)
                        | TriggerObservationCondition::OnlyOnceEachTurn
                        | TriggerObservationCondition::HauntedCreatureDies
                        | TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(_)
                        | TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(_)
                        | TriggerObservationCondition::DeclaredAttackers { .. }
                        | TriggerObservationCondition::CounterTotalReaches(_)
                        | TriggerObservationCondition::LifeLostExactly(_)
                        | TriggerObservationCondition::LeavesWithoutDying
                        | TriggerObservationCondition::OriginNotBattlefield
                        | TriggerObservationCondition::CausedByOpponent
                        | TriggerObservationCondition::CausedByOpponentToOwnZone
                        | TriggerObservationCondition::FirstAttackThisTurn
                        | TriggerObservationCondition::FirstForObjectThisTurn
                        | TriggerObservationCondition::CountersBy(_)
                        | TriggerObservationCondition::Exploited
                )
            ));
    if !combines {
        return Err(lowering.refuse(
            "EventSpec",
            event,
            NodeCapability::Engine("program condition beside this observation"),
        ));
    }
    Ok(())
}

/// The damage observers that store the amount of the hit for a program that
/// reads it (rule 120.4).
fn damage_amount_observer(subject: TriggerSubject) -> bool {
    matches!(
        subject,
        TriggerSubject::MatchingDamage(_)
            | TriggerSubject::Source
            | TriggerSubject::SourceCombatDamage
            | TriggerSubject::DamageRecipientSource
            | TriggerSubject::DamageRecipientController
    )
}

/// Whether the event's observer reads the state that follows the event: an
/// entry, a cast, a draw, a life change or an attack declaration.
fn reads_after_event(spec: &TriggerSpec) -> bool {
    std::iter::once(spec.event)
        .chain(spec.additional_events.iter().copied())
        .all(|kind| {
            matches!(
                kind,
                TriggerEventKind::DrawCard
                    // A spell is cast when its costs are paid (rule 601.2i).
                    | TriggerEventKind::SpellCast
                    | TriggerEventKind::LifeGain
                    | TriggerEventKind::LifeChange
                    | TriggerEventKind::AttackersDeclared
                    | TriggerEventKind::BecomesBlocking
                    | TriggerEventKind::BecomesBlocked
                    // A step begins before any of its triggers (rule 603.6).
                    | TriggerEventKind::StepOrPhase
            ) || (kind == TriggerEventKind::ZoneChange
                && spec.to_zone == Some(AbilityZone::Battlefield)
                && spec.from_zone != Some(AbilityZone::Battlefield))
        })
}

/// "While it has a -1/-1 counter on it" of a tap, or of cards that arrive
/// in a graveyard from anywhere. Neither event changes the counters of the
/// source, and neither looks back (rule 603.10), so the observer reads them
/// from the permanent as it is.
fn keeps_source_counters(condition: &ir::Condition, spec: &TriggerSpec) -> bool {
    matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::Counters { .. },
        }
    ) && spec.additional_events.is_empty()
        && (spec.event == TriggerEventKind::PermanentTapped
            || spec.event == TriggerEventKind::ZoneChange
                && spec.from_zone.is_none()
                && spec.to_zone == Some(AbilityZone::Graveyard))
}

/// Whose turn and which part of it, whether it is night, and who holds a
/// designation.
fn unchanged_by_event(condition: &ir::Condition) -> bool {
    if let ir::Condition::Not(inner) = condition {
        return unchanged_by_event(inner);
    }
    if let ir::Condition::AllOf(parts) | ir::Condition::AnyOf(parts) = condition {
        return parts.iter().all(unchanged_by_event);
    }
    if let ir::Condition::ExistsPlayer { condition, .. } = condition {
        return unchanged_by_event(condition);
    }
    matches!(
        condition,
        ir::Condition::Compare {
            left: ir::Expr::EventAmount,
            test: ir::NumberTest::Compare {
                value: ir::Expr::Constant(_),
                ..
            },
        } | ir::Condition::PlayerIsActive(_)
            | ir::Condition::Window(_)
            | ir::Condition::ItsNight
            | ir::Condition::PlayerState {
                state: ir::PlayerState::Monarch | ir::PlayerState::CitysBlessing,
                ..
            }
    )
}

pub(super) fn attach(spec: &mut TriggerSpec, condition: Box<Program>) {
    let observation = spec.observation_condition.take().map(Box::new);
    spec.observation_condition = Some(TriggerObservationCondition::AtEvent {
        condition,
        observation,
    });
}

pub(super) fn take(spec: &mut TriggerSpec) -> Option<Box<Program>> {
    let Some(TriggerObservationCondition::AtEvent {
        condition,
        observation,
    }) = spec
        .observation_condition
        .take_if(|held| matches!(held, TriggerObservationCondition::AtEvent { .. }))
    else {
        return None;
    };
    spec.observation_condition = observation.map(|inner| *inner);
    Some(condition)
}

/// Whether no condition of the events reads a value of its event.
pub(super) fn reads_no_value(held: &Held) -> bool {
    held.iter().flatten().all(|program| {
        !vizier_content_magic::reads_event_values(program)
            && program
                .parameters
                .iter()
                .all(|parameter| parameter.value_type != vizier_rules::ValueType::Int)
    })
}

/// Take the event conditions off while the frame binds the event.
pub(super) fn detach(trigger: Option<&mut NodeTrigger>) -> Option<Held> {
    let trigger = trigger?;
    let held: Held = std::iter::once(&mut trigger.spec)
        .chain(&mut trigger.alternatives)
        .map(take)
        .gather();
    held.iter().any(Option::is_some).then_some(held)
}

/// The observer of a revealed first draw reads no condition as the card is
/// drawn, so a trigger with one would never be answered.
fn reveal_reads_a_condition(spec: &TriggerSpec, event_condition: bool) -> bool {
    spec.event == TriggerEventKind::PlayerAction(crate::PlayerAction::RevealFirstDraw)
        && (event_condition || spec.observation_condition.is_some())
}

/// Put the event conditions back on the bound trigger.
pub(super) fn restore(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &mut NodeTrigger,
    held: Option<Held>,
) -> Lowered<()> {
    if std::iter::once(&trigger.spec)
        .chain(&trigger.alternatives)
        .any(|spec| reveal_reads_a_condition(spec, held.is_some()))
    {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("condition read as a first draw is revealed"),
        ));
    }
    let Some(held) = held else {
        return Ok(());
    };
    if let ir::Ability::Triggered { event, limits, .. } = ability {
        // A use limit must be spent after the condition is tested. The tap
        // observer and the queue do so with the values of the event. Another
        // observer can test only a fact of the turn that needs none, which no
        // event changes.
        let tests_first = std::iter::once(&trigger.spec)
            .chain(&trigger.alternatives)
            .all(|spec| {
                (matches!(
                    spec.event,
                    TriggerEventKind::PermanentTapped | TriggerEventKind::BecomesUntapped
                ) || spec.event.admits_limit_when_queued())
                    && spec.additional_events.is_empty()
            });
        let reads_the_turn = matches!(event, ir::EventSpec::Filtered { condition, .. }
            if unchanged_by_event(condition))
            && std::iter::once(&trigger.spec)
                .chain(&trigger.alternatives)
                .all(|spec| spec.event.tests_turn_condition_first())
            && held
                .iter()
                .flatten()
                .all(|program| program.captures.is_empty());
        if !tests_first && (limits.total.is_some() || limits.per_turn.is_some() && !reads_the_turn)
        {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Engine("use limit on an event condition"),
            ));
        }
    }
    for (spec, condition) in std::iter::once(&mut trigger.spec)
        .chain(&mut trigger.alternatives)
        .zip(held)
    {
        if let Some(condition) = condition {
            attach(spec, condition);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crew_and_saddle_refuse_a_guard_that_payment_can_change() {
        for event in [ir::PairEvent::Crews, ir::PairEvent::Saddles] {
            let pair = ir::EventSpec::Pair {
                event,
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
                others: ir::ObjectFilter::Any,
            };
            let filtered = |condition| ir::EventSpec::Filtered {
                event: Box::new(pair.clone()),
                condition,
            };
            let main = filtered(ir::Condition::Window(ir::TurnWindow::MainPhase));
            assert!(trigger::lower_event(&mut Lowering::default(), &main).is_ok());
            let tapped = filtered(ir::Condition::ObjectMatches {
                object: ir::ObjectRef::Source,
                filter: ir::ObjectFilter::Tapped,
            });
            assert!(trigger::lower_event(&mut Lowering::default(), &tapped).is_err());
        }
    }

    #[test]
    fn a_revealed_first_draw_takes_no_condition_of_its_event() {
        let mut spec = trigger::spec(
            TriggerEventKind::PlayerAction(crate::PlayerAction::RevealFirstDraw),
            TriggerSubject::Any,
        );
        assert!(!reveal_reads_a_condition(&spec, false));
        assert!(reveal_reads_a_condition(&spec, true));
        spec.observation_condition = Some(TriggerObservationCondition::OnlyOnceEachTurn);
        assert!(reveal_reads_a_condition(&spec, false));
        spec.event = TriggerEventKind::DrawCard;
        assert!(!reveal_reads_a_condition(&spec, true));
    }
}
