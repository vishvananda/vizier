//! Typed selectable back faces and their printed casting costs.
use crate::CardPack;
use vizier_content_magic::{CardDefId, FaceDefId, Layout};

impl CardPack {
    /// Back face selectable as a spell, under its own casting permission.
    pub(crate) fn cast_back_face(&self, id: CardDefId) -> Option<FaceDefId> {
        self.modal_back_face(id)
            .or_else(|| {
                vizier_content_magic::prototype_face(self.catalog(), id).map(|face| face.id)
            })
            .or_else(|| {
                let card = self.catalog().card(id)?;
                (card.layout == Layout::Transform
                    && card.faces.len() == 2
                    && (self.default_face(id)?.disturb_cost.is_some()
                        || self.default_face(id)?.converted_cast_cost.is_some()
                        || self.is_battle_card(id)))
                .then(|| card.faces[1])
            })
    }

    /// A battle is cast transformed by its defeat (rule 310.12b).
    pub(crate) fn is_battle_card(&self, id: CardDefId) -> bool {
        self.damageable_types()[2].is_some_and(|battle| {
            self.default_face(id)
                .is_some_and(|face| face.type_line.card_types.contains(&battle))
        })
    }

    pub(crate) fn cast_back_cost(&self, id: CardDefId) -> Option<vizier_content_magic::CostExprId> {
        self.default_face(id)?
            .disturb_cost
            .or(self.default_face(id)?.converted_cast_cost)
            .or_else(|| Some(self.catalog().face(self.cast_back_face(id)?)?.mana_cost))
    }

    pub(crate) fn cast_back_has_variable_mana_cost(&self, id: CardDefId) -> bool {
        self.cast_back_cost(id)
            .and_then(|cost| self.catalog().cost(cost))
            .is_some_and(|cost| {
                cost.symbols
                    .contains(&vizier_content_magic::ManaSymbol::Variable)
            })
    }
}
