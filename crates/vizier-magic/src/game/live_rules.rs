//! A rule that a resolving spell or ability states for each permanent that a
//! predicate describes, such as "creatures can't block this turn" or "lands
//! that player controls don't untap" (rule 611.2c). The rule changes no
//! characteristic, so it names no object: the effect keeps its contribution,
//! which holds the predicate, and the values that the predicate names. Each
//! reader asks about one permanent at the time of its own rules question.
//!
//! Work for one question: one pass over the effects, and one test of each
//! predicate, whose atoms the catalog bounds.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::EngineFault;
use super::evaluator::{PredicateInput, ProgramCapture, ProgramCaptureValue, predicate_holds};
use super::query::RulesQuery;
use crate::state::{
    DefenderRef, Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference,
    ObjectRole, RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource, TargetRef, TypedValue,
};
use vizier_content_magic::{MatchingOperand, ProgramId, StaticOperation, decode_static_operation};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{CombatCharge, CombatTax, LiveRule, LiveWindow, ProhibitedAct};

/// The effect's program is the contribution that holds the predicate.
pub(super) const LIVE_RULE: RuleTag = RuleTag(509_001);

/// The value a creation captured under `tag`.
fn captured_value(captures: &[ProgramCapture], tag: u16) -> Result<TypedValue, EngineFault> {
    let value = captures
        .iter()
        .find(|capture| capture.tag == tag)
        .map(|capture| &capture.value)
        .ok_or(EngineFault::Characteristics)?;
    match value {
        ProgramCaptureValue::Target(TargetRef::Player(player)) => Ok(TypedValue::Player(*player)),
        ProgramCaptureValue::Target(TargetRef::Object(object)) => {
            Ok(TypedValue::Object(ObjectReference::Live(*object)))
        }
        ProgramCaptureValue::Object(object) => Ok(TypedValue::Object(object.clone())),
        ProgramCaptureValue::Int(number) => {
            Ok(TypedValue::Integer(vizier_core::CheckedI64::new(*number)))
        }
        ProgramCaptureValue::Target(TargetRef::Team(_)) => Err(EngineFault::UnsupportedTeamTarget),
        ProgramCaptureValue::CreatureType(subtype) => Ok(TypedValue::CreatureType(*subtype)),
        ProgramCaptureValue::Ability(_)
        | ProgramCaptureValue::ObjectSet(_)
        | ProgramCaptureValue::Color(_)
        | ProgramCaptureValue::CardName(_)
        | ProgramCaptureValue::BasicLandType(_) => Err(EngineFault::Characteristics),
    }
}

pub(super) fn effect(
    engine: RulesQuery<'_>,
    id: EffectId,
    source: &ObjectReference,
    controller: PlayerId,
    contribution: ProgramId,
    (value_captures, captures): (&[u16], &[ProgramCapture]),
) -> Result<MagicEventKind, EngineFault> {
    let values = value_captures
        .iter()
        .map(|tag| captured_value(captures, *tag))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(source.clone()),
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration: Duration::Permanent,
        program: contribution,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Restriction,
            query: LIVE_RULE,
            predicate: None,
            priority: 0,
        }),
        captured: values,
    })))
}

/// The deadline of a rule that ends with an untap step of a player whom
/// the creation names. `None` for each other contribution, which keeps the
/// deadline that its resolution requested.
pub(super) fn window_deadline(
    engine: RulesQuery<'_>,
    operation: &StaticOperation,
    captures: &[ProgramCapture],
) -> Result<Option<Duration>, EngineFault> {
    let StaticOperation::RuleMatching {
        value_captures,
        act: ProhibitedAct::Live(_, window),
        ..
    } = operation
    else {
        return Ok(None);
    };
    // Rule 502.3: the untap step is over when the upkeep begins.
    let (position, step) = match window {
        LiveWindow::Lasting => return Ok(None),
        LiveWindow::ControllerUntapStep => (0, crate::state::StepKind::Upkeep),
        LiveWindow::NamedPlayerUntapStep => (1, crate::state::StepKind::Upkeep),
        LiveWindow::NamedPlayerCombat => (1, crate::state::StepKind::EndOfCombat),
    };
    let tag = *value_captures
        .get(position)
        .ok_or(EngineFault::Characteristics)?;
    let TypedValue::Player(player) = captured_value(captures, tag)? else {
        return Err(EngineFault::Characteristics);
    };
    let turn = &engine.active_flow().turn;
    // The combat of this turn is the next one while it is ahead. A combat
    // phase that is under way is not.
    let created_during = if *window == LiveWindow::NamedPlayerCombat
        && turn.player.active() == Some(player)
        && matches!(
            turn.phase,
            crate::state::PhaseKind::Beginning | crate::state::PhaseKind::PrecombatMain
        ) {
        crate::state::TurnId(turn.turn.0.saturating_sub(1))
    } else {
        turn.turn
    };
    Ok(Some(Duration::UntilNextStep {
        game: engine.address().game,
        flow: engine.active_flow_id(),
        player,
        step,
        created_during,
    }))
}

