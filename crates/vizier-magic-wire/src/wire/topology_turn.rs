#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    BTreeSet, CombatStage, PhaseGrant, PhaseKind, PriorityState, ScheduledPart, StateRevision,
    StepKind, Timestamp, TurnGrant, TurnMachineState, VecDeque, WireError, core, decode_player,
    decode_reference, decode_turn_id, encode_player, encode_reference, encode_turn_id, required,
    wire,
};
use vizier_magic::state::{TurnPlayer, TurnSkip};

#[path = "topology_turn_control.rs"]
mod control;
use vizier_rules::TurnSkipPart;

pub(crate) fn encode_turn(value: &TurnMachineState) -> wire::TurnMachineState {
    let TurnMachineState {
        turn,
        ordinal,
        started_at,
        player_turn_starts,
        player_upkeep_starts,
        previous_player_upkeep_starts,
        player,
        normal_turn_player,
        phase,
        step,
        step_ordinal,
        cleanup_iteration,
        past_second_main,
        schedule,
    } = value;
    wire::TurnMachineState {
        turn: Some(encode_turn_id(*turn)),
        ordinal: *ordinal,
        started_at: started_at.0,
        player_turn_starts: player_turn_starts
            .iter()
            .map(|(player, started)| wire::PlayerTurnStart {
                player: Some(encode_player(*player)),
                started_at: started.0,
            })
            .collect(),
        player_upkeep_starts: encode_player_starts(player_upkeep_starts),
        previous_player_upkeep_starts: encode_player_starts(previous_player_upkeep_starts),
        active_player: player.active().map(encode_player),
        departed_turn_player: match player {
            TurnPlayer::Active(_) => None,
            TurnPlayer::Departed(player) => Some(encode_player(*player)),
        },
        normal_turn_player: Some(encode_player(*normal_turn_player)),
        phase: encode_phase(*phase),
        step: step.map(encode_step),
        step_ordinal: *step_ordinal,
        cleanup_iteration: *cleanup_iteration,
        upcoming_turns: schedule.as_deref().map_or_else(Vec::new, |schedule| {
            schedule
                .upcoming_turns
                .iter()
                .map(encode_turn_grant)
                .collect()
        }),
        skipped: schedule.as_deref().map_or_else(Vec::new, |schedule| {
            schedule
                .skipped
                .iter()
                .copied()
                .map(encode_scheduled)
                .collect()
        }),
        extra_phases: schedule.as_deref().map_or_else(Vec::new, |schedule| {
            schedule
                .extra_phases
                .iter()
                .map(encode_phase_grant)
                .collect()
        }),
        resume_phase: schedule
            .as_deref()
            .and_then(|schedule| schedule.resume_phase)
            .map(encode_phase),
        pending_skips: schedule.as_deref().map_or_else(Vec::new, |schedule| {
            schedule
                .pending_skips
                .iter()
                .map(|(skip, count)| wire::TurnSkip {
                    player: Some(encode_player(skip.player)),
                    part: encode_skip_part(skip.part),
                    count: u32::from(*count),
                })
                .collect()
        }),
        phase_upkeep_only: value.phase_upkeep_only(),
        past_second_main: *past_second_main,
        player_controls: schedule
            .as_deref()
            .map_or_else(Vec::new, |schedule| control::encode(&schedule.controls)),
        turns_after_next: schedule.as_deref().map_or_else(Vec::new, |schedule| {
            schedule
                .turns_after_next
                .iter()
                .map(encode_turn_grant)
                .collect()
        }),
    }
}

