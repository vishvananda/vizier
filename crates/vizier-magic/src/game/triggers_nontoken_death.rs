use vizier_content_magic::nontoken_death_filter::{NontokenDeathFilter, decode};
use vizier_content_magic::{
    AbilityZone, CardTypeId, SubtypeId, TargetPredicate, TriggerDefinition, TriggerSubject,
};

use crate::state::{CardSubstrate, ObjectRole, ObjectState};

/// A melded or merged permanent dies once even when several cards arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::game::triggers) enum PermanentDeath {
    NotFirst,
    First { nontoken: bool },
}

impl PermanentDeath {
    pub(super) fn first_arrival(
        seen: &mut bool,
        from: Option<AbilityZone>,
        to: Option<AbilityZone>,
        departing: &ObjectState,
    ) -> Self {
        if *seen
            || from != Some(AbilityZone::Battlefield)
            || to != Some(AbilityZone::Graveyard)
            || !matches!(departing.role, ObjectRole::Permanent(_))
        {
            return Self::NotFirst;
        }
        *seen = true;
        let nontoken = departing.representation.card_like().is_some_and(|card| {
            let top = card.top_component();
            !matches!(top.substrate, CardSubstrate::Opaque { .. }) && !top.is_token()
        });
        Self::First { nontoken }
    }

    pub(super) fn excludes_secondary_source(self, trigger: &TriggerDefinition) -> bool {
        // Source-or-matching bypasses the filter for its own source, so check
        // the one-death-per-permanent boundary independently of that filter.
        self == Self::NotFirst
            && trigger.subject == TriggerSubject::SourceOrMatching
            && trigger.from_zone == Some(AbilityZone::Battlefield)
            && trigger.to_zone == Some(AbilityZone::Graveyard)
            && trigger.object_filter.as_ref().and_then(decode).is_some()
    }

    pub(super) fn matches(
        self,
        predicate: &TargetPredicate,
        card_types: &[CardTypeId],
        subtypes: &[SubtypeId],
    ) -> bool {
        matches!(self, Self::First { nontoken: true })
            && match decode(predicate) {
                Some(NontokenDeathFilter::CardType(kind)) => card_types.contains(&kind),
                Some(NontokenDeathFilter::Subtype(kind)) => subtypes.contains(&kind),
                None => false,
            }
    }
}
