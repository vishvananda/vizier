use super::{
    BTreeSet, ComponentOwner, GameInstanceId, MagicState, PlayerRegions, StateValidationError,
    ZoneKind, validate_duration, validate_rules_source,
};

const MAX_KNOWLEDGE_GRANTS: usize = 65_536;

pub(in crate::state) fn validate_knowledge(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::super::GameInstanceState,
) -> Result<(), StateValidationError> {
    if game
        .knowledge
        .viewers
        .keys()
        .copied()
        .collect::<BTreeSet<_>>()
        != game.players.keys().copied().collect()
    {
        return Err(StateValidationError::InvalidKnowledge);
    }
    let mut ids = BTreeSet::new();
    for knowledge in game.knowledge.viewers.values() {
        let count = knowledge
            .controlled_player_grants
            .len()
            .saturating_add(knowledge.object_grants.len())
            .saturating_add(knowledge.component_grants.len())
            .saturating_add(knowledge.region_grants.len());
        if count > MAX_KNOWLEDGE_GRANTS {
            return Err(StateValidationError::InvalidKnowledge);
        }
        for grant in &knowledge.controlled_player_grants {
            if grant.game != game_id {
                return Err(StateValidationError::InvalidKnowledge);
            }
            validate_knowledge_header(
                state,
                game_id,
                grant.id,
                &grant.source,
                grant.created_at,
                &grant.duration,
                &mut ids,
            )?;
            if !game.players.contains_key(&grant.player) {
                return Err(StateValidationError::InvalidKnowledge);
            }
        }
        for grant in &knowledge.object_grants {
            if grant.game != game_id {
                return Err(StateValidationError::InvalidKnowledge);
            }
            validate_knowledge_header(
                state,
                game_id,
                grant.id,
                &grant.source,
                grant.created_at,
                &grant.duration,
                &mut ids,
            )?;
            validate_knowledge_mask(grant.facts)?;
            if state
                .objects()
                .get(grant.object)
                .is_none_or(|object| object.game != game_id)
            {
                return Err(StateValidationError::InvalidKnowledge);
            }
        }
        for grant in &knowledge.component_grants {
            if grant.game != game_id {
                return Err(StateValidationError::InvalidKnowledge);
            }
            validate_knowledge_header(
                state,
                game_id,
                grant.id,
                &grant.source,
                grant.created_at,
                &grant.duration,
                &mut ids,
            )?;
            validate_knowledge_mask(grant.facts)?;
            if !component_belongs_to_game(state, game_id, game, grant.component) {
                return Err(StateValidationError::InvalidKnowledge);
            }
        }
        for grant in &knowledge.region_grants {
            if grant.game != game_id {
                return Err(StateValidationError::InvalidKnowledge);
            }
            validate_knowledge_header(
                state,
                game_id,
                grant.id,
                &grant.source,
                grant.created_at,
                &grant.duration,
                &mut ids,
            )?;
            validate_knowledge_mask(grant.facts)?;
            let region = game
                .regions
                .get(grant.region)
                .ok_or(StateValidationError::InvalidKnowledge)?;
            let epoch = match grant.container {
                Some(container) => region
                    .containers
                    .get(container)
                    .map(|container| container.identity_epoch),
                None => Some(region.identity_epoch),
            };
            if epoch != Some(grant.identity_epoch) {
                return Err(StateValidationError::InvalidKnowledge);
            }
        }
    }
    Ok(())
}

pub(in crate::state) fn validate_knowledge_header(
    state: &MagicState,
    game: GameInstanceId,
    id: super::super::KnowledgeGrantId,
    source: &super::super::RulesSource,
    created_at: super::super::Timestamp,
    duration: &super::super::Duration,
    ids: &mut BTreeSet<super::super::KnowledgeGrantId>,
) -> Result<(), StateValidationError> {
    if created_at > state.next_timestamp || !ids.insert(id) {
        return Err(StateValidationError::InvalidKnowledge);
    }
    validate_rules_source(state, game, source)?;
    validate_duration(state, game, duration)
}

pub(in crate::state) fn validate_knowledge_mask(
    mask: super::super::KnowledgeMask,
) -> Result<(), StateValidationError> {
    if !mask.is_valid()
        || (!mask.contains(super::super::KnowledgeMask::EXISTENCE)
            && mask != super::super::KnowledgeMask::INSPECT)
    {
        Err(StateValidationError::InvalidKnowledge)
    } else {
        Ok(())
    }
}

pub(in crate::state) fn component_belongs_to_game(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::super::GameInstanceState,
    component: super::super::CardComponentId,
) -> bool {
    let Some(component) = state.components.get(component) else {
        return false;
    };
    if let Some(object) = component.current_object {
        return state
            .objects()
            .get(object)
            .is_some_and(|object| object.game == game_id);
    }
    match component.owner {
        ComponentOwner::Player(player) => game.players.contains_key(&player),
        ComponentOwner::Binding(binding) => state
            .owner_bindings
            .get(binding)
            .is_some_and(|binding| binding.game == game_id),
    }
}

pub(in crate::state) fn region_kinds(
    regions: PlayerRegions,
) -> [(super::super::RegionId, ZoneKind); 3] {
    [
        (regions.library, ZoneKind::Library),
        (regions.hand, ZoneKind::Hand),
        (regions.graveyard, ZoneKind::Graveyard),
    ]
}
