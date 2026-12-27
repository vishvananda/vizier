//! The generic mana that an activated ability's own text adds to or takes
//! from its total cost.
//!
//! The total cost is determined once, before any part of it is paid (rules
//! 601.2f and 602.2b), so a permanent that the payment then sacrifices still
//! counts. One cost calculation runs one read-only program.

use vizier_content_magic::{
    ActivationCostCount, ActivationCostDirection, ActivationTargetNumber,
    StaticGenericCostModification,
};

use super::in_flight::InFlightSubject;
use super::{AbilityActivation, MagicEngine, condition_program};
use crate::state::{GameInt, ObjectReference, RulesSource, StackChoices, TargetRef};

/// A modification and the source that the locked cost records for it.
type Modification = (RulesSource, StaticGenericCostModification);

/// A colored reduction with the object that states it.
type ColoredReduction = (RulesSource, vizier_content_magic::ColoredCostReduction);

impl MagicEngine {
    /// At most one modification. An empty list is an ability that leaves its
    /// cost as printed. `None` is an adjustment that cannot be counted, so the
    /// cost is unknown.
    pub(super) fn activation_cost_adjustment(
        &self,
        activation: AbilityActivation,
        choices: &StackChoices,
    ) -> Option<(Vec<Modification>, Option<ColoredReduction>)> {
        let ability = self
            .effective_activated_ability_definition(activation.source, activation.ability_ordinal)
            .or_else(|| {
                self.effective_mana_ability_definition(
                    activation.source,
                    activation.ability_ordinal,
                )
            })?;
        let Some(adjustment) = ability
            .activation
            .as_ref()
            .and_then(|definition| definition.cost_adjustment)
        else {
            return Some((Vec::new(), None));
        };
        // The compiler admits this operand only where the controller of the
        // ability activates it. A card outside the battlefield and the stack
        // has no controller, and its owner is "you".
        let player = self
            .controller(activation.source)
            .or_else(|| self.owner(activation.source))?;
        let source = ObjectReference::Live(activation.source);
        let query = self.rules_query();
        let counted = match adjustment.count {
            ActivationCostCount::Condition => i64::from(
                condition_program::holds(query, adjustment.program, &source, player).ok()?,
            ),
            ActivationCostCount::Register(register) => {
                condition_program::count(query, adjustment.program, register, &source, player)
                    .ok()?
            }
            ActivationCostCount::OfTarget(number) => {
                self.target_cost_count(activation, number, choices)
            }
        };
        // A negative count is zero (rule 107.1b).
        let amount = u32::try_from(counted.max(0))
            .unwrap_or(u32::MAX)
            .saturating_mul(adjustment.per);
        let colored = adjustment
            .colored
            .filter(|_| counted > 0)
            .map(|colored| (RulesSource::Object(source.clone()), colored));
        if amount == 0 {
            return Some((Vec::new(), colored));
        }
        let modification = match adjustment.direction {
            ActivationCostDirection::Increase => StaticGenericCostModification::Increase(amount),
            ActivationCostDirection::Reduction => StaticGenericCostModification::Reduce {
                amount,
                minimum_total_mana: 0,
            },
        };
        Some((vec![(RulesSource::Object(source), modification)], colored))
    }

    /// The number of the chosen target (rules 601.2c and 601.2f). Before the
    /// target is chosen, the greatest number of a legal target: the ability
    /// can be begun when one of them lets the player pay.
    fn target_cost_count(
        &self,
        activation: AbilityActivation,
        number: ActivationTargetNumber,
        choices: &StackChoices,
    ) -> i64 {
        let read = |target: &TargetRef| match target {
            TargetRef::Object(object) => {
                let current = self.current_characteristics_shared(*object).ok()?;
                Some(match number {
                    ActivationTargetNumber::Power => current.power.map_or(0, GameInt::get),
                    ActivationTargetNumber::ColorCount => {
                        i64::from(current.colors.bits().count_ones())
                    }
                    ActivationTargetNumber::Counters(counter) => self
                        .state
                        .objects()
                        .get(*object)?
                        .counters
                        .get(&super::source_counter::kind_id(counter))
                        .map_or(0, |count| count.get()),
                })
            }
            TargetRef::Player(_) | TargetRef::Team(_) => None,
        };
        if let Some(target) = choices.targets().next() {
            return read(target).unwrap_or(0);
        }
        let subject = InFlightSubject::ActivatedAbility(activation);
        self.legal_target_groups_for_subject_with_choices(subject, choices)
            .iter()
            .flat_map(|group| &group.legal_targets)
            .filter_map(|target| read(&super::resolve_targets::target_ref(*target)))
            .max()
            .unwrap_or(0)
    }
}