/// Whether the rule applies at this point of its effect's duration.
/// `untapping` names the player of an untap step that is planned before its
/// turn is the active one.
fn in_window(
    engine: RulesQuery<'_>,
    window: LiveWindow,
    effect: &EffectState,
    untapping: Option<PlayerId>,
) -> bool {
    let position = match window {
        LiveWindow::Lasting => return true,
        LiveWindow::ControllerUntapStep => 0,
        LiveWindow::NamedPlayerUntapStep => 1,
        // The combat that was under way as the effect began is not bound.
        LiveWindow::NamedPlayerCombat => {
            let Duration::UntilNextStep { created_during, .. } = effect.duration else {
                return false;
            };
            if engine.active_flow().turn.turn <= created_during {
                return false;
            }
            1
        }
    };
    let active = untapping.or_else(|| engine.active_flow().turn.player.active());
    matches!(
        effect.captured.get(position),
        Some(TypedValue::Player(player)) if active == Some(*player)
    )
}

/// The acts of the active live rules that bind `object`, each with the
/// controller of its effect. `wants` drops the other acts before their
/// predicates run. A "can't block" that cannot be read forbids the block.
fn binding_acts<'a>(
    engine: RulesQuery<'a>,
    object: ObjectId,
    untapping: Option<PlayerId>,
    wants: impl Fn(ProhibitedAct) -> bool + 'a,
) -> impl Iterator<Item = (ProhibitedAct, &'a EffectState)> + 'a {
    // Each live rule describes permanents, so it binds no spell or card
    // with the described qualities (rule 110.1).
    (engine.has_effects()
        && engine
            .object(object)
            .is_some_and(|state| matches!(state.role, ObjectRole::Permanent(_))))
    .then(|| engine.effects())
    .into_iter()
    .flatten()
    .filter_map(move |(_, effect)| {
        if !matches!(&effect.kind, EffectKind::Query(value)
            if value.kind == RuleQueryKind::Restriction && value.query == LIVE_RULE)
            || !engine.duration_active(&effect.duration)
        {
            return None;
        }
        let operation = engine
            .pack
            .catalog()
            .program(effect.program)
            .and_then(|program| decode_static_operation(program).ok());
        let Some(StaticOperation::RuleMatching {
            act,
            members,
            operands,
            ..
        }) = operation
        else {
            return wants(ProhibitedAct::Block).then_some((ProhibitedAct::Block, effect));
        };
        if !wants(act) {
            return None;
        }
        if let ProhibitedAct::Live(_, window) = act
            && !in_window(engine, window, effect, untapping)
        {
            return None;
        }
        describes(engine, &members, &operands, &effect.captured, object).then_some((act, effect))
    })
}

/// A predicate that cannot be read describes the object, so a restriction
/// stays in force.
fn describes(
    engine: RulesQuery<'_>,
    members: &vizier_rules::ObjectPredicate,
    operands: &[MatchingOperand],
    captured: &[TypedValue],
    object: ObjectId,
) -> bool {
    let Some(inputs) = operands
        .iter()
        .map(|operand| match operand {
            MatchingOperand::Subtype(word) => Some(PredicateInput::SubtypeName(word)),
            MatchingOperand::Captured(position) => match captured.get(*position)? {
                TypedValue::Player(player) => Some(PredicateInput::Player(*player)),
                TypedValue::Object(reference) => Some(PredicateInput::Object(reference)),
                TypedValue::Integer(number) => Some(PredicateInput::Int(number.get())),
                TypedValue::CreatureType(subtype) => Some(PredicateInput::Subtype(*subtype)),
                TypedValue::Bool(_)
                | TypedValue::Component(_)
                | TypedValue::AbilityDefinition(_)
                | TypedValue::BasicLandType(_)
                | TypedValue::CardDefinition(_)
                | TypedValue::CardName(_)
                | TypedValue::CardType(_)
                | TypedValue::Color(_)
                | TypedValue::KeywordAbility(_)
                | TypedValue::Rule(_) => None,
            },
        })
        .collect::<Option<Vec<_>>>()
    else {
        return true;
    };
    predicate_holds(
        &engine,
        &ObjectReference::Live(object),
        members,
        &inputs,
        &[],
    )
    .unwrap_or(true)
}

/// Whether an active "can't block" describes the blocker (rule 509.1b).
pub(super) fn prohibits_block<'a>(engine: impl Into<RulesQuery<'a>>, blocker: ObjectId) -> bool {
    binding_acts(engine.into(), blocker, None, |act| {
        act == ProhibitedAct::Block
    })
    .next()
    .is_some()
}

