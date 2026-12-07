use vizier_rules::{Program, RestrictionKind};

use crate::{AbilityAst, EffectSpec, StaticRuleEffect};

#[path = "compiler_static_replacement_entry_exile.rs"]
mod entry_exile;
pub(crate) use entry_exile::ability as exile_for_entry_counters;
#[path = "compiler_static_replacement_entry_tapped.rs"]
mod entry_tapped;
#[cfg(test)]
#[path = "compiler_static_replacement_flagbearer.rs"]
pub(crate) mod flagbearer;
#[path = "compiler_static_replacement_life_gain.rs"]
mod life_gain;
#[cfg(test)]
#[path = "compiler_static_replacement_opponent_entry.rs"]
mod opponent_entry;
#[path = "compiler_static_replacement_tapped.rs"]
mod tapped;

#[cfg(feature = "oracle-grammar")]
pub(crate) use {
    entry_tapped::typed as types_enter_tapped, life_gain::increase_life_gain,
    tapped::all as permanents_enter_tapped,
};

pub(crate) fn effect_discard_may_topdeck() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticEffectDiscardMayTopdeck(
            StaticRuleEffect::DiscardMayTopdeck,
        )),
        "replacement.effect_discard_may_topdeck",
        "discard.effect_optional_library_top",
    )
}

pub(crate) fn optional_skip_draw_step_gain_life(
    life: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::OmitDrawStep {
            optional: true,
            life_gain: Some(life),
        }),
        "replacement.optional_skip_draw_step_gain_life",
        "draw.optional_skip_step_gain_life",
    )
}

pub(crate) fn draw_reveal_top_creature() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticEffectDiscardMayTopdeck(
            StaticRuleEffect::ReplaceDrawWithRevealTopCreature,
        )),
        "replacement.draw_reveal_top_creature",
        "draw.reveal_top_creature_replacement",
    )
}

pub(crate) fn revealed_draw_denial(life: i64) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::RevealedDrawDeniableForLife { life }),
        "replacement.revealed_draw_deniable_for_life",
        "draw.reveal_other_player_pay_life",
    )
}

pub(super) fn wind_counter_untap() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticUntapRestriction(
            crate::UntapRestrictionSubject::PermanentsWithCounter {
                counter: crate::CounterKind::Wind,
            },
        )),
        "replacement.untap_wind_counters",
        "turn.untap_wind_counter_replacement",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if matches!(
        effect,
        EffectSpec::ReplacementEffect(crate::ReplacementEffectSpec::AuraSacrificeForIndestructible)
    ) {
        return Some(crate::compiler_effects::constant_restriction_program(
            Vec::new(),
            RestrictionKind::AuraSacrificeForIndestructible,
        ));
    }
    if matches!(
        effect,
        EffectSpec::ReplacementEffect(
            crate::ReplacementEffectSpec::EnchantedCreatureWouldDieReturnToHand
        )
    ) {
        return Some(crate::compiler_effects::constant_restriction_program(
            Vec::new(),
            RestrictionKind::EnchantedCreatureWouldDieReturnToHand,
        ));
    }
    if let EffectSpec::ReplacementEffect(crate::ReplacementEffectSpec::Tribute { amount }) = effect
    {
        return Some(vizier_content_magic::tribute::program(*amount));
    }
    if let EffectSpec::ReplacementEffect(crate::ReplacementEffectSpec::Dredge { count }) = effect {
        return Some(crate::compiler_dredge::program(*count));
    }
    if matches!(
        effect,
        EffectSpec::ReplacementEffect(crate::ReplacementEffectSpec::Riot)
    ) {
        return Some(crate::compiler_riot::program());
    }
    if let EffectSpec::ReplacementEffect(crate::ReplacementEffectSpec::Amplify { multiplier }) =
        effect
    {
        return Some(crate::compiler_amplify::program(*multiplier));
    }
    if let EffectSpec::ReplacementEffect(crate::ReplacementEffectSpec::Devour { multiplier }) =
        effect
    {
        return Some(crate::compiler_devour::program(*multiplier));
    }
    if let Some(program) = life_gain::lower_effect(effect) {
        return Some(program);
    }
    if let Some(program) = crate::compiler_static_land_play::lower_effect(effect) {
        return Some(program);
    }
    if matches!(
        effect,
        EffectSpec::ReplacementEffect(crate::ReplacementEffectSpec::ExileCreatureCardsOnEntry)
    ) {
        return Some(entry_exile::program());
    }
    let restriction = match effect {
        EffectSpec::StaticOptionalSkipTurnWhileTapped => {
            RestrictionKind::OptionalSkipTurnWhileTapped
        }
        EffectSpec::OmitDrawStep {
            optional: true,
            life_gain: None,
        } => RestrictionKind::OptionalSkipDrawDuringDrawStep,
        EffectSpec::OmitDrawStep {
            optional: false,
            life_gain: None,
        } => {
            return Some(crate::compiler_effects::mandatory_draw_skip_program());
        }
        EffectSpec::OmitDrawStep {
            optional: true,
            life_gain: Some(life),
        } => {
            return Some(crate::compiler_effects::constant_restriction_program(
                vec![*life],
                RestrictionKind::OptionalSkipDrawStepGainLife,
            ));
        }
        EffectSpec::StaticMaximumHandSize { player, maximum } => {
            return Some(crate::compiler_effects::constant_restriction_program(
                vec![player.runtime_tag(), maximum.runtime_value()],
                RestrictionKind::MaximumHandSize,
            ));
        }
        EffectSpec::StaticEffectDiscardMayTopdeck(rule) => return Some(static_rule_program(rule)),
        EffectSpec::RevealedDrawDeniableForLife { life } => {
            return Some(crate::compiler_effects::constant_restriction_program(
                vec![*life],
                RestrictionKind::ReplaceDrawWithRevealDeniableForLife,
            ));
        }
        EffectSpec::StaticCantLoseForLifeTotal => RestrictionKind::CantLoseForLifeTotal,
        EffectSpec::StaticReplaceLifeGainWithDraw => RestrictionKind::ReplaceLifeGainWithDraw,
        EffectSpec::StaticUnlimitedLandPlays => RestrictionKind::UnlimitedLandPlays,
        EffectSpec::EntersLoseControllerLifeTotal => {
            return Some(crate::player_life::lose_current_total_on_entry());
        }
        _ => return None,
    };
    Some(crate::compiler_effects::constant_restriction_program(
        Vec::new(),
        restriction,
    ))
}

