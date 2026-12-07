//! Atomic effect assembly retained across evaluator work slices.

use crate::state::EvaluatedProposal;
use vizier_rules::Register;

use super::{EvaluationError, ProgramEffect, RegisterFile, evaluate_zone_move};
pub(super) use crate::state::EvaluationGroup as Group;

impl Group {
    pub(super) fn zone_move_then(
        inputs: &[Register],
        registers: &RegisterFile,
    ) -> Result<Self, EvaluationError> {
        Ok(Self::ZoneMoveThen {
            movement: evaluate_zone_move(inputs, registers)?,
            effects: Vec::new(),
        })
    }

    pub(super) fn effects_mut(&mut self) -> &mut Vec<EvaluatedProposal> {
        match self {
            Self::Simultaneous { effects, .. } | Self::ZoneMoveThen { effects, .. } => effects,
        }
    }

    pub(super) fn push(&mut self, effect: ProgramEffect) -> Result<(), EvaluationError> {
        let proposal = match effect {
            ProgramEffect::CounterChange {
                target,
                counter_kind,
                amount,
            } => EvaluatedProposal::CounterChange {
                target,
                counter_kind,
                amount,
            },
            ProgramEffect::Proposal(proposal) => proposal,
            ProgramEffect::Damage { target, amount } => {
                EvaluatedProposal::Damage { target, amount }
            }
            _ => {
                return Err(EvaluationError::UnsupportedOperation(
                    "effect group proposal",
                ));
            }
        };
        if let Self::Simultaneous { maximum, effects } = self {
            if effects.len() >= usize::from(*maximum) {
                return Err(EvaluationError::SelectionBoundExceeded {
                    actual: effects.len() + 1,
                    maximum: *maximum,
                });
            }
            let kind = proposal.simultaneous_kind();
            if kind.is_none()
                || effects
                    .first()
                    .is_some_and(|effect| effect.simultaneous_kind() != kind)
            {
                return Err(EvaluationError::UnsupportedOperation(
                    "mixed simultaneous proposals",
                ));
            }
        }
        self.effects_mut().push(proposal);
        Ok(())
    }

    pub(super) const fn terminator_error(&self) -> EvaluationError {
        EvaluationError::UnsupportedOperation(match self {
            Self::Simultaneous { .. } => "Simultaneous terminator",
            Self::ZoneMoveThen { .. } => "ProposeZoneMoveThen terminator",
        })
    }

    pub(super) fn finish(self) -> Result<Option<ProgramEffect>, EvaluationError> {
        match self {
            Self::ZoneMoveThen { movement, effects } => {
                Ok(Some(ProgramEffect::ZoneMoveThen { movement, effects }))
            }
            Self::Simultaneous { maximum, effects } => {
                if effects.len() > usize::from(maximum) {
                    return Err(EvaluationError::SelectionBoundExceeded {
                        actual: effects.len(),
                        maximum,
                    });
                }
                if effects
                    .first()
                    .is_some_and(|effect| matches!(effect, EvaluatedProposal::Damage { .. }))
                {
                    let recipients = effects
                        .into_iter()
                        .map(|effect| match effect {
                            EvaluatedProposal::Damage { target, amount } => Ok((target, amount)),
                            _ => Err(EvaluationError::UnsupportedOperation(
                                "mixed simultaneous proposals",
                            )),
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    return Ok(Some(ProgramEffect::Proposal(
                        EvaluatedProposal::DamageBatch { recipients },
                    )));
                }
                if effects
                    .first()
                    .is_some_and(|effect| matches!(effect, EvaluatedProposal::CounterChange { .. }))
                {
                    let changes = effects
                        .into_iter()
                        .map(|effect| match effect {
                            EvaluatedProposal::CounterChange {
                                target,
                                counter_kind,
                                amount,
                            } => Ok((target, counter_kind, amount)),
                            _ => Err(EvaluationError::UnsupportedOperation(
                                "mixed counter proposals",
                            )),
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    return Ok(Some(ProgramEffect::Proposal(
                        EvaluatedProposal::CounterChangeBatch { changes },
                    )));
                }
                let moves = effects
                    .into_iter()
                    .map(|effect| match effect {
                        EvaluatedProposal::ZoneMove(movement) => Ok(movement),
                        _ => Err(EvaluationError::UnsupportedOperation("Simultaneous")),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok((!moves.is_empty()).then_some(ProgramEffect::Proposal(
                    EvaluatedProposal::ZoneMoveBatch { moves },
                )))
            }
        }
    }
}