/// Whether an active live rule of this kind binds the object now.
pub(super) fn binds<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    rule: LiveRule,
) -> bool {
    requirements(engine, object, move |found| found == rule)
        .next()
        .is_some()
}

/// Whether a live rule keeps the object tapped in the untap step of `player`
/// (rule 502.3).
pub(super) fn keeps_tapped<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    player: PlayerId,
) -> bool {
    binding_acts(engine.into(), object, Some(player), |act| {
        matches!(act, ProhibitedAct::Live(LiveRule::DoesNotUntap, _))
    })
    .next()
    .is_some()
}

/// Whether a live rule of one untap step of `player` keeps the object tapped
/// in that step. A lasting rule binds only the step of the object's own
/// controller, so it has no part here (rule 502.3).
pub(super) fn keeps_tapped_in_named_step<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    player: PlayerId,
) -> bool {
    binding_acts(engine.into(), object, Some(player), |act| {
        matches!(
            act,
            ProhibitedAct::Live(
                LiveRule::DoesNotUntap,
                LiveWindow::ControllerUntapStep | LiveWindow::NamedPlayerUntapStep
            )
        )
    })
    .next()
    .is_some()
}

/// Each active live rule of the wanted kinds that binds the object, with the
/// controller of its effect. Each one is a separate requirement (rules 508.1d
/// and 509.1c).
pub(super) fn requirements<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    wanted: impl Fn(LiveRule) -> bool + 'a,
) -> impl Iterator<Item = (LiveRule, Option<PlayerId>)> + 'a {
    binding_acts(
        engine.into(),
        object,
        None,
        move |act| matches!(act, ProhibitedAct::Live(rule, _) if wanted(rule)),
    )
    .filter_map(|(act, effect)| {
        if let ProhibitedAct::Live(rule, _) = act {
            Some((rule, effect.controller))
        } else {
            None
        }
    })
}

/// Each active rule that keeps spells of some colors from targeting the
/// object: the color bits, whether it names only opponents, and the
/// controller of its effect.
pub(super) fn colored_spell_bans<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
) -> impl Iterator<Item = (u8, bool, Option<PlayerId>)> + 'a {
    binding_acts(engine.into(), object, None, |act| {
        matches!(act, ProhibitedAct::KeptFromColoredSpells { .. })
    })
    .filter_map(|(act, effect)| {
        if let ProhibitedAct::KeptFromColoredSpells { colors, opponents } = act {
            Some((colors, opponents, effect.controller))
        } else {
            None
        }
    })
}

/// The players that active requirements make `attacker` attack, each the one
/// that its effect captured (rule 508.1d).
pub(super) fn attacked_players<'a>(
    engine: impl Into<RulesQuery<'a>>,
    attacker: ObjectId,
) -> impl Iterator<Item = PlayerId> {
    captured_players(
        engine.into(),
        attacker,
        LiveRule::AttacksCapturedPlayerIfAble,
    )
}

/// The second captures of the effects that state `wanted` for `object`.
fn captured_players(
    engine: RulesQuery<'_>,
    object: ObjectId,
    wanted: LiveRule,
) -> impl Iterator<Item = PlayerId> {
    binding_acts(
        engine,
        object,
        None,
        move |act| matches!(act, ProhibitedAct::Live(rule, _) if rule == wanted),
    )
    .filter_map(|(_, effect)| match effect.captured.get(1) {
        Some(TypedValue::Player(player)) => Some(*player),
        Some(_) | None => None,
    })
}

/// Whether a live rule keeps the controller of the permanent from
/// sacrificing it (rule 101.2).
pub(super) fn keeps_from_sacrifice(query: RulesQuery<'_>, object: ObjectId) -> bool {
    let Some(controller) = query.controller(object) else {
        return false;
    };
    captured_players(query, object, LiveRule::CantBeSacrificedByCapturedPlayer)
        .any(|barred| barred == controller)
}

/// The players who can target `object` as though it didn't have shroud, each
/// the one that its effect captured (rule 702.18a).
pub(super) fn shroud_ignoring_players<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
) -> impl Iterator<Item = PlayerId> {
    binding_acts(engine.into(), object, None, |act| {
        matches!(
            act,
            ProhibitedAct::Live(LiveRule::ShroudIgnoredByCapturedPlayer, _)
        )
    })
    .filter_map(|(_, effect)| match effect.captured.get(1) {
        Some(TypedValue::Player(player)) => Some(*player),
        Some(_) | None => None,
    })
}

