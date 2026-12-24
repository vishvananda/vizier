use vizier_core::CanonicalHasher;

use crate::{
    PermanentSetColor, PermanentSetCondition, PermanentSetController, PermanentSetQuantifier,
    SourceControllerTurnScope,
};

pub(super) fn hash(hash: &mut CanonicalHasher, condition: Option<&PermanentSetCondition>) {
    let Some(condition) = condition else {
        hash.bool(false);
        return;
    };
    hash.bool(true);
    hash.bool(condition.negated);
    let predicate = &condition.predicate;
    super::hash_dense_ids(hash, &predicate.card_types);
    if !predicate.required_supertypes.is_empty() {
        hash.tag(64);
        super::hash_dense_ids(hash, &predicate.required_supertypes);
    }
    super::hash_dense_ids(hash, &predicate.required_subtypes);
    super::hash_dense_ids(hash, &predicate.excluded_subtypes);
    match predicate.controller {
        None => hash.tag(0),
        Some(PermanentSetController::SourceController) => hash.tag(1),
        Some(PermanentSetController::OpponentOfSourceController) => hash.tag(3),
        Some(PermanentSetController::AttachedObjectController) => hash.tag(4),
        Some(PermanentSetController::SourceChosenPlayer { slot }) => {
            hash.tag(2);
            hash.u32(u32::from(slot));
        }
    }
    // The comparison is hashed with the color it compares, so a condition
    // that only asks for a member keeps the identity it already published.
    match condition.quantifier {
        PermanentSetQuantifier::OpponentCountersAtLeast(condition) => {
            hash.tag(13);
            hash.i64(condition.counter.runtime_tag());
            hash.u32(condition.count);
        }
        PermanentSetQuantifier::SourceControllerControlsOwnCommander => hash.tag(16),
        PermanentSetQuantifier::SourceControllerHandEmpty => hash.tag(14),
        PermanentSetQuantifier::SourceEquipped => hash.tag(25),
        PermanentSetQuantifier::SourceControllerHandSizeAtLeast(minimum) => {
            hash.tag(24);
            hash.u32(minimum);
        }
        PermanentSetQuantifier::SourceControllerLifeAtMost(threshold) => {
            hash.tag(19);
            hash.i64(threshold);
        }
        PermanentSetQuantifier::SourceControllerGainedLifeThisTurn => hash.tag(17),
        PermanentSetQuantifier::SourceControllerSpellsCastThisTurnAtLeast(qualifier, minimum) => {
            hash.tag(27);
            hash.tag(qualifier.map_or(0, crate::SpellCastQualifier::tag));
            hash.u32(minimum);
        }
        PermanentSetQuantifier::SourceControllerCardsDrawnThisTurnAtLeast(minimum) => {
            hash.tag(26);
            hash.u32(minimum);
        }
        PermanentSetQuantifier::SourceControllerCelebration => hash.tag(18),
        PermanentSetQuantifier::SourceControllerMaxSpeed => hash.tag(11),
        PermanentSetQuantifier::SourceControllerHasCitysBlessing => hash.tag(12),
        PermanentSetQuantifier::SourceControllerHasEnduringStory => hash.tag(20),
        PermanentSetQuantifier::SourceCounterCountExact { counter, count } => {
            hash.tag(6);
            hash.i64(counter.runtime_tag());
            hash.u32(count);
        }
        PermanentSetQuantifier::SourceCounterCountAtLeast { counter, count } => {
            hash.tag(7);
            hash.i64(counter.runtime_tag());
            hash.u32(count);
        }
        PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(count) => {
            hash.tag(8);
            hash.u32(count);
        }
        PermanentSetQuantifier::CountAtLeast(count) => {
            hash.tag(10);
            hash.u32(count);
            match predicate.color {
                None => hash.tag(0),
                Some(PermanentSetColor::Constant(color)) => {
                    hash.tag(1);
                    super::hash_mana_color(hash, color);
                }
                Some(PermanentSetColor::SourceChosenColor { slot }) => {
                    hash.tag(2);
                    hash.u32(u32::from(slot));
                }
                Some(PermanentSetColor::AnyOfTwo(first, second)) => {
                    hash.tag(3);
                    super::hash_mana_color(hash, first);
                    super::hash_mana_color(hash, second);
                }
            }
        }
        PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(count) => {
            hash.tag(15);
            hash.u32(count);
        }
        PermanentSetQuantifier::SourceControllerGraveyardCardTypesAtLeast(count) => {
            hash.tag(9);
            hash.u32(count);
        }
        PermanentSetQuantifier::AttachedObjectHasColor(color) => {
            hash.tag(22);
            super::hash_mana_color(hash, color);
        }
        PermanentSetQuantifier::AttachedObjectControllerControlsAnother(kind) => {
            hash.tag(23);
            hash.u32(kind.index());
        }
        PermanentSetQuantifier::AttachedObjectHasCardType(card_type) => {
            hash.tag(21);
            hash.u32(card_type.index());
        }
        PermanentSetQuantifier::AttachedObjectHasOtherAura => hash.tag(23),
        PermanentSetQuantifier::Program(program) => {
            hash.tag(28);
            hash.u32(program.index());
        }
        quantifier => match (predicate.color, quantifier) {
            (None, PermanentSetQuantifier::AnyPermanent) => hash.tag(0),
            (Some(PermanentSetColor::Constant(color)), PermanentSetQuantifier::AnyPermanent) => {
                hash.tag(1);
                super::hash_mana_color(hash, color);
            }
            (
                Some(PermanentSetColor::SourceChosenColor { slot }),
                PermanentSetQuantifier::AnyPermanent,
            ) => {
                hash.tag(2);
                hash.u32(u32::from(slot));
            }
            (
                Some(PermanentSetColor::AnyOfTwo(first, second)),
                PermanentSetQuantifier::AnyPermanent,
            ) => {
                hash.tag(22);
                super::hash_mana_color(hash, first);
                super::hash_mana_color(hash, second);
            }
            (None, PermanentSetQuantifier::UniqueMostCommonColor) => hash.tag(3),
            (
                Some(PermanentSetColor::Constant(color)),
                PermanentSetQuantifier::UniqueMostCommonColor,
            ) => {
                hash.tag(4);
                super::hash_mana_color(hash, color);
            }
            (
                Some(PermanentSetColor::SourceChosenColor { slot }),
                PermanentSetQuantifier::UniqueMostCommonColor,
            ) => {
                hash.tag(5);
                hash.u32(u32::from(slot));
            }
            _ => hash.tag(255),
        },
    }
    hash.bool(predicate.nontoken);
    match predicate.original_expansion {
        None => hash.bool(false),
        Some(expansion) => {
            hash.bool(true);
            hash.u64(expansion.raw());
        }
    }
    hash.bool(predicate.exclude_source);
    if let Some(land_type) = predicate.attached_basic_land_type {
        // Values 1 and 2 remain the published turn-scope suffixes below.
        // Keep absent attached-land conditions byte-for-byte stable while
        // reserving an otherwise disjoint suffix for the new typed predicate.
        hash.tag(64 + land_type.runtime_bit());
    }
    // Absent turn scopes contribute nothing, so conditions compiled before the
    // scope existed keep their published evidence hashes.
    match predicate.source_controller_turn {
        None => {}
        Some(SourceControllerTurnScope::ActivePlayer) => hash.tag(1),
        Some(SourceControllerTurnScope::NonActivePlayer) => hash.tag(2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delirium_and_threshold_have_distinct_condition_hashes() {
        two_color_set_hash_includes_both_colors();
        let hashes = [
            PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(4),
            PermanentSetQuantifier::SourceControllerGraveyardCardTypesAtLeast(4),
        ]
        .map(|quantifier| {
            let condition = PermanentSetCondition {
                quantifier,
                predicate: crate::PermanentSetPredicate::default(),
                negated: false,
            };
            let mut hasher = CanonicalHasher::new(b"condition-test");
            hash(&mut hasher, Some(&condition));
            hasher.finish()
        });
        assert_ne!(hashes[0], hashes[1]);
    }

    fn two_color_set_hash_includes_both_colors() {
        let hash_condition = |first, second| {
            let condition = PermanentSetCondition {
                quantifier: PermanentSetQuantifier::AnyPermanent,
                predicate: crate::PermanentSetPredicate {
                    color: Some(PermanentSetColor::AnyOfTwo(first, second)),
                    ..crate::PermanentSetPredicate::default()
                },
                negated: false,
            };
            let mut hasher = CanonicalHasher::new(b"condition-test");
            hash(&mut hasher, Some(&condition));
            hasher.finish()
        };
        assert_ne!(
            hash_condition(crate::ManaColor::Black, crate::ManaColor::Green),
            hash_condition(crate::ManaColor::Black, crate::ManaColor::Blue),
        );
        assert_ne!(
            hash_condition(crate::ManaColor::Black, crate::ManaColor::Green),
            hash_condition(crate::ManaColor::Red, crate::ManaColor::Green),
        );
    }
}
