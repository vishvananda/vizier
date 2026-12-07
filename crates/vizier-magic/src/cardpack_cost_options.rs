use std::collections::BTreeMap;

use vizier_content_magic::{CardDefId, CostExprId, ManaSymbol};

use super::CardPack;
use crate::state::{GameInt, ManaRequirement, VariableId};

#[cfg(test)]
#[path = "cardpack_hybrid_cost_tests.rs"]
pub(crate) mod hybrid_tests;

impl CardPack {
    #[must_use]
    pub fn locked_mana_cost_options_with_variables(
        &self,
        id: CardDefId,
        variables: &BTreeMap<VariableId, GameInt>,
    ) -> Option<Vec<Vec<ManaRequirement>>> {
        let face = self.default_face(id)?;
        self.locked_cost_options(face.mana_cost, variables, false)
    }

    #[must_use]
    pub(crate) fn locked_mana_cost_options_for_face(
        &self,
        face: vizier_content_magic::FaceDefId,
        variables: &BTreeMap<VariableId, GameInt>,
    ) -> Option<Vec<Vec<ManaRequirement>>> {
        self.locked_cost_options(self.catalog.face(face)?.mana_cost, variables, false)
    }

    #[must_use]
    pub fn locked_modal_back_mana_cost_with_variables(
        &self,
        id: CardDefId,
        variables: &BTreeMap<VariableId, GameInt>,
    ) -> Option<Vec<ManaRequirement>> {
        self.locked_mana_cost_options_for_face(self.modal_back_face(id)?, variables)?
            .into_iter()
            .next()
    }

    #[must_use]
    pub fn locked_cast_back_mana_cost_with_variables(
        &self,
        id: CardDefId,
        variables: &BTreeMap<VariableId, GameInt>,
    ) -> Option<Vec<ManaRequirement>> {
        self.locked_cost(self.cast_back_cost(id)?, variables)
    }

    pub(super) fn locked_cost(
        &self,
        cost: CostExprId,
        variables: &BTreeMap<VariableId, GameInt>,
    ) -> Option<Vec<ManaRequirement>> {
        self.locked_cost_options(cost, variables, false)?
            .into_iter()
            .next()
    }

    pub(super) fn locked_cost_paying_phyrexian_life(
        &self,
        cost: CostExprId,
        variables: &BTreeMap<VariableId, GameInt>,
    ) -> Option<(Vec<ManaRequirement>, u32)> {
        let symbols = &self.catalog.cost(cost)?.symbols;
        let count = u32::try_from(
            symbols
                .iter()
                .filter(|symbol| matches!(symbol, ManaSymbol::Phyrexian(_)))
                .count(),
        )
        .ok()?;
        if count == 0 {
            return None;
        }
        let life = count.checked_mul(2)?;
        self.locked_cost_payment_options(cost, variables)?
            .into_iter()
            .find(|option| option.life == life)
            .map(|option| (option.requirements, option.life))
    }

    pub(crate) fn locked_cost_options(
        &self,
        cost: CostExprId,
        variables: &BTreeMap<VariableId, GameInt>,
        pay_phyrexian_life: bool,
    ) -> Option<Vec<Vec<ManaRequirement>>> {
        let options = self.locked_cost_payment_options(cost, variables)?;
        let selected_life = if pay_phyrexian_life {
            options.iter().map(|option| option.life).max()?
        } else {
            0
        };
        Some(
            options
                .into_iter()
                .filter(|option| option.life == selected_life)
                .map(|option| option.requirements)
                .collect(),
        )
    }
}
