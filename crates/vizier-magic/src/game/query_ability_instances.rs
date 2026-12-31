//! Ability membership is deduplicated by layers, but each active grant is an instance.
use super::RulesQuery;
use crate::state::CharacteristicError;
use std::collections::BTreeSet;
use vizier_content_magic::{AbilityDefId, AbilityDefinition};
use vizier_core::ObjectId;

impl<'a> RulesQuery<'a> {
    /// The abilities of `current` that `observes` selects, each one once for
    /// each of its instances and in layer order (rules 113.2c and 603.2).
    /// Layers list a static grant once, so a trigger collector asks here. The
    /// work is linear in the list and in the grants of the selected abilities.
    pub(in crate::game) fn ability_instances(
        &self,
        source: ObjectId,
        current: &[AbilityDefId],
        observes: impl Fn(&AbilityDefinition) -> bool,
    ) -> Result<Vec<&'a AbilityDefinition>, CharacteristicError> {
        let mut counted = BTreeSet::new();
        let mut instances = Vec::new();
        for ability in current
            .iter()
            .filter_map(|id| self.pack.catalog().ability(*id))
            .filter(|ability| observes(ability))
        {
            if counted.insert(ability.id) {
                let count = self.ability_instance_count(source, ability.id, current)?;
                instances.extend(std::iter::repeat_n(ability, count));
            }
        }
        Ok(instances)
    }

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
        // The nonintrinsic counter payload has one instance per counter.
        // Printed exalted and other grants have their own definition IDs.
        if let Some(count) = self.object(source).and_then(|object| {
            object
                .counters
                .get(&crate::game::counter_kind::EXALTED_COUNTER)
        }) && self.pack.catalog().exalted_counter_ability() == Some(ability)
        {
            // Check the ready-queue limit before expanding a scalar into
            // individual occurrences (the recipient root uses this limit).
            return usize::try_from(count.get())
                .ok()
                .filter(|count| *count <= crate::MAX_ENUMERATED_OBJECT_CANDIDATES)
                .ok_or(CharacteristicError::NumericOverflow);
        }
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