fn static_rule_program(rule: &StaticRuleEffect) -> Program {
    if *rule == StaticRuleEffect::InitializeDayAsEnters {
        return crate::compiler_day_entry::program();
    }
    if let StaticRuleEffect::Companion(condition) = rule {
        return vizier_content_magic::companion_program(*condition);
    }
    if let StaticRuleEffect::Teamwork(threshold) = rule {
        return crate::compiler_effects::constant_restriction_program(
            vec![i64::from(*threshold)],
            RestrictionKind::Teamwork,
        );
    }
    if let StaticRuleEffect::CollectEvidenceAlternativeCost(threshold) = rule {
        return crate::compiler_effects::constant_restriction_program(
            vec![i64::from(*threshold)],
            RestrictionKind::CollectEvidenceAlternativeCost,
        );
    }
    if let StaticRuleEffect::OwnTurnLimitedGraveyardPermanentCast(maximum) = rule {
        return vizier_rules::graveyard_cast_permission::program(*maximum);
    }
    if let Some(program) = crate::compiler_library_top_permission::lower(rule) {
        return program;
    }
    match rule {
        StaticRuleEffect::CantBeBlockedByBlockerPowerAtMost(maximum_power) => {
            crate::compiler_effects::constant_restriction_program(
                vec![*maximum_power],
                RestrictionKind::CantBeBlockedByBlockerPowerAtMost,
            )
        }
        StaticRuleEffect::CantBeBlockedByBlockerPowerAtLeast(minimum_power) => {
            crate::compiler_effects::constant_restriction_program(
                vec![*minimum_power],
                RestrictionKind::CantBeBlockedByBlockerPowerAtLeast,
            )
        }
        StaticRuleEffect::BlockableOnlyByWallsOrFlying => {
            crate::compiler_effects::constant_restriction_program(
                Vec::new(),
                RestrictionKind::BlockableOnlyByWallsOrFlying,
            )
        }
        StaticRuleEffect::OpponentsPermanentTypesEnterTapped { permanent_types } => {
            crate::compiler_effects::constant_restriction_program(
                vec![i64::from(
                    permanent_types
                        .iter()
                        .fold(0_u8, |mask, value| mask | value.runtime_bit()),
                )],
                RestrictionKind::OpponentsPermanentTypesEnterTapped,
            )
        }
        StaticRuleEffect::PermanentTypesEnterTapped { permanent_types } => {
            crate::compiler_effects::constant_restriction_program(
                vec![i64::from(
                    permanent_types
                        .iter()
                        .fold(0_u8, |mask, value| mask | value.runtime_bit()),
                )],
                RestrictionKind::PermanentTypesEnterTapped,
            )
        }
        StaticRuleEffect::OpponentsCantCastSpellsWithManaValueAtMost(maximum) => {
            crate::compiler_effects::constant_restriction_program(
                vec![i64::from(*maximum)],
                RestrictionKind::OpponentsCantCastSpellsWithManaValueAtMost,
            )
        }
        StaticRuleEffect::OpponentsMustChooseFlagbearer => {
            crate::compiler_effects::constant_restriction_program(
                Vec::new(),
                RestrictionKind::OpponentsMustChooseFlagbearer,
            )
        }
        _ => crate::compiler_effects::constant_restriction_program(
            Vec::new(),
            static_rule_restriction(rule),
        ),
    }
}

