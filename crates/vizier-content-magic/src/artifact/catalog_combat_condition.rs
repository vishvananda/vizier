//! The declaration-time restrictions that evaluate live conditions.

use crate::{
    PermanentSetCondition, PermanentSetPredicate, PermanentSetQuantifier, StaticContribution,
    StaticObjectRelation, StaticOperation,
};

pub(super) fn permits(
    condition: &PermanentSetCondition,
    contribution: &StaticContribution,
    operation: &StaticOperation,
    creature: Option<crate::CardTypeId>,
) -> bool {
    // A guard program reads no characteristic of layer 6 or later, and the
    // engine asks it at each declaration, on whichever object is selected.
    if matches!(condition.quantifier, PermanentSetQuantifier::Program(_)) {
        return matches!(
            operation,
            StaticOperation::CantAttack
                | StaticOperation::CantBlock
                | StaticOperation::AttacksEachCombatIfAble
                | StaticOperation::CantBeBlockedByMoreThanOne
                | StaticOperation::CantAttackUnlessOtherCreaturesAttack { .. }
                | StaticOperation::CantBeBlockedByBlockerPowerAtLeast { .. }
                | StaticOperation::CantBeBlockedByDescribed { .. }
                | StaticOperation::CantBlockDescribed { .. }
                | StaticOperation::AttachOnlyTo { .. }
                | StaticOperation::RequiredBlockers { .. }
                | StaticOperation::DraggedAttackers { .. }
                | StaticOperation::RequiredCompanion { .. }
                | StaticOperation::ByPlayer { .. }
                | StaticOperation::AdditionalBlockCapacity { .. }
                | StaticOperation::AssignCombatDamageUsingToughness
                | StaticOperation::CantActivateAbilities
                | StaticOperation::Prohibited(_)
                | StaticOperation::CanAttackAsThoughNoDefender
                | StaticOperation::CantAttackSourceControllerUnlessPaid { .. }
                | StaticOperation::CantBlockSourceControllerUnlessPaid { .. }
                | StaticOperation::CantAttackUnlessControllerPays { .. }
                | StaticOperation::CantBlockUnlessControllerPays { .. }
                | StaticOperation::CantBeBlockedExceptByThreeOrMore
                | StaticOperation::MayAssignCombatDamageAsUnblocked
                | StaticOperation::CantBeTargetedBy { .. }
        );
    }
    let selector = &contribution.selector;
    if condition.negated
        || !selector.excluded_permanent_types.is_empty()
        || !selector.subtypes.is_empty()
        || selector.supertype.is_some()
        || selector.color.is_some()
        || selector.object_filter.is_some()
        || selector.predicate.is_some()
        || selector.tapped.is_some()
        || selector.source_tapped.is_some()
        || selector.attacking
        || selector.blocking
    {
        return false;
    }
    let creature_only = creature.is_some_and(|id| selector.permanent_types == [id]);
    // The guards here read the Aura controller's graveyard, the attached
    // creature's color or an already derived permanent set. None depends on
    // whether the enchanted creature may block or be blocked.
    if selector.object_relation == StaticObjectRelation::AttachedToSource {
        // The guard itself states that the enchanted permanent is a creature.
        if let (
            StaticOperation::CantBlock,
            PermanentSetQuantifier::AttachedObjectHasCardType(kind),
        ) = (operation, &condition.quantifier)
        {
            return creature == Some(*kind)
                && condition.predicate == PermanentSetPredicate::default();
        }
        // The turn of the Aura's controller, which no combat rule changes.
        let by_turn = PermanentSetPredicate {
            source_controller_turn: condition.predicate.source_controller_turn,
            ..PermanentSetPredicate::default()
        };
        return creature_only
            && match (operation, &condition.quantifier) {
                (
                    StaticOperation::CantBlock,
                    PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(_)
                    | PermanentSetQuantifier::AttachedObjectHasColor(_),
                )
                | (
                    StaticOperation::CantBeBlockedByBlockerPowerAtLeast {
                        minimum_power: i64::MIN,
                    },
                    PermanentSetQuantifier::AttachedObjectHasColor(_),
                ) => condition.predicate == PermanentSetPredicate::default(),
                (
                    StaticOperation::CantBeBlockedByBlockerPowerAtLeast {
                        minimum_power: i64::MIN,
                    },
                    PermanentSetQuantifier::AnyPermanent,
                ) => {
                    condition.predicate.controller
                        == Some(crate::PermanentSetController::SourceController)
                        && !condition.predicate.required_subtypes.is_empty()
                        || condition.predicate.source_controller_turn.is_some()
                            && condition.predicate == by_turn
                }
                _ => false,
            };
    }
    selector.object_relation == StaticObjectRelation::Source
        && (selector.permanent_types.is_empty() || creature_only)
        && condition.predicate == PermanentSetPredicate::default()
        && matches!(
            (operation, &condition.quantifier),
            (
                StaticOperation::CantBeBlockedByBlockerPowerAtLeast {
                    minimum_power: i64::MIN
                },
                PermanentSetQuantifier::SourceControllerCardsDrawnThisTurnAtLeast(1..)
                    | PermanentSetQuantifier::SourceControllerSpellsCastThisTurnAtLeast(_, 1..)
            ) | (
                StaticOperation::CantBeBlockedByMoreThanOne,
                PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(_)
            ) | (
                // Unleash reads a counter, which no layer changes.
                StaticOperation::CantBlock,
                PermanentSetQuantifier::SourceCounterCountAtLeast { .. }
            ) | (
                StaticOperation::CantAttackUnlessOtherCreaturesAttack { minimum: 1 },
                PermanentSetQuantifier::SourceCounterCountExact { count: 0, .. }
            )
        )
}
