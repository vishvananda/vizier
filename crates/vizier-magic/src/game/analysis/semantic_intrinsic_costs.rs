//! Only printed spell-owned cost adjustments may alias the public spell to
//! its private pre-cast occurrence. Historical external sources stay bound
//! through their ordinary recipient disclosure.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{SemanticCostSource, semantic_costs::SemanticPaidCost};
use crate::CardPack;
use crate::state::{CardLikeRepresentation, GameInt, LockedCost, RulesSource};

#[derive(Clone, Copy, Default)]
pub(super) struct IntrinsicSpellCosts {
    pub(super) target_count: bool,
    pub(super) self_reduction: bool,
}

#[cfg(test)]
#[path = "semantic_intrinsic_costs_tests.rs"]
mod tests;

impl IntrinsicSpellCosts {
    pub(super) fn for_card<O, C, T, E>(
        pack: &CardPack,
        card: &CardLikeRepresentation<O, C, T, E>,
    ) -> Self {
        if card.face.face_down.is_some() || card.copy.is_some() {
            return Self::default();
        }
        let catalog = pack.catalog();
        let spell = pack.spell_ability_definition_for_face(card.face.face);
        // A counted additional cost that makes its spell cheaper is a
        // reduction of the spell by itself (rule 601.2f).
        let counted_reduction = spell.is_some_and(|spell| {
            spell.additional_costs.iter().any(|cost| {
                matches!(cost, vizier_content_magic::AdditionalCostDefinition::Counted { reduces, .. }
                    if *reduces > 0)
            })
        });
        Self {
            target_count: spell.is_some_and(|spell| spell.target_count_cost_increase.is_some()),
            self_reduction: counted_reduction
                || catalog.face(card.face.face).is_some_and(|face| {
                    // Undaunted is a keyword of the face and has no program
                    // (rule 702.125a).
                    let undaunted = catalog
                        .registries
                        .keywords
                        .id_for("Undaunted")
                        .is_some_and(|keyword| face.keywords.contains(&keyword));
                    undaunted
                        || face
                            .abilities
                            .iter()
                            .filter_map(|id| catalog.ability(*id))
                            .flat_map(|ability| &ability.programs.continuous)
                            .filter_map(|id| catalog.program(*id))
                            .any(printed_self_reduction)
                }),
        }
    }

    pub(super) fn export(
        self,
        cost: &LockedCost,
        before: &RulesSource,
        after: &RulesSource,
    ) -> Option<LockedCost> {
        if !self.target_count && !self.self_reduction {
            return None;
        }
        let mut cost = cost.clone();
        let mut changed = false;
        for (allowed, adjustments) in [
            (self.target_count, &mut cost.increases),
            (self.self_reduction, &mut cost.reductions),
        ] {
            for adjustment in adjustments {
                if allowed && adjustment.amount > GameInt::ZERO && adjustment.source == *before {
                    adjustment.source = after.clone();
                    changed = true;
                }
            }
        }
        changed.then_some(cost)
    }

    pub(super) fn has_self_adjustment(
        self,
        paid: &SemanticPaidCost,
        source: SemanticCostSource,
    ) -> bool {
        paid.locked.as_ref().is_some_and(|locked| {
            [
                (self.target_count, &locked.increases),
                (self.self_reduction, &locked.reductions),
            ]
            .into_iter()
            .any(|(allowed, adjustments)| {
                allowed
                    && adjustments.iter().any(|adjustment| {
                        adjustment.source == source && adjustment.amount > GameInt::ZERO
                    })
            })
        })
    }
}

fn printed_self_reduction(program: &vizier_rules::Program) -> bool {
    if vizier_content_magic::decode_affinity(program).is_some() {
        return true;
    }
    let Ok(modifier) = vizier_content_magic::decode_static_cost_modifier(program) else {
        return false;
    };
    // Classify the entire engine vocabulary so new modifiers require review.
    match modifier {
        vizier_content_magic::StaticCostModifier::SelfSpellReductionByCount { .. }
        | vizier_content_magic::StaticCostModifier::SelfSpellReductionIfBargained { .. }
        | vizier_content_magic::StaticCostModifier::SelfSpellReductionIfControllerAttacked { .. }
        | vizier_content_magic::StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature {
            ..
        }
        | vizier_content_magic::StaticCostModifier::SelfSpellReductionIfControlsSubtype { .. }
        | vizier_content_magic::StaticCostModifier::SelfSpellReductionIfOpponentCounters { .. }
        | vizier_content_magic::StaticCostModifier::SelfSpellReductionIfCondition { .. }
        | vizier_content_magic::StaticCostModifier::SelfSpellReductionIfTargetMatches { .. } => {}
        vizier_content_magic::StaticCostModifier::MorphCostIncrease { .. }
        | vizier_content_magic::StaticCostModifier::Spell { .. }
        | vizier_content_magic::StaticCostModifier::InstantSorcerySpellReduction { .. }
        | vizier_content_magic::StaticCostModifier::FilteredSpellIncrease { .. }
        | vizier_content_magic::StaticCostModifier::FilteredSpellReduction { .. }
        | vizier_content_magic::StaticCostModifier::SpellSubtypeReduction { .. }
        | vizier_content_magic::StaticCostModifier::SpellReduction { .. }
        | vizier_content_magic::StaticCostModifier::SpellChosenCardTypeReduction { .. }
        | vizier_content_magic::StaticCostModifier::FilteredSpellAdjustment { .. }
        | vizier_content_magic::StaticCostModifier::SpellTargetReduction { .. }
        | vizier_content_magic::StaticCostModifier::SpellColored { .. }
        | vizier_content_magic::StaticCostModifier::ActivatedAbility { .. }
        | vizier_content_magic::StaticCostModifier::ActivationAdjustment { .. }
        | vizier_content_magic::StaticCostModifier::ControllerNonmanaActivationReduction { .. }
        | vizier_content_magic::StaticCostModifier::SpellSacrificeSwampPerBlackManaSymbol
        | vizier_content_magic::StaticCostModifier::ActivatedAbilitySacrificeSwampPerBlackManaSymbol => {
            return false;
        }
    }
    true
}