/// Each active requirement that `blocker` block `attacker`, the creature
/// that its effect captured (rule 509.1c).
pub(super) fn pair_requirements<'a>(
    engine: impl Into<RulesQuery<'a>>,
    blocker: ObjectId,
    attacker: ObjectId,
) -> usize {
    binding_acts(engine.into(), blocker, None, |act| {
        matches!(act, ProhibitedAct::Live(LiveRule::BlocksCapturedIfAble, _))
    })
    .filter(|(_, effect)| {
        matches!(
            effect.captured.get(1),
            Some(TypedValue::Object(ObjectReference::Live(captured))) if *captured == attacker
        )
    })
    .count()
}

/// Whether a restriction between two described sets forbids this pair (rule
/// 509.1b). Both creatures are read now. A blocker predicate that cannot be
/// read forbids the block.
pub(super) fn prohibits_pair<'a>(
    engine: impl Into<RulesQuery<'a>>,
    blocker: ObjectId,
    attacker: ObjectId,
) -> bool {
    second_set_holds(
        engine.into(),
        LiveRule::CantBeBlockedByDescribed,
        attacker,
        blocker,
    )
}

/// Whether the second set of a binding rule between two described sets holds
/// `other`. Both permanents are read now. A predicate that cannot be read
/// forbids the act.
fn second_set_holds(
    engine: RulesQuery<'_>,
    rule: LiveRule,
    member: ObjectId,
    other: ObjectId,
) -> bool {
    binding_acts(
        engine,
        member,
        None,
        move |act| matches!(act, ProhibitedAct::Live(found, _) if found == rule),
    )
    .any(|(_, effect)| {
        let operation = engine
            .pack
            .catalog()
            .program(effect.program)
            .and_then(|program| decode_static_operation(program).ok());
        let Some(StaticOperation::RuleMatching {
            blockers: Some(second),
            ..
        }) = operation
        else {
            return true;
        };
        describes(
            engine,
            &second.members,
            &second.operands,
            &effect.captured,
            other,
        )
    })
}

/// Whether a live rule forbids this creature to attack `defender`, a
/// planeswalker of that player or a battle that the rule's player controls
/// (rule 508.1c).
pub(super) fn prohibits_defender<'a>(
    engine: impl Into<RulesQuery<'a>>,
    attacker: ObjectId,
    defender: PlayerId,
    target: &DefenderRef,
) -> bool {
    let engine = engine.into();
    let (planeswalker, battle) = match target {
        DefenderRef::Player(_) => (false, None),
        DefenderRef::Planeswalker(_) => (true, None),
        DefenderRef::Battle(ObjectReference::Live(object)) => {
            (false, Some(engine.controller(*object)))
        }
        DefenderRef::Battle(ObjectReference::LastKnown(_)) => return false,
    };
    if matches!(target, DefenderRef::Player(_))
        && captured_players(engine, attacker, LiveRule::CantAttackCapturedPlayer)
            .any(|barred| barred == defender)
    {
        return true;
    }
    if let DefenderRef::Planeswalker(ObjectReference::Live(object))
    | DefenderRef::Battle(ObjectReference::Live(object)) = target
        && second_set_holds(engine, LiveRule::CantAttackDescribed, attacker, *object)
    {
        return true;
    }
    requirements(engine, attacker, move |rule| {
        rule == LiveRule::CantAttackControllerOrPermanents
            || (battle.is_none()
                && (rule == LiveRule::CantAttackControllerOrPlaneswalkers
                    || (!planeswalker && rule == LiveRule::CantAttackController)))
    })
    .any(|(_, controller)| match battle {
        Some(owner) => controller.is_some() && controller == owner,
        None => controller == Some(defender),
    })
}

/// The cost that the combat taxes of resolved effects add to one
/// declaration of `object`, for the taxes that `wanted` takes by their kind
/// and the controller of their effect (rules 508.1h and 509.1d). `None` is
/// no tax; a tax of zero is still a cost that nothing has to pay (rule
/// 508.1d). Work: one pass over the effects.
pub(super) fn tax<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    wanted: impl Fn(CombatTax, Option<PlayerId>) -> bool + 'a,
) -> Option<CombatCharge> {
    binding_acts(engine.into(), object, None, |act| {
        matches!(act, ProhibitedAct::Tax(..))
    })
    .filter_map(|(act, effect)| {
        let ProhibitedAct::Tax(kind, unit) = act else {
            return None;
        };
        if !wanted(kind, effect.controller) {
            return None;
        }
        // An amount that cannot be read is a cost that nobody can pay.
        let amount = match effect.captured.get(1) {
            Some(TypedValue::Integer(amount)) => u32::try_from(amount.get().max(0)).ok(),
            Some(_) | None => None,
        };
        Some(CombatCharge::of(unit, amount.unwrap_or(u32::MAX)))
    })
    .reduce(CombatCharge::and)
}

#[cfg(test)]
#[path = "live_rules_tests.rs"]
mod tests;
