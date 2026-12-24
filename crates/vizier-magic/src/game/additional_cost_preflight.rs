//! Prospective additional-cost routes used consistently by command and offer admission.
use std::collections::BTreeMap;

use super::super::{MagicEngine, in_flight::InFlightSubject};
use crate::state::StackChoices;
use vizier_content_magic::AdditionalCostDefinition as Cost;
use vizier_core::{ObjectId, PlayerId};

/// Find a complete assignment for repeated costs whose slots share a candidate
/// pool. A printed choice and a static sacrifice cannot spend the same object.
pub(super) fn counted_cost_has_completion(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
    costs: &[Cost],
    pending: &[ObjectId],
    (printed, static_count): (usize, usize),
) -> Option<bool> {
    let same_graveyard = matches!(costs, [Cost::ExileCardsFromSingleGraveyard { .. }]);
    if !same_graveyard
        && !super::chosen_discard::is_group(costs)
        && !matches!(
            costs,
            [Cost::SacrificePermanents { .. }
                | Cost::TapPermanentCount { .. }
                | Cost::UntapPermanentCount { .. }
                | Cost::ReturnPermanentsToHand { .. }
                | Cost::DiscardPermanentsOfType { .. }
                | Cost::DiscardMatching { .. }
                | Cost::ExileCardsFromYourGraveyard { .. }]
        )
    {
        return None;
    }
    if pending.len() < printed {
        return Some(false);
    }
    if same_graveyard {
        // The first choice fixes the graveyard. Count by region until then.
        let mut regions = BTreeMap::new();
        for object in pending {
            let Some(state) = engine.state.objects().get(*object) else {
                return Some(false);
            };
            *regions.entry(state.location.region).or_insert(0) += 1;
        }
        if !regions.values().any(|&count| count >= printed) {
            return Some(false);
        }
    }
    if static_count == 0 {
        return Some(true);
    }
    Some(
        engine.static_and_printed_costs_have_completion(player, subject, choices, pending, printed),
    )
}

impl MagicEngine {
    pub(in crate::game) fn preflight_additional_cost_choices(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        choices: &StackChoices,
    ) -> StackChoices {
        let choices = super::behold::preflight_choices(self, player, subject, choices);
        super::sacrifice_or_pay::preflight_choices(self, player, subject, &choices)
    }
    pub(in crate::game) fn preflight_spell_payment_options(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        choices: &StackChoices,
    ) -> Option<
        Vec<(
            Vec<crate::state::ManaRequirement>,
            super::super::cost_increase::AppliedStaticCostModifiers,
            u32,
        )>,
    > {
        let choices = self.preflight_additional_cost_choices(player, subject, choices);
        self.spell_payment_options_with_static_modifiers(subject, &choices)
    }
}
