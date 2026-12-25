use vizier_protocol::vizier::mtg::{private::v2 as private, v2 as wire};
use vizier_rules::{DurationKind, DurationPlayer, DurationStep};

use crate::wire::evaluation::invalid;
use crate::wire::{WireError, decode_duration_condition, encode_duration_condition};

pub(super) fn encode(value: &DurationKind) -> private::EvaluationDuration {
    use private::evaluation_duration::Kind;
    let mut result = private::EvaluationDuration::default();
    result.kind = match value {
        DurationKind::UntilEndOfTurn => Kind::UntilEndOfTurn,
        DurationKind::UntilEndOfCombat => Kind::UntilEndOfCombat,
        DurationKind::WhileSource => Kind::WhileSource,
        DurationKind::WhileSourceRemainsTapped => Kind::WhileSourceRemainsTapped,
        DurationKind::WhileConditions(conditions) => {
            result.conditions = conditions
                .iter()
                .copied()
                .map(encode_duration_condition)
                .collect();
            Kind::WhileConditions
        }
        DurationKind::UntilNextStep { player, step } => {
            result.player = match player {
                DurationPlayer::EffectController => wire::DurationPlayer::EffectController as i32,
                DurationPlayer::PermittedPlayer => wire::DurationPlayer::PermittedPlayer as i32,
            };
            result.step = u32::from(step.tag());
            Kind::UntilNextStep
        }
        DurationKind::UntilNextTurn { player } => {
            result.player = match player {
                DurationPlayer::EffectController => wire::DurationPlayer::EffectController as i32,
                DurationPlayer::PermittedPlayer => wire::DurationPlayer::PermittedPlayer as i32,
            };
            Kind::UntilNextTurn
        }
        DurationKind::Permanent => Kind::Permanent,
        DurationKind::DuringNextTurn { capture } => {
            result.capture = u32::from(*capture);
            Kind::DuringNextTurn
        }
        DurationKind::UntilOccurrence(event) => {
            result.event = u32::from(event.tag());
            Kind::UntilOccurrence
        }
    } as i32;
    result
}

pub(super) fn decode(value: private::EvaluationDuration) -> Result<DurationKind, WireError> {
    use private::evaluation_duration::Kind;
    let kind = Kind::try_from(value.kind).map_err(|_| invalid())?;
    if (kind != Kind::DuringNextTurn && value.capture != 0)
        || (kind != Kind::UntilOccurrence && value.event != 0)
        || (kind != Kind::WhileConditions && !value.conditions.is_empty())
        || (!matches!(kind, Kind::UntilNextStep | Kind::UntilNextTurn)
            && (value.player != 0 || value.step != 0))
    {
        return Err(invalid());
    }
    Ok(match kind {
        Kind::DuringNextTurn => DurationKind::DuringNextTurn {
            capture: u16::try_from(value.capture).map_err(|_| invalid())?,
        },
        Kind::UntilEndOfTurn => DurationKind::UntilEndOfTurn,
        Kind::UntilEndOfCombat => DurationKind::UntilEndOfCombat,
        Kind::WhileSource => DurationKind::WhileSource,
        Kind::WhileSourceRemainsTapped => DurationKind::WhileSourceRemainsTapped,
        Kind::WhileConditions => {
            if value.conditions.is_empty()
                || value.conditions.len() > vizier_rules::MAXIMUM_DURATION_CONDITIONS
            {
                return Err(invalid());
            }
            let conditions = value
                .conditions
                .into_iter()
                .map(decode_duration_condition)
                .collect::<Result<Vec<_>, _>>()?;
            if conditions.windows(2).any(|pair| pair[0] >= pair[1]) {
                return Err(invalid());
            }
            DurationKind::WhileConditions(conditions)
        }
        Kind::UntilNextStep => {
            let step = u8::try_from(value.step)
                .ok()
                .and_then(DurationStep::from_tag)
                .ok_or_else(invalid)?;
            DurationKind::UntilNextStep {
                player: decode_player(value.player)?,
                step,
            }
        }
        Kind::UntilNextTurn if value.step == 0 => DurationKind::UntilNextTurn {
            player: decode_player(value.player)?,
        },
        Kind::Permanent => DurationKind::Permanent,
        Kind::UntilOccurrence => DurationKind::UntilOccurrence(
            u8::try_from(value.event)
                .ok()
                .and_then(vizier_rules::DurationEvent::from_tag)
                .ok_or_else(invalid)?,
        ),
        Kind::Unspecified | Kind::UntilNextTurn => return Err(invalid()),
    })
}

fn decode_player(value: i32) -> Result<DurationPlayer, WireError> {
    match wire::DurationPlayer::try_from(value) {
        Ok(wire::DurationPlayer::EffectController) => Ok(DurationPlayer::EffectController),
        Ok(wire::DurationPlayer::PermittedPlayer) => Ok(DurationPlayer::PermittedPlayer),
        Ok(wire::DurationPlayer::Unspecified) | Err(_) => Err(invalid()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_cleanup_preserves_upkeep_tag_and_refuses_unknown_deadline() {
        let player = DurationPlayer::EffectController;
        for (step, tag) in [
            (DurationStep::Upkeep, 1),
            (DurationStep::Cleanup, 2),
            (DurationStep::End, 3),
            (DurationStep::UpkeepEnd, 4),
            (DurationStep::CombatEnd, 5),
        ] {
            let original = DurationKind::UntilNextStep { player, step };
            let wire = encode(&original);
            assert_eq!(wire.step, tag);
            assert_eq!(decode(wire).unwrap(), original);
        }
        let mut malformed = encode(&DurationKind::UntilNextStep {
            player,
            step: DurationStep::Cleanup,
        });
        for tag in [0, 6, 258] {
            malformed.step = tag;
            assert!(decode(malformed.clone()).is_err());
        }
    }
}