pub(crate) fn decode_turn(value: wire::TurnMachineState) -> Result<TurnMachineState, WireError> {
    let schedule = vizier_magic::state::TurnScheduleExtras {
        upcoming_turns: value
            .upcoming_turns
            .into_iter()
            .map(decode_turn_grant)
            .collect::<Result<VecDeque<_>, _>>()?,
        skipped: value
            .skipped
            .into_iter()
            .map(decode_scheduled)
            .collect::<Result<BTreeSet<_>, _>>()?,
        extra_phases: value
            .extra_phases
            .into_iter()
            .map(decode_phase_grant)
            .collect::<Result<VecDeque<_>, _>>()?,
        resume_phase: value.resume_phase.map(decode_phase).transpose()?,
        pending_skips: decode_pending_skips(value.pending_skips)?,
        phase_upkeep_only: value.phase_upkeep_only,
        controls: control::decode(value.player_controls)?,
        turns_after_next: value
            .turns_after_next
            .into_iter()
            .map(decode_turn_grant)
            .collect::<Result<_, _>>()?,
    };
    Ok(TurnMachineState {
        turn: decode_turn_id(value.turn, "turn.turn")?,
        ordinal: value.ordinal,
        started_at: Timestamp(value.started_at),
        player_turn_starts: decode_player_turn_starts(value.player_turn_starts)?.into(),
        player_upkeep_starts: decode_player_turn_starts(value.player_upkeep_starts)?.into(),
        previous_player_upkeep_starts: decode_player_turn_starts(
            value.previous_player_upkeep_starts,
        )?
        .into(),
        player: match (value.active_player, value.departed_turn_player) {
            (Some(player), None) => TurnPlayer::Active(decode_player(player)),
            (None, Some(player)) => TurnPlayer::Departed(decode_player(player)),
            (None, None) | (Some(_), Some(_)) => {
                return Err(WireError::new(
                    super::super::WireErrorKind::InvalidDomain,
                    "turn.player",
                ));
            }
        },
        normal_turn_player: decode_player(required(
            value.normal_turn_player,
            "turn.normal_turn_player",
        )?),
        phase: decode_phase(value.phase)?,
        step: value.step.map(decode_step).transpose()?,
        step_ordinal: value.step_ordinal,
        cleanup_iteration: value.cleanup_iteration,
        past_second_main: value.past_second_main,
        schedule: (!schedule.is_empty()).then(|| Box::new(schedule)),
    })
}

fn decode_pending_skips(
    values: Vec<wire::TurnSkip>,
) -> Result<std::collections::BTreeMap<TurnSkip, u16>, WireError> {
    let invalid = || {
        WireError::new(
            super::super::WireErrorKind::InvalidDomain,
            "turn.pending_skips",
        )
    };
    let mut result = std::collections::BTreeMap::new();
    for value in values {
        let skip = TurnSkip {
            player: decode_player(required(value.player, "turn_skip.player")?),
            part: decode_skip_part(value.part)?,
        };
        let count = u16::try_from(value.count)
            .ok()
            .filter(|count| *count > 0)
            .ok_or_else(invalid)?;
        if result.insert(skip, count).is_some() {
            return Err(invalid());
        }
    }
    Ok(result)
}

fn encode_skip_part(value: TurnSkipPart) -> i32 {
    match value {
        TurnSkipPart::Turn => wire::TurnSkipPart::Turn as i32,
        TurnSkipPart::UntapStep => wire::TurnSkipPart::UntapStep as i32,
        TurnSkipPart::DrawStep => wire::TurnSkipPart::DrawStep as i32,
        TurnSkipPart::CombatPhase => wire::TurnSkipPart::CombatPhase as i32,
        TurnSkipPart::CombatPhaseThisTurn => wire::TurnSkipPart::CombatPhaseThisTurn as i32,
        TurnSkipPart::AllCombatPhasesNextTurn => wire::TurnSkipPart::AllCombatPhasesNextTurn as i32,
        TurnSkipPart::AllCombatPhasesThisTurn => wire::TurnSkipPart::AllCombatPhasesThisTurn as i32,
    }
}

fn decode_skip_part(value: i32) -> Result<TurnSkipPart, WireError> {
    match wire::TurnSkipPart::try_from(value) {
        Ok(wire::TurnSkipPart::Turn) => Ok(TurnSkipPart::Turn),
        Ok(wire::TurnSkipPart::UntapStep) => Ok(TurnSkipPart::UntapStep),
        Ok(wire::TurnSkipPart::DrawStep) => Ok(TurnSkipPart::DrawStep),
        Ok(wire::TurnSkipPart::CombatPhase) => Ok(TurnSkipPart::CombatPhase),
        Ok(wire::TurnSkipPart::CombatPhaseThisTurn) => Ok(TurnSkipPart::CombatPhaseThisTurn),
        Ok(wire::TurnSkipPart::AllCombatPhasesNextTurn) => {
            Ok(TurnSkipPart::AllCombatPhasesNextTurn)
        }
        Ok(wire::TurnSkipPart::AllCombatPhasesThisTurn) => {
            Ok(TurnSkipPart::AllCombatPhasesThisTurn)
        }
        Ok(wire::TurnSkipPart::Unspecified) | Err(_) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "turn_skip.part",
        )),
    }
}

fn encode_player_starts(
    values: &std::collections::BTreeMap<vizier_core::PlayerId, Timestamp>,
) -> Vec<wire::PlayerTurnStart> {
    values
        .iter()
        .map(|(player, started)| wire::PlayerTurnStart {
            player: Some(encode_player(*player)),
            started_at: started.0,
        })
        .collect()
}

