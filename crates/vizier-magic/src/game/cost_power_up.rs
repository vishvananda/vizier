use std::collections::BTreeMap;

use vizier_content_magic::ActivationTracking;

use super::cost_increase::reduce_generic_cost;
use super::{AbilityActivation, MagicEngine};
use crate::state::{GameInt, ManaRequirement, ObjectReference, VariableId};

impl MagicEngine {
    pub(super) fn power_up_cost_reduction(
        &self,
        selected: AbilityActivation,
        requirements: &mut Vec<ManaRequirement>,
    ) -> Option<GameInt> {
        let ability = self
            .effective_activated_ability_definition(selected.source, selected.ability_ordinal)
            .or_else(|| {
                self.effective_mana_ability_definition(selected.source, selected.ability_ordinal)
            })?;
        if !ability
            .activation
            .as_ref()
            .is_some_and(|activation| activation.tracking == ActivationTracking::PowerUp)
        {
            return Some(GameInt::ZERO);
        }
        let object = self.state.objects().get(selected.source)?;
        let crate::state::ObjectRole::Permanent(permanent) = &object.role else {
            return Some(GameInt::ZERO);
        };
        if permanent.battlefield_timestamp < self.active_flow().turn.started_at {
            return Some(GameInt::ZERO);
        }
        let cost = self
            .rules_query()
            .object_reference_mana_cost(&ObjectReference::Live(selected.source));
        let Some(cost) = cost else {
            return Some(GameInt::ZERO);
        };
        // X in a permanent's mana cost is zero (CR 107.3g).
        let discount = self
            .pack
            .locked_cost_options(
                cost,
                &BTreeMap::from([(VariableId(0), GameInt::ZERO)]),
                false,
            )?
            .into_iter()
            .next()?;
        reduce_by_mana_cost(requirements, &discount)
    }
}

fn reduce_by_mana_cost(
    requirements: &mut Vec<ManaRequirement>,
    discount: &[ManaRequirement],
) -> Option<GameInt> {
    let mut generic = 0_u32;
    let mut applied = GameInt::ZERO;
    for reduction in discount {
        let mut remaining = amount(*reduction).get();
        if !matches!(reduction, ManaRequirement::Generic(_)) {
            for requirement in requirements.iter_mut() {
                if same_type(*requirement, *reduction) {
                    let removed = remaining.min(amount(*requirement).get());
                    *requirement = with_amount(
                        *requirement,
                        GameInt::new(amount(*requirement).get() - removed),
                    );
                    remaining -= removed;
                    applied = applied.checked_add(GameInt::new(removed)).ok()?;
                }
            }
        }
        generic = generic.checked_add(u32::try_from(remaining).ok()?)?;
    }
    applied
        .checked_add(reduce_generic_cost(requirements, generic, 0)?)
        .ok()
}

fn same_type(left: ManaRequirement, right: ManaRequirement) -> bool {
    match (left, right) {
        (ManaRequirement::Colored(a, _), ManaRequirement::Colored(b, _)) => a == b,
        (ManaRequirement::Hybrid(a, b, _), ManaRequirement::Colored(c, _))
        | (ManaRequirement::Colored(c, _), ManaRequirement::Hybrid(a, b, _)) => a == c || b == c,
        // The payer takes one half of each symbol (rules 118.7e and 601.2b).
        (ManaRequirement::Hybrid(a, b, _), ManaRequirement::Hybrid(c, d, _)) => {
            a == c || a == d || b == c || b == d
        }
        (ManaRequirement::Colorless(_), ManaRequirement::Colorless(_))
        | (ManaRequirement::Snow(_), ManaRequirement::Snow(_)) => true,
        _ => false,
    }
}

fn amount(requirement: ManaRequirement) -> GameInt {
    match requirement {
        ManaRequirement::Generic(value)
        | ManaRequirement::Colored(_, value)
        | ManaRequirement::Hybrid(_, _, value)
        | ManaRequirement::Colorless(value)
        | ManaRequirement::Snow(value) => value,
    }
}

fn with_amount(requirement: ManaRequirement, value: GameInt) -> ManaRequirement {
    match requirement {
        ManaRequirement::Generic(_) => ManaRequirement::Generic(value),
        ManaRequirement::Colored(color, _) => ManaRequirement::Colored(color, value),
        ManaRequirement::Hybrid(a, b, _) => ManaRequirement::Hybrid(a, b, value),
        ManaRequirement::Colorless(_) => ManaRequirement::Colorless(value),
        ManaRequirement::Snow(_) => ManaRequirement::Snow(value),
    }
}

#[cfg(test)]
#[path = "cost_power_up_tests.rs"]
pub(in crate::game) mod tests;
