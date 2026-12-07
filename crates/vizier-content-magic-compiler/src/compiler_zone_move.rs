use vizier_rules::RegionKind;

use crate::{
    AbilityAst, EffectRecipient, EffectSpec, ObjectSetSelector, PermanentType, SpellEffectSpec,
    TargetSpecPredicate, ZoneMoveDestination,
    ability_spec::{one, spell_effects},
};

#[path = "compiler_zone_move_bounded.rs"]
mod bounded;
#[cfg(test)]
pub(crate) use bounded::tests::assert_bounded_return_contract;
#[cfg(feature = "oracle-grammar")]
pub(super) use bounded::{entry_return_trigger, return_up_to_two_creature_cards};
#[path = "compiler_zone_move_ice.rs"]
mod ice;
#[cfg(test)]
#[path = "compiler_zone_move_library.rs"]
mod library;
#[cfg(test)]
pub(crate) use library::tests::assert_owner_library_top_contract;
#[path = "compiler_zone_move_nonland.rs"]
mod nonland;
#[cfg(feature = "oracle-grammar")]
pub(crate) use nonland::predicate as nonland_permanent_predicate;
#[cfg(test)]
pub(crate) use nonland::tests::assert_nonland_return_contract;
#[path = "compiler_zone_move_pair.rs"]
mod pair;
#[cfg(test)]
#[path = "compiler_zone_move_permanent_tests.rs"]
mod permanent_tests;
#[cfg(feature = "oracle-grammar")]
pub(super) use ice::graveyard_source_return;
pub(super) use pair::lower as lower_pair;
#[cfg(feature = "oracle-grammar")]
pub(super) use pair::return_two_creatures;
#[cfg(test)]
pub(crate) use pair::tests::two_target_return_compiles_as_one_distinct_group_and_roundtrips;
#[cfg(test)]
pub(crate) use permanent_tests::assert_permanent_return_contract;

pub(super) fn exile_target_player_graveyard(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: vec![one(TargetSpecPredicate::Player)],
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(
                crate::EffectPrimitive::MoveObjectSet {
                    choice: vizier_content_text::effect::ObjectSetChoice::All,
                    selection: crate::MagicMovementSetSelection {
                        selector: ObjectSetSelector {
                            color: None,
                            color_negated: false,
                            region: RegionKind::Graveyard,
                            region_owner: Some(crate::EffectPlayer::Target),
                            permanent_types: Vec::new(),
                            controller: None,
                            owner: None,
                            required_subtypes: Vec::new(),
                            excluded_subtypes: Vec::new(),
                            excluded_keywords: Vec::new(),
                            nontoken: false,
                            tapped: None,
                            tap_history: crate::ObjectSetTapHistory::Any,
                            original_expansion: None,
                            exclude_source: false,
                        },
                        object_owner: None,
                    },
                    destination: ZoneMoveDestination::SharedRegion {
                        region: RegionKind::Exile,
                        placement: crate::ZoneMovePlacement::Top,
                    },
                },
            )],
            duration: None,
        },
        "activated.exile_target_player_graveyard",
        "zone.exile_graveyard",
    )
}

pub(super) fn move_owned_permanents_to_hand(
    card_type: PermanentType,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::SpellEffects(SpellEffectSpec {
            additional_costs: Vec::new(),
            targets: vec![crate::ability_spec::one(TargetSpecPredicate::Player)],
            target_count_cost_increase: None,
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(
                crate::EffectPrimitive::MoveObjectSet {
                    choice: vizier_content_text::effect::ObjectSetChoice::All,
                    selection: crate::MagicMovementSetSelection {
                        selector: ObjectSetSelector {
                            color: None,
                            color_negated: false,
                            region: RegionKind::Battlefield,
                            region_owner: None,
                            permanent_types: vec![card_type],
                            controller: None,
                            owner: None,
                            required_subtypes: Vec::new(),
                            excluded_subtypes: Vec::new(),
                            excluded_keywords: Vec::new(),
                            nontoken: false,
                            tapped: None,
                            tap_history: crate::ObjectSetTapHistory::Any,
                            original_expansion: None,
                            exclude_source: false,
                        },
                        object_owner: Some(EffectRecipient::Target),
                    },
                    destination: ZoneMoveDestination::OwnerHand,
                },
            )],
            duration: None,
            casting_restriction: None,
            variable_mana_requirement: None,
            variable_maximum: None,
            variable_definition: None,
            resolution_payment: None,
            resolution_sacrifice: None,
            resolution_object_choice: None,
        }),
        "spell.move_owned_object_set",
        "zone.move_owned_object_set",
    )
}

pub(super) fn permanent_card_in_controller_graveyard() -> TargetSpecPredicate {
    TargetSpecPredicate::SourceControllerZoneCardTypes {
        zone: crate::AbilityZone::Graveyard,
        card_types: vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES
            .into_iter()
            .map(str::to_owned)
            .collect(),
    }
}

pub(crate) fn return_target_and_owned_auras(
    colors: Vec<crate::ManaColor>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ]))],
            vec![EffectSpec::ReturnTargetAndAttachedAurasToOwnersHands { colors }],
            None,
        ),
        "spell.return_target_and_white_auras_to_hands",
        "zone.return_target_and_white_auras_to_hands",
    )
}

pub(crate) fn exile_target_gain_power() -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ]))],
            vec![EffectSpec::ExileTargetGainLifeEqualPower],
            None,
        ),
        "spell.exile_target_gain_life_equal_power",
        "zone.exile_and_life_gain",
    )
}

pub(crate) fn return_target_with_cumulative_upkeep(
    cost: crate::ManaCostExpr,
) -> (TargetSpecPredicate, EffectSpec, &'static str, &'static str) {
    let granted = crate::compiler_source_counters::cumulative_upkeep_ast(
        cost,
        crate::CounterKind::Age,
        true,
        EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice,
    );
    (
        TargetSpecPredicate::SourceControllerZoneCardsWithColors {
            zone: crate::AbilityZone::Graveyard,
            card_types: vec![PermanentType::Creature],
            colors: vec![crate::ManaColor::White, crate::ManaColor::Black],
        },
        EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(crate::TargetMoveSpec {
            destination: ZoneMoveDestination::SourceControllerBattlefield,
            granted: Some(Box::new(crate::GrantedMoveAbility {
                ability: granted,
                syntax: "keyword.cumulative_upkeep",
                mechanic: "upkeep.cumulative_payment",
                ordinal: 0,
            })),
            optional: false,
            exile_on_departure: true,
        })),
        "activated.return_target_grant_cumulative_upkeep",
        "zone.return_grant_upkeep_exile",
    )
}
