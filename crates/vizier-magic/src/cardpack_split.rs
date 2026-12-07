use vizier_content_magic::{CardDefId, CostExprId, FaceDefId, Layout, ManaSymbol};

use super::CardPack;

impl CardPack {
    /// Returns the two castable halves of a split card in printed order.
    pub(crate) fn split_halves(&self, card: CardDefId) -> Option<[FaceDefId; 2]> {
        let definition = self.catalog.card(card)?;
        if definition.layout != Layout::Split {
            return None;
        }
        match definition.faces.as_slice() {
            [left, right] => Some([*left, *right]),
            [left, right, _] if self.has_keyword(card, "Fuse") => Some([*left, *right]),
            _ => None,
        }
    }

    /// Resolves a cast choice only within the card that supplies that half.
    pub(crate) fn split_half(&self, card: CardDefId, face: FaceDefId) -> Option<FaceDefId> {
        (self.split_halves(card)?.contains(&face) || self.fused_face(card) == Some(face))
            .then_some(face)
    }

    pub(crate) fn fused_face(&self, card: CardDefId) -> Option<FaceDefId> {
        let definition = self.catalog.card(card)?;
        (definition.layout == Layout::Split && self.has_keyword(card, "Fuse"))
            .then(|| definition.faces.get(2).copied())
            .flatten()
    }

    /// Bind a fused body's captures and staging to its original typed ability.
    pub(crate) fn fused_spell_body(
        &self,
        ability: &vizier_content_magic::AbilityDefinition,
        ordinal: u32,
    ) -> Option<&vizier_content_magic::AbilityDefinition> {
        let vizier_content_magic::AbilityOwner::Face(face) = ability.owner else {
            return None;
        };
        let card = self.catalog.face(face)?.card;
        if self.fused_face(card) != Some(face) {
            return None;
        }
        let halves = self.split_halves(card)?;
        let index = usize::try_from(ordinal.checked_sub(1)?).ok()?;
        self.spell_ability_definition_for_face(*halves.get(index)?)
    }

    pub(crate) fn split_half_is_instant(&self, face: FaceDefId) -> bool {
        self.catalog.face(face).is_some_and(|definition| {
            self.core_types.instant.is_some_and(|instant| {
                definition.type_line.card_types.contains(&instant)
                    && !self
                        .catalog
                        .registries
                        .card_types
                        .id_for("Sorcery")
                        .is_some_and(|sorcery| definition.type_line.card_types.contains(&sorcery))
            })
        })
    }

    pub(crate) fn face_has_variable_mana_cost(&self, face: FaceDefId) -> bool {
        self.catalog
            .face(face)
            .is_some_and(|definition| self.cost_contains_x(definition.mana_cost))
    }

    pub(crate) fn cost_contains_x(&self, cost: CostExprId) -> bool {
        self.catalog
            .cost(cost)
            .is_some_and(|cost| cost.symbols.contains(&ManaSymbol::Variable))
    }
}

#[cfg(test)]
pub(super) fn assert_split_halves_keep_distinct_costs_types_and_spell_programs() {
    use crate::state::Color;
    use crate::state::ManaRequirement;
    use std::collections::BTreeMap;
    use vizier_content_magic::AbilityDefinition;
    use vizier_content_magic::{ReminderPolicy, RulesTextRenderer};

    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a709","name":"Left // Right","layout":"split","card_faces":[{"name":"Left","mana_cost":"{B}","type_line":"Sorcery","oracle_text":"Target player discards a card."},{"name":"Right","mana_cost":"{2}{R}","type_line":"Instant","oracle_text":"Destroy target artifact."}]}"#;
    let pack = CardPack::from_json_lines(source).expect("generic split card");
    let card = pack.id_for_name("Left // Right").expect("split card");
    let text = RulesTextRenderer::new(pack.catalog(), ReminderPolicy::None).render_card(card);
    assert!(text.is_complete());
    assert_eq!(
        text.plain_text(pack.catalog())
            .expect("rendered split card"),
        "Target player discards a card.\n//\nDestroy target artifact."
    );
    let [left, right] = pack.split_halves(card).expect("two halves");
    assert_eq!(pack.split_half(card, right), Some(right));
    assert!(!pack.split_half_is_instant(left));
    assert!(pack.split_half_is_instant(right));
    assert!(
        pack.spell_ability_definition_for_face(left)
            .and_then(AbilityDefinition::primary_program)
            .is_some()
    );
    assert!(
        pack.spell_ability_definition_for_face(right)
            .and_then(AbilityDefinition::primary_program)
            .is_some()
    );
    assert_ne!(
        pack.spell_ability_definition_for_face(left)
            .and_then(AbilityDefinition::primary_program),
        pack.spell_ability_definition_for_face(right)
            .and_then(AbilityDefinition::primary_program)
    );
    assert_eq!(
        pack.locked_mana_cost_options_for_face(right, &BTreeMap::new()),
        Some(vec![vec![
            ManaRequirement::Generic(2_i64.into()),
            ManaRequirement::Colored(Color::Red, 1_i64.into())
        ]])
    );
}