fn static_rule_restriction(rule: &StaticRuleEffect) -> RestrictionKind {
    match rule {
        StaticRuleEffect::InitializeDayAsEnters => unreachable!("entry action has its own program"),
        StaticRuleEffect::PlayLandsFromGraveyard => RestrictionKind::PlayLandsFromGraveyard,
        StaticRuleEffect::LookAtLibraryTop
        | StaticRuleEffect::LibraryTopTypes { .. }
        | StaticRuleEffect::RevealLibraryTop
        | StaticRuleEffect::CastLibraryTopSubtype(_)
        | StaticRuleEffect::OwnTurnLimitedGraveyardPermanentCast(_)
        | StaticRuleEffect::CollectEvidenceAlternativeCost(_)
        | StaticRuleEffect::Teamwork(_) => {
            unreachable!("library-top permissions use their own programs")
        }
        StaticRuleEffect::Companion(_) => RestrictionKind::Companion,
        StaticRuleEffect::ControllerHasHexproof => RestrictionKind::ControllerHasHexproof,
        StaticRuleEffect::BeginGameOnBattlefield => RestrictionKind::BeginGameOnBattlefield,
        StaticRuleEffect::PlayersCantCastSpells => RestrictionKind::PlayersCantCastSpells,
        StaticRuleEffect::PlayersCantGainLife => RestrictionKind::PlayersCantGainLife,
        StaticRuleEffect::DiscardMayTopdeck => RestrictionKind::DiscardMayTopdeck,
        StaticRuleEffect::MustBeBlockedIfAble => RestrictionKind::MustBeBlockedIfAble,
        StaticRuleEffect::CanBlockOnlyFlying => RestrictionKind::CanBlockOnlyFlying,
        StaticRuleEffect::MayAssignCombatDamageAsUnblocked => {
            RestrictionKind::MayAssignCombatDamageAsUnblocked
        }
        StaticRuleEffect::CantBeBlockedByLowerPower => RestrictionKind::CantBeBlockedByLowerPower,
        StaticRuleEffect::CantBeBlockedExceptByThreeOrMore => {
            RestrictionKind::CantBeBlockedExceptByThreeOrMore
        }
        StaticRuleEffect::CantBeBlockedByMoreThanOne => RestrictionKind::CantBeBlockedByMoreThanOne,
        StaticRuleEffect::ProtectionFromArtifacts => RestrictionKind::ProtectionFromArtifacts,
        StaticRuleEffect::ProtectionFromInstants => RestrictionKind::ProtectionFromInstants,
        StaticRuleEffect::PermanentsEnterTapped => RestrictionKind::PermanentsEnterTapped,
        StaticRuleEffect::SplitSecond => RestrictionKind::SplitSecond,
        StaticRuleEffect::FlashWithCleanupSacrifice => RestrictionKind::FlashWithCleanupSacrifice,
        StaticRuleEffect::ExileSourceInsteadOfGraveyard => {
            RestrictionKind::ExileSourceInsteadOfGraveyard
        }
        StaticRuleEffect::ExileInstantOrSorceryCardsInsteadOfGraveyard => {
            RestrictionKind::ExileInstantOrSorceryCardsInsteadOfGraveyard
        }
        StaticRuleEffect::SpellCantBeCountered => RestrictionKind::SpellCantBeCountered,
        StaticRuleEffect::ControllerCreatureSpellsCantBeCountered => {
            RestrictionKind::ControllerCreatureSpellsCantBeCountered
        }
        StaticRuleEffect::DoubleDamageFromControlledOddManaSources => {
            RestrictionKind::DoubleDamageFromControlledOddManaSources
        }
        StaticRuleEffect::OpponentsCantCastSpellsDuringControllersTurn => {
            RestrictionKind::OpponentsCantCastSpellsDuringControllersTurn
        }
        StaticRuleEffect::OpponentsMustChooseFlagbearer => {
            RestrictionKind::OpponentsMustChooseFlagbearer
        }
        StaticRuleEffect::PlayWithHandRevealed => RestrictionKind::PlayWithHandRevealed,
        StaticRuleEffect::PlayersPlayWithHandsRevealed => {
            RestrictionKind::PlayersPlayWithHandsRevealed
        }
        StaticRuleEffect::ReplaceDrawWithRevealTopCreature => {
            RestrictionKind::ReplaceDrawWithRevealTopCreature
        }
        StaticRuleEffect::OpponentsCantCastSpellsWithManaValueAtMost(_)
        | StaticRuleEffect::CantBeBlockedByBlockerPowerAtLeast(_)
        | StaticRuleEffect::CantBeBlockedByBlockerPowerAtMost(_)
        | StaticRuleEffect::BlockableOnlyByWallsOrFlying
        | StaticRuleEffect::OpponentsPermanentTypesEnterTapped { .. }
        | StaticRuleEffect::PermanentTypesEnterTapped { .. } => {
            unreachable!("operand-bearing static rules use their own programs")
        }
    }
}

