use crate::state::StackChoices;
use vizier_core::CanonicalHasher;

/// The rule continuation resumed after selecting a player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerChoicePurpose {
    Clash,
    Gift(StackChoices),
    ResolutionOpponent,
    TargetChooser(StackChoices),
    ResolutionNumber(StackChoices),
    /// The caster names the opponent who chooses the mode of the spell.
    ModeChooser(StackChoices),
    /// The payer names the opponent whom a cost gives life.
    CostRecipient(StackChoices),
}

impl PlayerChoicePurpose {
    pub(super) fn hash(&self, hash: &mut CanonicalHasher) {
        match self {
            Self::Clash => hash.tag(3),
            Self::Gift(choices) => {
                hash.tag(4);
                hash.value(choices);
            }
            Self::ResolutionOpponent => hash.tag(0),
            Self::TargetChooser(choices) => {
                hash.tag(1);
                hash.value(choices);
            }
            Self::ResolutionNumber(choices) => {
                hash.tag(2);
                hash.value(choices);
            }
            Self::CostRecipient(choices) => {
                hash.tag(6);
                hash.value(choices);
            }
            Self::ModeChooser(choices) => {
                hash.tag(5);
                hash.value(choices);
            }
        }
    }
}
