//! Legal announced-X values from each opponent's public graveyard.
use crate::state::{GameInt, ObjectRole, ZoneKind};
use crate::{EngineFault, MagicEngine};
use vizier_content_magic::{AbilityDefinition, AbilityTrait};
use vizier_core::PlayerId;

pub(in crate::game) fn graveyard_defined_x(ability: &AbilityDefinition) -> bool {
    ability
        .traits
        .contains(&AbilityTrait::ChosenXEqualsOpponentGraveyardArtifactOrCreatureCount)
}

impl MagicEngine {
    pub(in crate::game) fn opponent_graveyard_x_values(
        &self,
        caster: PlayerId,
    ) -> Result<Vec<GameInt>, EngineFault> {
        let query = self.rules_query();
        let types = &query.pack.catalog().registries.card_types;
        let artifact = types.id_for("Artifact");
        let creature = types.id_for("Creature");
        let mut values = Vec::new();
        for opponent in query
            .participating_players()
            .into_iter()
            .filter(|player| query.players_are_opponents(caster, *player))
        {
            let mut count = 0_i64;
            for object in
                query.rules_objects_in(query.location(ZoneKind::Graveyard, Some(opponent)))
            {
                if !query
                    .object(object)
                    .is_some_and(|state| matches!(state.role, ObjectRole::ZoneCard))
                {
                    continue;
                }
                let current = query
                    .current_characteristics(object)
                    .map_err(|_| EngineFault::ProgramEvaluation)?;
                let card_types = &current.type_line.card_types;
                if artifact.is_some_and(|id| card_types.contains(&id))
                    || creature.is_some_and(|id| card_types.contains(&id))
                {
                    count = count
                        .checked_add(1)
                        .ok_or(EngineFault::VariableRangeOverflow)?;
                }
            }
            values.push(GameInt::new(count));
        }
        values.sort_unstable();
        values.dedup();
        Ok(values)
    }
}
