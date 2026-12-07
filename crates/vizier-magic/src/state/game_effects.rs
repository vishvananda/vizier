game_entity_access!(
    GameEffects,
    GameEffectsMut,
    super::EffectKey,
    super::EffectId,
    super::EffectState,
    effects,
    effects_mut,
    effect_directory,
    load_effects,
    InvalidEffect,
    rollback_remove
);

impl GameEffects<'_> {
    /// Predict an insertion after explicit effect changes, using only allocator
    /// metadata. Removed slots must be reused with their next generation.
    pub(crate) fn next_id_after_events<'a>(
        &self,
        events: impl Iterator<Item = &'a super::MagicEventKind>,
        maximum_live: usize,
    ) -> Result<super::EffectId, vizier_core::ArenaError> {
        let mut allocation = self.allocation().clone();
        for event in events {
            match event {
                super::MagicEventKind::EffectCreated(effect) => {
                    if allocation.len() >= maximum_live {
                        return Err(vizier_core::ArenaError::CapacityExceeded);
                    }
                    let id = allocation.insert(super::game_entity_store::GameEntityLocation {
                        game: effect.game,
                        position: 0,
                    })?;
                    if id != effect.id {
                        return Err(vizier_core::ArenaError::StaleId);
                    }
                }
                super::MagicEventKind::EffectRemoved { effect, .. }
                | super::MagicEventKind::RegenerationShieldUsed { effect, .. } => {
                    allocation.remove(*effect)?;
                }
                _ => {}
            }
        }
        allocation
            .next_ids_with_limit(1, maximum_live)?
            .pop()
            .ok_or(vizier_core::ArenaError::CapacityExceeded)
    }
}
