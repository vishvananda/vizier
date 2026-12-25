//! Construct priority boundaries without replaying skipped turn-based actions.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{MagicEngine, PositionEditError, SemanticSetup};
use crate::game::{boundary::BoundaryTransition, turn::with_part};
use crate::state::{
    CombatId, CombatStage, CombatState, DamageStepKind, DamageStepState, EffectKind,
    MagicEventKind, MagicTurnPart, PhaseKind, PlayerParticipation, PriorityState, StepKind, TurnId,
    TurnPlayer, ZoneKind,
};
use vizier_core::PlayerId;

/// Each boundary is after its turn-based action. For example, Draw does not
/// draw a card, and `DeclareAttackers` represents an empty completed declaration.
/// Untap and Cleanup have no ordinary priority boundary and are not constructors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorTurnBoundary {
    Upkeep,
    Draw,
    PrecombatMain,
    BeginningOfCombat,
    DeclareAttackers,
    DeclareBlockers,
    FirstStrikeCombatDamage,
    CombatDamage,
    EndOfCombat,
    PostcombatMain,
    End,
}

impl EditorTurnBoundary {
    pub const ALL: [Self; 11] = [
        Self::Upkeep,
        Self::Draw,
        Self::PrecombatMain,
        Self::BeginningOfCombat,
        Self::DeclareAttackers,
        Self::DeclareBlockers,
        Self::FirstStrikeCombatDamage,
        Self::CombatDamage,
        Self::EndOfCombat,
        Self::PostcombatMain,
        Self::End,
    ];

    #[must_use]
    pub const fn part(self) -> MagicTurnPart {
        let (phase, step) = match self {
            Self::Upkeep => (PhaseKind::Beginning, Some(StepKind::Upkeep)),
            Self::Draw => (PhaseKind::Beginning, Some(StepKind::Draw)),
            Self::PrecombatMain => (PhaseKind::PrecombatMain, None),
            Self::BeginningOfCombat => (PhaseKind::Combat, Some(StepKind::BeginningOfCombat)),
            Self::DeclareAttackers => (PhaseKind::Combat, Some(StepKind::DeclareAttackers)),
            Self::DeclareBlockers => (PhaseKind::Combat, Some(StepKind::DeclareBlockers)),
            Self::FirstStrikeCombatDamage => {
                (PhaseKind::Combat, Some(StepKind::FirstStrikeCombatDamage))
            }
            Self::CombatDamage => (PhaseKind::Combat, Some(StepKind::CombatDamage)),
            Self::EndOfCombat => (PhaseKind::Combat, Some(StepKind::EndOfCombat)),
            Self::PostcombatMain => (PhaseKind::PostcombatMain, None),
            Self::End => (PhaseKind::Ending, Some(StepKind::End)),
        };
        MagicTurnPart::new(phase, step)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorTurnHistory {
    /// Keep this turn's identity, active player, usage and compact history.
    RetainCurrent,
    /// End the old turn's temporal scope and start a fresh normal turn for the
    /// selected player. Preserve game history and queued future turns/phases.
    NewTurn,
}

pub(super) fn apply(
    setup: &mut SemanticSetup,
    player: PlayerId,
    boundary: EditorTurnBoundary,
    history: EditorTurnHistory,
) -> Result<(), PositionEditError> {
    preflight(setup.engine(), player, history)?;
    if history == EditorTurnHistory::NewTurn {
        close_turn(setup)?;
    }
    let engine = setup.engine();
    let before = engine.active_flow().turn.clone();
    let part = boundary.part();
    let mut after = if before.phase == part.phase && before.step == part.step {
        before.clone()
    } else {
        with_part(&before, part.phase, part.step).map_err(|_| PositionEditError::Bounds)?
    };
    if history == EditorTurnHistory::NewTurn {
        after.turn = TurnId(
            before
                .turn
                .0
                .checked_add(1)
                .ok_or(PositionEditError::Bounds)?,
        );
        after.ordinal = before
            .ordinal
            .checked_add(1)
            .ok_or(PositionEditError::Bounds)?;
        after.started_at = engine.state.next_timestamp;
        std::sync::Arc::make_mut(&mut after.player_turn_starts).insert(player, after.started_at);
        after.player = TurnPlayer::Active(player);
        after.normal_turn_player = player;
        after.cleanup_iteration = 0;
    }
    let mut events = Vec::new();
    let transition = engine.push_turn_transition(&mut events, before, after.clone());
    engine.append_duration_expirations(&engine.state, &transition, &mut events);
    expire_player_designations(engine, &transition, &mut events)?;
    if history == EditorTurnHistory::NewTurn {
        engine.reset_turn_facts(after.turn, &mut events);
        // The compact history owner removes turn-scoped facts and records the
        // completed old turn. No draws, casts or damage are invented.
        let turn_event = events.first().ok_or(PositionEditError::InvalidPosition)?;
        let history = crate::game::turn_history::record(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            (turn_event, &std::collections::BTreeMap::new()),
            false,
        )
        .map_err(|_| PositionEditError::InvalidPosition)?;
        events.extend(history);
    }
    events.push(MagicEventKind::CombatChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: engine.active_flow().combat.clone().map(Box::new),
        after: (empty_combat(engine, player, boundary)?).map(Box::new),
    });
    events.push(MagicEventKind::PriorityChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: engine.active_flow().priority.clone(),
        after: PriorityState::Window {
            holder: player,
            started_with: player,
            passed: Vec::new(),
            revision: engine.state.revision,
        },
    });
    setup
        .stage(events)
        .map_err(|_| PositionEditError::InvalidPosition)
}

