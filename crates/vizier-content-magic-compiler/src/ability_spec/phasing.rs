//! Return policy for the single typed phasing effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhasingReturn {
    NextUntap,
    SourceLeaves { phase_in_tapped: bool },
}

/// Select either one object or every permanent controlled by a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhasingSubject {
    Individual(super::EffectRecipient),
    ControlledPermanents(super::EffectPlayer),
}

impl super::EffectSpec {
    /// All authored spellings share this recipient and return-policy contract.
    pub(crate) fn phasing(&self) -> Option<(PhasingSubject, PhasingReturn)> {
        match self {
            Self::Phasing {
                recipient,
                return_condition,
            } => Some((*recipient, *return_condition)),
            Self::PhaseOutUntilSourceLeaves {
                recipient,
                phase_in_tapped,
            } => Some((
                PhasingSubject::Individual(*recipient),
                PhasingReturn::SourceLeaves {
                    phase_in_tapped: *phase_in_tapped,
                },
            )),
            Self::PhaseOutAttachedObjectUntilNextUntap => Some((
                PhasingSubject::Individual(super::EffectRecipient::AttachedObject),
                PhasingReturn::NextUntap,
            )),
            _ => None,
        }
    }
}