#[cfg(test)]
mod tests {
    use vizier_rules::{Operation, ProposalKind, QueryKind, RestrictionKind};

    #[test]
    fn damage_life_floor_is_numeric_and_identity_independent() {
        crate::compiler_players_cant_gain_life::tests::generic_sources_compile_roundtrip_and_render_the_life_gain_prohibition();
        crate::compiler_players_cant_gain_life::tests::other_subjects_durations_and_near_misses_are_not_global_prohibitions();
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000263","name":"Generic Life Anchor","layout":"normal","mana_cost":"{2}{R}{R}","type_line":"Creature — Human","oracle_text":"Damage that would reduce your life total to less than 2 reduces it to 2 instead.","power":"0","toughness":"1","keywords":[]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("damage life floor");
        assert_eq!(
            crate::decode_static_restriction(&compiled.abilities[0].program),
            Ok(crate::StaticRestriction::DamageInterception {
                source: crate::StaticDamageSource::Any,
                recipient: crate::StaticDamageRecipient::Controller,
                condition: crate::StaticDamageCondition::Always,
                outcome: crate::StaticDamageOutcome::ControllerLifeFloor { minimum: 2 },
            })
        );
        let mismatched_floor = source.replace("less than 2", "less than 1");
        assert!(
            crate::compile_oracle_fixture(&mismatched_floor, &crate::default_ruleset().unwrap())
                .is_err()
        );
    }