fn preflight(
    engine: &MagicEngine,
    player: PlayerId,
    history: EditorTurnHistory,
) -> Result<(), PositionEditError> {
    let selected = engine
        .player(player)
        .ok_or(PositionEditError::MissingPlayer)?;
    if !matches!(selected.participation, PlayerParticipation::Playing) {
        return Err(PositionEditError::TurnUnsupportedContext);
    }
    let flow = engine.active_flow();
    if history == EditorTurnHistory::RetainCurrent && flow.turn.player.active() != Some(player) {
        return Err(PositionEditError::TurnHistoryPlayer);
    }
    if !engine
        .objects_in(engine.location(ZoneKind::Stack, None))
        .is_empty()
        || flow.stack.resolving.is_some()
    {
        return Err(PositionEditError::TurnStackNotEmpty);
    }
    if !flow.pending_triggers.is_empty() {
        return Err(PositionEditError::TurnPendingTriggers);
    }
    if has_combat_participants(engine) {
        return Err(PositionEditError::TurnCombatNotEmpty);
    }
    if engine
        .state
        .active_effects()
        .any(|(_, effect)| match effect.kind {
            EffectKind::DelayedTrigger(_) | EffectKind::Scheduled(_) => true,
            EffectKind::Continuous(_)
            | EffectKind::Replacement(_)
            | EffectKind::Prevention(_)
            | EffectKind::Query(_) => false,
        })
    {
        return Err(PositionEditError::TurnScheduledEffects);
    }
    Ok(())
}

pub(super) fn has_combat_participants(engine: &MagicEngine) -> bool {
    engine
        .active_flow()
        .combat
        .as_ref()
        .is_some_and(|combat| !combat.attackers.is_empty() || !combat.blockers.is_empty())
}

