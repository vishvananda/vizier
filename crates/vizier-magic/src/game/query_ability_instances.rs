//! Ability membership is deduplicated by layers, but each active grant is an instance.
use super::RulesQuery;
use crate::state::CharacteristicError;
use vizier_content_magic::AbilityDefId;
use vizier_core::ObjectId;

impl RulesQuery<'_> {
    pub(in crate::game) fn ability_origins(
        &self,
        source: ObjectId,
        ability: AbilityDefId,
    ) -> Result<Vec<(ObjectId, Option<crate::state::Timestamp>)>, CharacteristicError> {
        use crate::state::{RelationEndpoint, RelationKind};
        let mut result = Vec::new();
        let current = self.current_characteristics(source)?;
        if !current.abilities.contains(&ability) {
            return Ok(result);
        }
        let object = self
            .object(source)
            .ok_or(CharacteristicError::UnknownAbility)?;
        if crate::game::effective_ability_identity::intrinsic_ability_ids(
            self.pack.catalog(),
            &object.representation,
        )
        .is_some_and(|ids| ids.contains(&ability))
        {
            // The intrinsic ability belongs to the exact source incarnation.
            result.push((source, None));
        }
        for origin in crate::state::characteristics::static_grant_sources(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            source,
            ability,
        )? {
            let epoch = self
                .context
                .relations()
                .filter_map(|(_, relation)| {
                    (relation.kind == RelationKind::Attachment
                        && relation.from == RelationEndpoint::Object(origin)
                        && relation.to == RelationEndpoint::Object(source))
                    .then_some(relation.created_at)
                })
                .max();
            // An attachment may leave and return between uses of the same origin.
            result.push((origin, epoch));
        }
        Ok(result)
    }

    pub(in crate::game) fn ability_instance_count(
        &self,
        source: ObjectId,
        ability: AbilityDefId,
        current: &[AbilityDefId],
    ) -> Result<usize, CharacteristicError> {
        let grants = crate::state::static_grant_instance_count(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            source,
            ability,
        )? + crate::state::independent_grant_instance_count(
            self.state,
            self.characteristic_rules,
            source,
            ability,
        )?;
        let printed = self
            .object(source)
            .and_then(|object| {
                crate::game::effective_ability_identity::intrinsic_ability_ids(
                    self.pack.catalog(),
                    &object.representation,
                )
            })
            .is_some_and(|abilities| abilities.contains(&ability));
        let inherited = current.iter().filter(|id| **id == ability).count();
        Ok(inherited.max(grants + usize::from(printed)))
    }
}
