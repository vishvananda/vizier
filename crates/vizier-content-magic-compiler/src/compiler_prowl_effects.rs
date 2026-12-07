//! Ordinary instructions needed beside prowl; each lowers through existing effects.
use crate::{AbilityAst, EffectSpec, ResolutionNumberExpression};

pub(super) fn damage_count_tokens(
    token: crate::TokenSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![],
            vec![EffectSpec::CreateToken {
                count: ResolutionNumberExpression::OpponentsDamageThisTurn,
                token,
            }],
            None,
        ),
        "spell.create_damage_count_tokens",
        "object.create_token",
    )
}

pub(super) fn exile_from_library(
    target: crate::TargetSpecPredicate,
    count: u16,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(target)],
            vec![EffectSpec::Primitive(
                crate::EffectPrimitive::SearchRegion {
                    plan: crate::LibrarySearchPlan::Fixed {
                        owner: crate::EffectPlayer::Target,
                        count,
                    },
                    destination: crate::ZoneMoveDestination::SharedRegion {
                        region: vizier_rules::RegionKind::Exile,
                        placement: crate::ZoneMovePlacement::Top,
                    },
                    optional: false,
                },
            )],
            None,
        ),
        "spell.target_library_exile",
        "library.search_target_exile",
    )
}