fn decode_player_turn_starts(
    values: Vec<wire::PlayerTurnStart>,
) -> Result<std::collections::BTreeMap<vizier_core::PlayerId, Timestamp>, WireError> {
    let mut result = std::collections::BTreeMap::new();
    for value in values {
        let player = decode_player(required(value.player, "turn_start.player")?);
        if result.insert(player, Timestamp(value.started_at)).is_some() {
            return Err(WireError::new(
                super::super::WireErrorKind::InvalidDomain,
                "turn_start.duplicate",
            ));
        }
    }
    Ok(result)
}

pub(crate) fn encode_phase(value: PhaseKind) -> i32 {
    match value {
        PhaseKind::Beginning => wire::MagicPhase::Beginning as i32,
        PhaseKind::PrecombatMain => wire::MagicPhase::PrecombatMain as i32,
        PhaseKind::Combat => wire::MagicPhase::Combat as i32,
        PhaseKind::PostcombatMain => wire::MagicPhase::PostcombatMain as i32,
        PhaseKind::Ending => wire::MagicPhase::Ending as i32,
    }
}
pub(crate) fn decode_phase(value: i32) -> Result<PhaseKind, WireError> {
    match wire::MagicPhase::try_from(value) {
        Ok(wire::MagicPhase::Beginning) => Ok(PhaseKind::Beginning),
        Ok(wire::MagicPhase::PrecombatMain) => Ok(PhaseKind::PrecombatMain),
        Ok(wire::MagicPhase::Combat) => Ok(PhaseKind::Combat),
        Ok(wire::MagicPhase::PostcombatMain) => Ok(PhaseKind::PostcombatMain),
        Ok(wire::MagicPhase::Ending) => Ok(PhaseKind::Ending),
        Ok(wire::MagicPhase::Unspecified) | Err(_) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "turn.phase",
        )),
    }
}
pub(crate) fn encode_step(value: StepKind) -> i32 {
    match value {
        StepKind::Untap => wire::MagicStep::Untap as i32,
        StepKind::Upkeep => wire::MagicStep::Upkeep as i32,
        StepKind::Draw => wire::MagicStep::Draw as i32,
        StepKind::BeginningOfCombat => wire::MagicStep::BeginningOfCombat as i32,
        StepKind::DeclareAttackers => wire::MagicStep::DeclareAttackers as i32,
        StepKind::DeclareBlockers => wire::MagicStep::DeclareBlockers as i32,
        StepKind::FirstStrikeCombatDamage => wire::MagicStep::FirstStrikeDamage as i32,
        StepKind::CombatDamage => wire::MagicStep::CombatDamage as i32,
        StepKind::EndOfCombat => wire::MagicStep::EndOfCombat as i32,
        StepKind::End => wire::MagicStep::End as i32,
        StepKind::Cleanup => wire::MagicStep::Cleanup as i32,
    }
}
pub(crate) fn decode_step(value: i32) -> Result<StepKind, WireError> {
    match wire::MagicStep::try_from(value) {
        Ok(wire::MagicStep::Untap) => Ok(StepKind::Untap),
        Ok(wire::MagicStep::Upkeep) => Ok(StepKind::Upkeep),
        Ok(wire::MagicStep::Draw) => Ok(StepKind::Draw),
        Ok(wire::MagicStep::BeginningOfCombat) => Ok(StepKind::BeginningOfCombat),
        Ok(wire::MagicStep::DeclareAttackers) => Ok(StepKind::DeclareAttackers),
        Ok(wire::MagicStep::DeclareBlockers) => Ok(StepKind::DeclareBlockers),
        Ok(wire::MagicStep::FirstStrikeDamage) => Ok(StepKind::FirstStrikeCombatDamage),
        Ok(wire::MagicStep::CombatDamage) => Ok(StepKind::CombatDamage),
        Ok(wire::MagicStep::EndOfCombat) => Ok(StepKind::EndOfCombat),
        Ok(wire::MagicStep::End) => Ok(StepKind::End),
        Ok(wire::MagicStep::Cleanup) => Ok(StepKind::Cleanup),
        Ok(wire::MagicStep::Unspecified) | Err(_) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "turn.step",
        )),
    }
}

