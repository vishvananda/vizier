//! Observe current battlefield types and controllers at the entry boundary.

use super::{EngineFault, RulesQuery};
use crate::state::{ObjectRole, ZoneKind, derive_before_abilities};
use vizier_content_magic::{EntryPermanentCountBound, EntryPermanentThreshold};
use vizier_core::{ObjectId, PlayerId};

impl RulesQuery<'_> {
    pub(in crate::game) fn controlled_permanents_meet_entry_threshold(
        &self,
        incoming: ObjectId,
        controller: PlayerId,
        threshold: EntryPermanentThreshold,
    ) -> Result<bool, EngineFault> {
        let (stop_at, reached) = match threshold.bound {
            EntryPermanentCountBound::AtLeast(count) => (usize::from(count), true),
            EntryPermanentCountBound::AtMost(count) => (usize::from(count) + 1, false),
        };
        if stop_at == 0 {
            return Ok(true);
        }
        let catalog = self.pack.catalog();
        let Some(card_type) = self.pack.permanent_type_id(threshold.card_type) else {
            return Ok(!reached);
        };
        let basic = if threshold.basic_only {
            let Some(basic) = catalog.registries.supertypes.id_for("Basic") else {
                return Ok(!reached);
            };
            Some(basic)
        } else {
            None
        };
        let mut matched = 0;
        for &object in self.objects_in(self.location(ZoneKind::Battlefield, None)) {
            if (threshold.exclude_source && object == incoming)
                || !self.object(object).is_some_and(|candidate| {
                    matches!(&candidate.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                })
            {
                continue;
            }
            let current =
                derive_before_abilities(self.state, catalog, self.characteristic_rules, object)
                    .map_err(|_| EngineFault::Characteristics)?;
            if current.controller == Some(controller)
                && current.type_line.card_types.contains(&card_type)
                && basic.is_none_or(|basic| current.type_line.supertypes.contains(&basic))
            {
                matched += 1;
                if matched == stop_at {
                    return Ok(reached);
                }
            }
        }
        Ok(!reached)
    }
}
