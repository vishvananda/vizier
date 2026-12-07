//! Cost-only plans for a validated, possibly incomplete object-choice prefix.
//! Complete payment still enters through `additional_cost_plan`.
use super::{AdditionalCostPlan, MagicEngine, ObjectReference, PlayerId, StackChoices};
use crate::game::in_flight::InFlightSubject;
use crate::state::MagicEventKind;

impl MagicEngine {
    pub(in crate::game) fn additional_cost_prefix_plan(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        choices: &StackChoices,
        preceding_zone_changes: usize,
        preceding_mutations: &[MagicEventKind],
    ) -> Option<AdditionalCostPlan> {
        if matches!(
            subject,
            InFlightSubject::ResolutionAbility(_) | InFlightSubject::ResolutionSpell(_)
        ) {
            // Resolution choices retain earlier targets and sacrifices. They
            // are not a fresh announcement's additional-cost prefix.
            return Some(AdditionalCostPlan {
                mutations: Vec::new(),
                zone_change_batches: Vec::new(),
                random_discards: Vec::new(),
                locked_choices: choices.clone(),
            });
        }
        // Revalidate every prefix through the production choice owner. A root
        // offer can become illegal after an earlier pick (for example, exile
        // two cards from one graveyard or tap two distinct creatures).
        let mut prefix = choices.clone();
        prefix.ordered_objects.clear();
        for reference in &choices.ordered_objects {
            let ObjectReference::Live(object) = reference else {
                return None;
            };
            if !self
                .pending_additional_cost_objects(player, subject, &prefix)
                .contains(object)
            {
                return None;
            }
            prefix.ordered_objects.push(reference.clone());
        }
        if self.additional_costs_satisfied(player, subject, choices) {
            return self.additional_cost_plan(
                player,
                subject,
                choices,
                preceding_zone_changes,
                preceding_mutations,
            );
        }
        if self
            .additional_costs_for_subject(subject, choices)
            .is_some()
        {
            return self.plan_printed_additional_cost(
                player,
                subject,
                choices,
                preceding_zone_changes,
                preceding_mutations,
            );
        }
        // Static sacrifice taxes have no printed ability. Their already
        // selected objects use the same move/LKI owner as a complete payment.
        let mut result = AdditionalCostPlan {
            mutations: Vec::new(),
            zone_change_batches: Vec::new(),
            random_discards: Vec::new(),
            locked_choices: choices.clone(),
        };
        self.append_static_sacrifice_costs(
            choices,
            0,
            preceding_zone_changes,
            &mut result.zone_change_batches,
            &mut result.locked_choices,
        )?;
        Some(result)
    }
}
