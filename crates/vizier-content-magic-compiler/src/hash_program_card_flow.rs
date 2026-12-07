//! Stable semantic hashes for global card-flow effects.
use super::{CanonicalHasher, special};
use crate::{HandResetDraw, HandResetMovement, HandShufflePlayers};

pub(super) fn hash_global_card_flow(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) {
    if matches!(
        effect,
        crate::EffectSpec::Primitive(crate::EffectPrimitive::SearchRegion { optional: true, .. })
    ) {
        hash.bytes(b"optional-region-search-v1");
    }
    match effect {
        crate::EffectSpec::Primitive(crate::EffectPrimitive::SearchRegion {
            plan: crate::LibrarySearchPlan::Selected { owner, choice },
            destination,
            ..
        }) => {
            hash.bytes(b"selected-region-search-v1");
            special::hash_effect_player(hash, *owner);
            special::hash_zone_move_destination(hash, *destination);
            super::search_selection::hash_choice(hash, choice);
        }
        crate::EffectSpec::ResetHands {
            players,
            movement,
            draw,
        } => {
            hash_hand_reset(hash, *players, *movement, *draw);
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::SearchRegion {
            plan: crate::LibrarySearchPlan::Fixed { owner, count },
            destination,
            optional: _,
        }) => {
            hash.tag(74);
            special::hash_effect_player(hash, *owner);
            special::hash_zone_move_destination(hash, *destination);
            hash.i64(i64::from(*count));
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::SearchRegion {
            plan: crate::LibrarySearchPlan::TargetHandSizeAfterMovingHandToLibrary,
            destination:
                crate::ZoneMoveDestination::PlayerRegion {
                    region: vizier_rules::RegionKind::Hand,
                    player: crate::EffectPlayer::Target,
                    placement: crate::ZoneMovePlacement::Top,
                },
            optional: _,
        }) => hash.tag(crate::semantic_tag::objects::EFFECT_TARGET_HAND_TO_LIBRARY_THEN_SEARCH),
        crate::EffectSpec::Primitive(crate::EffectPrimitive::SearchRegion {
            plan: crate::LibrarySearchPlan::BasicLandToBattlefield { tapped },
            destination,
            optional: _,
        }) => {
            hash.tag(74);
            special::hash_effect_player(hash, crate::EffectPlayer::AbilityController);
            special::hash_zone_move_destination(hash, *destination);
            hash.i64(1);
            hash.bool(*tapped);
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::SearchRegion { .. }) => {
            unreachable!("invalid library-search plan and destination")
        }
        _ => unreachable!("global card-flow effect"),
    }
}

fn hash_hand_reset(
    hash: &mut CanonicalHasher,
    players: HandShufflePlayers,
    movement: HandResetMovement,
    draw: HandResetDraw,
) {
    use HandResetDraw::{Fixed, MovedFromHand};
    use HandResetMovement::{Discard, ShuffleIntoLibrary};
    use HandShufflePlayers::{AbilityController, All};

    if let HandResetDraw::MovedFromHandPlus(bonus) = draw {
        hash.bytes(b"effect.reset-hands-receipt-offset-v1");
        hash.bool(players == AbilityController);
        hash.tag(match movement {
            Discard => 1,
            ShuffleIntoLibrary {
                include_graveyard: false,
            } => 2,
            ShuffleIntoLibrary {
                include_graveyard: true,
            } => 3,
        });
        hash.i64(i64::from(bonus));
        return;
    }
    match (players, movement, draw) {
        (All, Discard, Fixed(count)) => {
            hash.tag(63);
            hash.i64(count);
        }
        (
            All,
            ShuffleIntoLibrary {
                include_graveyard: true,
            },
            Fixed(count),
        ) => {
            hash.tag(73);
            hash.i64(count);
        }
        (
            All,
            ShuffleIntoLibrary {
                include_graveyard: false,
            },
            MovedFromHand,
        ) => hash.tag(160),
        (
            AbilityController,
            ShuffleIntoLibrary {
                include_graveyard: false,
            },
            MovedFromHand,
        ) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::players::EFFECT_SHUFFLE_CONTROLLER_HAND_THEN_DRAW,
            );
        }
        _ => {
            hash.bytes(b"effect.reset-hands-v1");
            hash.bool(players == AbilityController);
            hash.tag(match movement {
                Discard => 1,
                ShuffleIntoLibrary {
                    include_graveyard: false,
                } => 2,
                ShuffleIntoLibrary {
                    include_graveyard: true,
                } => 3,
            });
            hash.bool(matches!(draw, Fixed(_)));
            if let Fixed(count) = draw {
                hash.i64(count);
            }
        }
    }
}
