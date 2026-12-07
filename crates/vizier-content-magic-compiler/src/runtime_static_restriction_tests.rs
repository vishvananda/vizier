mod tests {
    use crate::runtime_test_support::{
        static_additional_block_capacity_program, static_attack_basic_land_requirement_program,
        static_block_power_restriction_program,
    };
    use crate::*;
    use vizier_rules::ProgramKind;

    #[test]
    fn decodes_only_the_canonical_static_restriction_shape() {
        let program = static_block_power_restriction_program(2);
        assert_eq!(
            decode_static_restriction(&program),
            Ok(StaticRestriction::CantBlockAttackerPowerAtLeast { minimum_power: 2 })
        );

        let mut invalid = program;
        invalid.kind = ProgramKind::Resolution;
        assert_eq!(
            decode_static_restriction(&invalid),
            Err(StaticRestrictionError)
        );

        assert_eq!(
            decode_static_restriction(&static_additional_block_capacity_program(1)),
            Ok(StaticRestriction::AdditionalBlockCapacity { additional: 1 })
        );
        assert_eq!(
            decode_static_restriction(&static_attack_basic_land_requirement_program(
                BasicLandType::Island,
            )),
            Ok(
                StaticRestriction::CantAttackUnlessDefenderControlsBasicLand {
                    land_type: BasicLandType::Island,
                }
            )
        );
        assert_eq!(
            decode_static_restriction(
                &crate::runtime_test_support::static_untap_restriction_program(
                    UntapRestrictionSubject::Source,
                )
            ),
            Ok(StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: UntapRestrictionSubject::Source,
            })
        );
        assert_eq!(
            decode_static_restriction(
                &crate::runtime_test_support::static_untap_restriction_program(
                    UntapRestrictionSubject::CreaturePowerAtLeast { minimum_power: 3 },
                )
            ),
            Ok(StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: UntapRestrictionSubject::CreaturePowerAtLeast { minimum_power: 3 },
            })
        );
        assert_eq!(
            decode_static_restriction(
                &crate::runtime_test_support::static_untap_restriction_program(
                    UntapRestrictionSubject::PermanentTypeAndColor {
                        permanent_type: PermanentType::Creature,
                        color: ManaColor::Blue,
                    },
                )
            ),
            Ok(StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: UntapRestrictionSubject::PermanentTypeAndColor {
                    permanent_type: PermanentType::Creature,
                    color: ManaColor::Blue,
                },
            })
        );
        assert_eq!(
            decode_static_restriction(
                &crate::runtime_test_support::static_untap_restriction_program(
                    UntapRestrictionSubject::PermanentTypeAndKeyword {
                        permanent_type: PermanentType::Creature,
                        keyword: GrantedKeyword::Flying,
                    },
                )
            ),
            Ok(StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: UntapRestrictionSubject::PermanentTypeAndKeyword {
                    permanent_type: PermanentType::Creature,
                    keyword: GrantedKeyword::Flying,
                },
            })
        );
        assert_eq!(
            decode_static_restriction(&crate::runtime_test_support::constant_restriction_program(
                Vec::new(),
                vizier_rules::RestrictionKind::CantAttack,
            )),
            Ok(StaticRestriction::CantAttack)
        );
        assert_eq!(
            decode_static_restriction(
                &crate::runtime_test_support::static_untap_restriction_program(
                    UntapRestrictionSubject::PermanentTypeAndBasicLandType {
                        permanent_type: PermanentType::Land,
                        land_type: BasicLandType::Island,
                    },
                )
            ),
            Ok(StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: UntapRestrictionSubject::PermanentTypeAndBasicLandType {
                    permanent_type: PermanentType::Land,
                    land_type: BasicLandType::Island,
                },
            })
        );
        assert_eq!(
            decode_static_restriction(
                &crate::runtime_test_support::static_untap_restriction_program(
                    UntapRestrictionSubject::CreatureWithoutKeyword {
                        keyword: GrantedKeyword::Flying,
                    },
                )
            ),
            Ok(StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: UntapRestrictionSubject::CreatureWithoutKeyword {
                    keyword: GrantedKeyword::Flying,
                },
            })
        );
        assert_eq!(
            decode_static_restriction(
                &crate::runtime_test_support::static_players_skip_untap_steps_program(),
            ),
            Ok(StaticRestriction::PlayersSkipUntapSteps)
        );
        assert_eq!(
            decode_static_restriction(
                &crate::runtime_test_support::static_redirect_unblocked_combat_damage_to_self_program(),
            ),
            Ok(StaticRestriction::RedirectUnblockedCombatDamageToSource)
        );

        let expansion = "ARN".parse::<ExpansionCode>().expect("expansion");
        let expansion_program = crate::runtime_test_support::constant_restriction_program(
            vec![i64::try_from(expansion.raw()).expect("packed expansion")],
            vizier_rules::RestrictionKind::CantCastSpellsOrPlayLandsFromOriginalExpansion,
        );
        assert_eq!(
            decode_static_restriction(&expansion_program),
            Ok(StaticRestriction::CantCastSpellsOrPlayLandsFromOriginalExpansion { expansion })
        );
        let invalid = crate::runtime_test_support::constant_restriction_program(
            vec![-1],
            vizier_rules::RestrictionKind::CantCastSpellsOrPlayLandsFromOriginalExpansion,
        );
        assert_eq!(
            decode_static_restriction(&invalid),
            Err(StaticRestrictionError)
        );
    }
}
