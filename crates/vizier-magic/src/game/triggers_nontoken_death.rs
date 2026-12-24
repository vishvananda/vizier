use vizier_content_magic::nontoken_death_filter::{NontokenDeathFilter, decode};
use vizier_content_magic::{
    AbilityZone, CardTypeId, SubtypeId, TargetPredicate, TriggerDefinition, TriggerSubject,
};

use crate::state::{CardSubstrate, ObjectRole, ObjectState};

/// A merged permanent leaves once (rule 730.3). A death trigger needs
/// the first graveyard arrival, even when another component went elsewhere.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::game::triggers) struct PermanentDeparture {
    first: bool,
    first_graveyard: bool,
    nontoken: bool,
}

impl PermanentDeparture {
    pub(super) fn observe(
        first: bool,
        seen_graveyard: &mut bool,
        from: Option<AbilityZone>,
        to: Option<AbilityZone>,
        departing: &ObjectState,
    ) -> Self {
        if from != Some(AbilityZone::Battlefield)
            || to == Some(AbilityZone::Battlefield)
            || !matches!(departing.role, ObjectRole::Permanent(_))
        {
            return Self::default();
        }
        let first_graveyard = to == Some(AbilityZone::Graveyard) && !*seen_graveyard;
        *seen_graveyard |= first_graveyard;
        let nontoken = departing.representation.card_like().is_some_and(|card| {
            let top = card.top_component();
            !matches!(top.substrate, CardSubstrate::Opaque { .. }) && !top.is_token()
        });
        Self {
            first,
            first_graveyard,
            nontoken,
        }
    }

    fn first_for(self, destination: Option<AbilityZone>) -> bool {
        if destination == Some(AbilityZone::Graveyard) {
            self.first_graveyard
        } else {
            self.first
        }
    }

    pub(super) fn excludes_secondary_source(self, trigger: &TriggerDefinition) -> bool {
        // Component cards can have separate graveyard transitions for a
        // single departing permanent (CR 730.3). Numeric filters read the
        // same snapshot for each. Source-or-matching can skip the filter
        // entirely, so enforce the boundary before either path.
        !self.first_for(trigger.to_zone)
            && trigger.from_zone == Some(AbilityZone::Battlefield)
            && (trigger.subject == TriggerSubject::SourceOrMatching
                && trigger.object_filter.as_ref().and_then(decode).is_some()
                || trigger.to_zone == Some(AbilityZone::Graveyard)
                    && matches!(
                        trigger.object_filter,
                        Some(TargetPredicate::ObjectNumericComparison(_))
                    ))
    }

    pub(super) fn matches(
        self,
        destination: Option<AbilityZone>,
        predicate: &TargetPredicate,
        card_types: &[CardTypeId],
        subtypes: &[SubtypeId],
    ) -> bool {
        self.nontoken
            && self.first_for(destination)
            && match decode(predicate) {
                Some(NontokenDeathFilter::Permanent) => true,
                Some(NontokenDeathFilter::CardType(kind)) => card_types.contains(&kind),
                Some(NontokenDeathFilter::Subtype(kind)) => subtypes.contains(&kind),
                None => false,
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_successors_report_one_departure_and_one_graveyard_arrival() {
        let exile = PermanentDeparture {
            first: true,
            first_graveyard: false,
            nontoken: true,
        };
        let graveyard = PermanentDeparture {
            first: false,
            first_graveyard: true,
            nontoken: true,
        };
        assert!(exile.first_for(None));
        assert!(!exile.first_for(Some(AbilityZone::Graveyard)));
        assert!(!graveyard.first_for(None));
        assert!(graveyard.first_for(Some(AbilityZone::Graveyard)));
    }
}