    #[test]
    fn maximum_hand_size_composes_player_and_value_axes() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (oracle_id, name, text, player, maximum) in [
            (
                "00000000-0000-4000-8000-000000000271",
                "Generic Personal Limit",
                "Your maximum hand size is five.",
                crate::StaticPlayerReference::SourceController,
                crate::MaximumHandSize::Fixed(5),
            ),
            (
                "00000000-0000-4000-8000-000000000272",
                "Generic Chosen Limit",
                "As this artifact enters, choose an opponent.\nThe chosen player's maximum hand size is four.",
                crate::StaticPlayerReference::ChosenPlayer,
                crate::MaximumHandSize::Fixed(4),
            ),
        ] {
            let source = serde_json::json!({
                "oracle_id": oracle_id,
                "name": name,
                "layout": "normal",
                "mana_cost": "{2}",
                "type_line": "Artifact",
                "oracle_text": text,
            })
            .to_string();
            let compiled =
                crate::compile_oracle_fixture(&source, &ruleset).expect("maximum hand size");
            assert_eq!(
                crate::decode_static_restriction(&compiled.abilities.last().unwrap().program),
                Ok(crate::StaticRestriction::MaximumHandSize { player, maximum })
            );
        }
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000273","name":"Generic Wind Counter Rule","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"Enchantment","oracle_text":"If a permanent with a wind counter on it would untap during its controller's untap step, remove all wind counters from it instead.","keywords":[]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &ruleset).expect("wind counter replacement");
        assert_eq!(
            crate::decode_static_restriction(&compiled.abilities[0].program),
            Ok(
                crate::StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                    subject: crate::UntapRestrictionSubject::PermanentsWithCounter {
                        counter: crate::CounterKind::Wind,
                    },
                }
            )
        );
        assert_eq!(
            compiled.abilities[0].mechanic_id,
            "turn.untap_wind_counter_replacement"
        );
    }

    #[test]
    fn static_rule_clauses_compile_without_card_identity_dispatch() {
        super::life_gain::roundtrip_tests::generic_increases_render_and_roundtrip();
        super::life_gain::roundtrip_tests::decoder_refuses_invalid_increases_and_bindings();
        crate::compiler_library_top_reveal_tests::top_reveal_round_trips_and_rejects_a_changed_program();
        crate::compiler_opening_battlefield::tests::permission_compiles_and_round_trips_without_card_identity();
        crate::compiler_library_top_permission::tests::arbitrary_subtypes_round_trip_as_typed_permissions();
        let source = r#"{"oracle_id":"867def48-4be8-4056-bcfb-6e481ffcc858","name":"Generic Static Rule","layout":"normal","mana_cost":"{1}","type_line":"Enchantment","oracle_text":"You may play any number of lands on each of your turns.\nYou have no maximum hand size.\nIf an effect causes you to discard a card, discard it, but you may put it on top of your library instead of into your graveyard.\nAs this enchantment enters, you lose life equal to your life total.\nYou don't lose the game for having 0 or less life.\nIf you would gain life, draw that many cards instead.\nPlay with your hand revealed.\nIf you would draw a card, reveal the top card of your library instead. If it's a creature card, put it into your graveyard. Otherwise, draw a card.","keywords":[]}"#;
        let compiled =
            crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
                .expect("generic static rules");
        assert_eq!(
            compiled
                .abilities
                .iter()
                .map(|ability| ability.ast.clone())
                .collect::<Vec<_>>(),
            vec![
                crate::ability_spec::static_effect_ast(crate::EffectSpec::StaticUnlimitedLandPlays,),
                crate::ability_spec::static_effect_ast(crate::EffectSpec::StaticMaximumHandSize {
                    player: crate::StaticPlayerReference::SourceController,
                    maximum: crate::MaximumHandSize::Unlimited,
                },),
                crate::ability_spec::static_effect_ast(
                    crate::EffectSpec::StaticEffectDiscardMayTopdeck(
                        crate::StaticRuleEffect::DiscardMayTopdeck,
                    ),
                ),
                crate::ability_spec::static_effect_ast(
                    crate::EffectSpec::EntersLoseControllerLifeTotal,
                ),
                crate::ability_spec::static_effect_ast(
                    crate::EffectSpec::StaticCantLoseForLifeTotal,
                ),
                crate::ability_spec::static_effect_ast(
                    crate::EffectSpec::StaticReplaceLifeGainWithDraw,
                ),
                crate::ability_spec::static_effect_ast(
                    crate::EffectSpec::StaticEffectDiscardMayTopdeck(
                        crate::StaticRuleEffect::PlayWithHandRevealed,
                    ),
                ),
                crate::ability_spec::static_effect_ast(
                    crate::EffectSpec::StaticEffectDiscardMayTopdeck(
                        crate::StaticRuleEffect::ReplaceDrawWithRevealTopCreature,
                    ),
                ),
            ]
        );
        let restriction_kinds = compiled
            .abilities
            .iter()
            .flat_map(|ability| &ability.program.operations)
            .filter_map(|operation| match operation {
                Operation::EmitRestriction { kind, .. } => Some(*kind),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            restriction_kinds,
            vec![
                RestrictionKind::UnlimitedLandPlays,
                RestrictionKind::MaximumHandSize,
                RestrictionKind::DiscardMayTopdeck,
                RestrictionKind::CantLoseForLifeTotal,
                RestrictionKind::ReplaceLifeGainWithDraw,
                RestrictionKind::PlayWithHandRevealed,
                RestrictionKind::ReplaceDrawWithRevealTopCreature,
            ]
        );
        assert_eq!(
            compiled
                .abilities
                .iter()
                .filter_map(|ability| crate::decode_static_restriction(&ability.program).ok())
                .filter(|restriction| matches!(
                    restriction,
                    crate::StaticRestriction::PlayWithHandRevealed
                        | crate::StaticRestriction::ReplaceDrawWithRevealTopCreature
                        | crate::StaticRestriction::EffectDiscardMayTopdeck
                ))
                .collect::<Vec<_>>(),
            vec![
                crate::StaticRestriction::EffectDiscardMayTopdeck,
                crate::StaticRestriction::PlayWithHandRevealed,
                crate::StaticRestriction::ReplaceDrawWithRevealTopCreature,
            ]
        );
        let entry = &compiled.abilities[3].program;
        assert!(crate::is_entry_event_program(entry));
        assert!(matches!(
            entry.operations.as_slice(),
            [
                Operation::Query {
                    kind: QueryKind::PlayerLifeTotal,
                    ..
                },
                Operation::ConstInt { value: 0, .. },
                Operation::CheckedSubtractFloorZero { .. },
                Operation::CheckedNegate { .. },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    ..
                },
                Operation::Return,
            ]
        ));
    }

    /// Every player's hand and every player's draw are rule scopes of their
    /// own: neither reuses the controller-only reveal, and the denial is typed
    /// on its life cost, so a card that asks for a cost other than two decodes
    /// and renders that cost.
    #[test]
    fn all_player_reveal_and_deniable_draw_compile_as_typed_restrictions() {
        let source = r#"{"oracle_id":"867def48-4be8-4056-bcfb-6e481ffcc859","name":"Generic Shared Rule","layout":"normal","mana_cost":"{1}","type_line":"Enchantment","oracle_text":"Players play with their hands revealed.\nIf a player would draw a card, they reveal it instead. Then any other player may pay 3 life. If a player does, put that card into its owner's graveyard. Otherwise, that player draws a card.","keywords":[]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("shared static rules");
        assert_eq!(
            compiled
                .abilities
                .iter()
                .map(|ability| ability.ast.clone())
                .collect::<Vec<_>>(),
            vec![
                crate::ability_spec::static_effect_ast(
                    crate::EffectSpec::StaticEffectDiscardMayTopdeck(
                        crate::StaticRuleEffect::PlayersPlayWithHandsRevealed,
                    ),
                ),
                crate::ability_spec::static_effect_ast(
                    crate::EffectSpec::RevealedDrawDeniableForLife { life: 3 },
                ),
            ]
        );
        let restriction_kinds = compiled
            .abilities
            .iter()
            .flat_map(|ability| &ability.program.operations)
            .filter_map(|operation| match operation {
                Operation::EmitRestriction { kind, .. } => Some(*kind),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            restriction_kinds,
            vec![
                RestrictionKind::PlayersPlayWithHandsRevealed,
                RestrictionKind::ReplaceDrawWithRevealDeniableForLife,
            ]
        );
        assert_eq!(
            vizier_content_magic::decode_static_restriction(&compiled.abilities[0].program),
            Ok(vizier_content_magic::StaticRestriction::PlayersHandsRevealed)
        );
        assert_eq!(
            vizier_content_magic::decode_static_restriction(&compiled.abilities[1].program),
            Ok(vizier_content_magic::StaticRestriction::RevealedDrawDeniableForLife { life: 3 })
        );
        assert_opposing_permanent_entry_tap_is_a_typed_replacement();
        super::opponent_entry::tests::assert_opposing_type_lists_compile_to_one_typed_restriction();
        super::tapped::assert_all_permanent_entry_tap_lowers_to_typed_restriction();
        super::entry_tapped::tests::assert_root_maze_lowers_to_global_typed_entry_restriction();
    }

    fn assert_opposing_permanent_entry_tap_is_a_typed_replacement() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000274","name":"Generic Entry Rule","layout":"normal","mana_cost":"{3}{W}","type_line":"Enchantment","oracle_text":"Artifacts, creatures, and lands your opponents control enter tapped.","keywords":[]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("opponent entry rule");
        assert_eq!(
            compiled.abilities[0].mechanic_id,
            "replacement.opponents_permanent_types_enter_tapped"
        );
        assert_eq!(
            crate::decode_static_restriction(&compiled.abilities[0].program),
            Ok(
                crate::StaticRestriction::OpponentsPermanentTypesEnterTapped {
                    permanent_types: vec![
                        crate::PermanentType::Artifact,
                        crate::PermanentType::Creature,
                        crate::PermanentType::Land,
                    ],
                }
            )
        );
    }
}
