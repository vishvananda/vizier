use crate::{AbilityDefId, AbilityKind, MechanicId};

/// Transient source-blind view produced after an ability passes structural
/// decoding. Effects will be added here as typed program decoders land.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalAbility {
    pub id: AbilityDefId,
    pub kind: AbilityKind,
    pub mechanic: MechanicId,
}

impl From<&crate::AbilityDefinition> for CanonicalAbility {
    fn from(ability: &crate::AbilityDefinition) -> Self {
        Self {
            id: ability.id,
            kind: ability.kind,
            mechanic: ability.mechanic,
        }
    }
}