fn close_turn(setup: &mut SemanticSetup) -> Result<(), PositionEditError> {
    let engine = setup.engine();
    let before = engine.active_flow().turn.clone();
    let cleanup = with_part(&before, PhaseKind::Ending, Some(StepKind::Cleanup))
        .map_err(|_| PositionEditError::Bounds)?;
    let mut events = Vec::new();
    engine.push_turn_transition(&mut events, before.clone(), cleanup.clone());
    // Closing an authored turn closes *all* its end-of-combat/end-of-turn
    // durations, even when its starting phase precedes combat. This synthetic
    // expiration scope is not staged as a fictional combat or trigger event.
    let mut combat_end = before;
    combat_end.phase = PhaseKind::Combat;
    combat_end.step = Some(StepKind::EndOfCombat);
    let expiration = BoundaryTransition::between(&combat_end, &cleanup);
    engine.cleanup_turn_facts(&expiration, &mut events);
    expire_player_designations(engine, &expiration, &mut events)?;
    events.push(MagicEventKind::CombatChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: engine.active_flow().combat.clone().map(Box::new),
        after: None,
    });
    setup
        .stage(events)
        .map_err(|_| PositionEditError::InvalidPosition)
}

fn expire_player_designations(
    engine: &MagicEngine,
    transition: &BoundaryTransition,
    events: &mut Vec<MagicEventKind>,
) -> Result<(), PositionEditError> {
    let expires = |duration: &crate::state::Duration| {
        transition.expires_duration(
            duration,
            engine.state.active_game_id(),
            engine.active_flow_id(),
        )
    };
    // There is no typed team-designation mutation yet. Never erase these facts
    // through raw state access or pretend a due designation survived its scope.
    if engine
        .active_game()
        .teams
        .values()
        .any(|team| team.designations.iter().any(|d| expires(&d.duration)))
    {
        return Err(PositionEditError::TurnUnsupportedContext);
    }
    for player in engine.active_game().players.values() {
        let after = player
            .designations
            .iter()
            .filter(|d| !expires(&d.duration))
            .cloned()
            .collect::<Vec<_>>();
        if after != player.designations {
            events.push(MagicEventKind::PlayerDesignationsChanged {
                game: engine.state.active_game_id(),
                player: player.id,
                before: player.designations.clone(),
                after,
            });
        }
    }
    Ok(())
}

fn empty_combat(
    engine: &MagicEngine,
    player: PlayerId,
    boundary: EditorTurnBoundary,
) -> Result<Option<CombatState>, PositionEditError> {
    let (stage, damage) = match boundary {
        EditorTurnBoundary::Upkeep
        | EditorTurnBoundary::Draw
        | EditorTurnBoundary::PrecombatMain
        | EditorTurnBoundary::PostcombatMain
        | EditorTurnBoundary::End => return Ok(None),
        EditorTurnBoundary::BeginningOfCombat => (CombatStage::Beginning, None),
        EditorTurnBoundary::DeclareAttackers => (CombatStage::AttackersDeclared, None),
        EditorTurnBoundary::DeclareBlockers => (CombatStage::BlockersDeclared, None),
        EditorTurnBoundary::FirstStrikeCombatDamage => {
            (CombatStage::Damage, Some(DamageStepKind::FirstStrike))
        }
        EditorTurnBoundary::CombatDamage => (CombatStage::Damage, Some(DamageStepKind::Regular)),
        EditorTurnBoundary::EndOfCombat => (CombatStage::Complete, None),
    };
    let defenders = engine.legal_defenders(player);
    if defenders.is_empty() {
        return Err(PositionEditError::InvalidPosition);
    }
    Ok(Some(CombatState {
        id: CombatId(engine.state.next_transaction.0),
        phase_owner: player,
        attacking_players: vec![player],
        defending_players: defenders,
        player_attacks: std::collections::BTreeSet::new(),
        declared_defenders: std::collections::BTreeSet::new(),
        had_attackers: false,
        stage,
        attackers: Vec::new(),
        blockers: Vec::new(),
        damage_step: damage.map(|kind| {
            Box::new(DamageStepState {
                kind,
                assignment_phase: crate::state::DamageAssignmentPhase::default(),
                first_step_occurred: kind == DamageStepKind::FirstStrike,
                first_step_non_strikers: Vec::new(),
                assignments: Vec::new(),
            })
        }),
    }))
}