pub(crate) fn encode_scheduled(value: ScheduledPart) -> wire::ScheduledPart {
    use wire::scheduled_part::Kind;
    wire::ScheduledPart {
        kind: Some(match value {
            ScheduledPart::Turn(value) => Kind::Turn(encode_turn_id(value)),
            ScheduledPart::Phase(value) => Kind::Phase(encode_phase(value)),
            ScheduledPart::Step(value) => Kind::Step(encode_step(value)),
        }),
    }
}
pub(crate) fn decode_scheduled(value: wire::ScheduledPart) -> Result<ScheduledPart, WireError> {
    use wire::scheduled_part::Kind;
    match required(value.kind, "scheduled_part.kind")? {
        Kind::Turn(value) => Ok(ScheduledPart::Turn(decode_turn_id(
            Some(value),
            "scheduled_part.turn",
        )?)),
        Kind::Phase(value) => decode_phase(value).map(ScheduledPart::Phase),
        Kind::Step(value) => decode_step(value).map(ScheduledPart::Step),
    }
}
pub(crate) fn encode_turn_grant(value: &TurnGrant) -> wire::TurnGrant {
    let TurnGrant {
        player,
        source,
        created_at,
    } = value;
    wire::TurnGrant {
        player: Some(encode_player(*player)),
        source: source.as_ref().map(encode_reference),
        created_at: created_at.0,
    }
}
pub(crate) fn decode_turn_grant(value: wire::TurnGrant) -> Result<TurnGrant, WireError> {
    Ok(TurnGrant {
        player: decode_player(required(value.player, "turn_grant.player")?),
        source: value.source.map(decode_reference).transpose()?,
        created_at: Timestamp(value.created_at),
    })
}
pub(crate) fn encode_phase_grant(value: &PhaseGrant) -> wire::PhaseGrant {
    let PhaseGrant {
        phase,
        upkeep_only,
        source,
        created_at,
    } = value;
    wire::PhaseGrant {
        upkeep_only: *upkeep_only,
        phase: encode_phase(*phase),
        source: Some(encode_reference(source)),
        created_at: created_at.0,
    }
}
pub(crate) fn decode_phase_grant(value: wire::PhaseGrant) -> Result<PhaseGrant, WireError> {
    Ok(PhaseGrant {
        phase: decode_phase(value.phase)?,
        upkeep_only: value.upkeep_only,
        source: decode_reference(required(value.source, "phase_grant.source")?)?,
        created_at: Timestamp(value.created_at),
    })
}

pub(crate) fn encode_priority(value: &PriorityState) -> wire::PriorityState {
    use wire::priority_state::Kind;
    wire::PriorityState {
        kind: Some(match value {
            PriorityState::Unavailable => Kind::Unavailable(wire::Empty {}),
            PriorityState::TriggerPlacement { holder } => {
                Kind::TriggerPlacementHolder(encode_player(*holder))
            }
            PriorityState::Window {
                holder,
                started_with,
                passed,
                revision,
            } => Kind::Window(wire::PriorityWindow {
                holder: Some(encode_player(*holder)),
                started_with: Some(encode_player(*started_with)),
                passed: passed.iter().copied().map(encode_player).collect(),
                revision: Some(core::StateRevision { value: revision.0 }),
            }),
        }),
    }
}
pub(crate) fn decode_priority(value: wire::PriorityState) -> Result<PriorityState, WireError> {
    use wire::priority_state::Kind;
    match required(value.kind, "priority.kind")? {
        Kind::Unavailable(_) => Ok(PriorityState::Unavailable),
        Kind::TriggerPlacementHolder(value) => Ok(PriorityState::TriggerPlacement {
            holder: decode_player(value),
        }),
        Kind::Window(value) => Ok(PriorityState::Window {
            holder: decode_player(required(value.holder, "priority.holder")?),
            started_with: decode_player(required(value.started_with, "priority.started_with")?),
            passed: value.passed.into_iter().map(decode_player).collect(),
            revision: StateRevision(required(value.revision, "priority.revision")?.value),
        }),
    }
}

pub(crate) fn encode_combat_stage(value: CombatStage) -> i32 {
    match value {
        CombatStage::Beginning => wire::CombatStage::Beginning as i32,
        CombatStage::AttackersDeclared => wire::CombatStage::AttackersDeclared as i32,
        CombatStage::BlockersDeclared => wire::CombatStage::BlockersDeclared as i32,
        CombatStage::Damage => wire::CombatStage::Damage as i32,
        CombatStage::Complete => wire::CombatStage::Complete as i32,
    }
}
pub(crate) fn decode_combat_stage(value: i32) -> Result<CombatStage, WireError> {
    match wire::CombatStage::try_from(value) {
        Ok(wire::CombatStage::Beginning) => Ok(CombatStage::Beginning),
        Ok(wire::CombatStage::AttackersDeclared) => Ok(CombatStage::AttackersDeclared),
        Ok(wire::CombatStage::BlockersDeclared) => Ok(CombatStage::BlockersDeclared),
        Ok(wire::CombatStage::Damage) => Ok(CombatStage::Damage),
        Ok(wire::CombatStage::Complete) => Ok(CombatStage::Complete),
        Ok(wire::CombatStage::Unspecified) | Err(_) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "combat.stage",
        )),
    }
}
