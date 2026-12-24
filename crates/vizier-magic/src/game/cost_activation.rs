//! The generic mana that an activated ability's own text adds to or takes
//! from its total cost.
//!
//! The total cost is determined once, before any part of it is paid (rules
//! 601.2f and 602.2b), so a permanent that the payment then sacrifices still
//! counts. One cost calculation runs one read-only program.

use vizier_content_magic::{
    ActivationCostCount, ActivationCostDirection, StaticGenericCostModification,
};

use super::{AbilityActivation, MagicEngine, condition_program};
use crate::state::{ObjectReference, RulesSource};

/// A modification and the source that the locked cost records for it.
type Modification = (RulesSource, StaticGenericCostModification);

impl MagicEngine {
    /// At most one modification. An empty list is an ability that leaves its
    /// cost as printed. `None` is an adjustment that cannot be counted, so the
    /// cost is unknown.
    pub(super) fn activation_cost_adjustment(
        &self,
        activation: AbilityActivation,
    ) -> Option<Vec<Modification>> {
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
            return Some(Vec::new());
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
        };
        // A negative count is zero (rule 107.1b).
        let amount = u32::try_from(counted.max(0))
            .unwrap_or(u32::MAX)
            .saturating_mul(adjustment.per);
        if amount == 0 {
            return Some(Vec::new());
        }
        let modification = match adjustment.direction {
            ActivationCostDirection::Increase => StaticGenericCostModification::Increase(amount),
            ActivationCostDirection::Reduction => StaticGenericCostModification::Reduce {
                amount,
                minimum_total_mana: 0,
            },
        };
        Some(vec![(RulesSource::Object(source), modification)])
    }
}
