//! Operands frozen while the controller chooses the new copies' defenders.
use super::ObjectReference;
use vizier_content_magic::{AbilityDefId, TokenDefId};
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttackingCopyInstruction {
    pub source: ObjectReference,
    pub definition: TokenDefId,
    pub ability: AbilityDefId,
    pub controller: PlayerId,
    pub defending_player: PlayerId,
}

impl vizier_core::CanonicalEncode for AttackingCopyInstruction {
    fn encode_canonical(&self, hash: &mut vizier_core::CanonicalHasher) {
        hash.value(&self.source);
        hash.u32(self.definition.index());
        hash.u32(self.ability.index());
        hash.u32(self.controller.0);
        hash.u32(self.defending_player.0);
    }
}
