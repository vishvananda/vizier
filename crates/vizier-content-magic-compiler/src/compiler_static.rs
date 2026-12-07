pub(super) use crate::compiler_static_selected::static_selected_permanent_effects_program;
use crate::{
    AbilityAst, BasicLandType, BlockPowerRestriction, EffectSpec, EntryCharacteristicsOptionSpec,
    ManaColor, PermanentType, StaticControllerScope, StaticPermanentEffect,
    StaticPermanentSelector,
};
#[cfg(test)]
use crate::{CardTypeChangeMode, GrantedKeyword, SourceTapCondition};

#[cfg(test)]
#[path = "compiler_static_control_equipment.rs"]
mod control_equipment;
use std::collections::BTreeSet;
#[path = "compiler_static_entry.rs"]
mod entry;
#[path = "compiler_static_ice.rs"]
pub(super) mod ice;
#[cfg(feature = "oracle-grammar")]
pub(crate) use entry::{enters_tapped, enters_tapped_unless};
use vizier_rules::{
    CONTINUATION_VERSION, Capability, ContributionKind, IR_VERSION, Operation, Program,
    ProgramKind, QueryKind, Register, RestrictionKind, ValueType,
};
#[cfg(test)]
mod attached_attack_prohibition;
#[path = "compiler_static/attached_attack_requirement.rs"]
mod attached_attack_requirement;
#[cfg(feature = "oracle-grammar")]
pub(super) use attached_attack_requirement::require_each_combat as require_attached_attack;
#[path = "compiler_static/attached_aura_abilities.rs"]
pub(crate) mod attached_aura_abilities;
#[cfg(test)]
#[path = "compiler_static_attached_aura_assigned_tests.rs"]
pub(super) mod attached_aura_assigned_tests;
#[path = "compiler_static/attached_aura_characteristics.rs"]
pub(crate) mod attached_aura_characteristics;
#[cfg(test)]
#[path = "compiler_static/attached_base_characteristics.rs"]
mod attached_base_characteristics;
#[cfg(test)]
#[path = "compiler_static/attached_basic_land_type.rs"]
pub(crate) mod attached_basic_land_type;
#[path = "compiler_static/attached_characteristics.rs"]
pub(crate) mod attached_characteristics;
#[path = "compiler_static/attached_characteristics_grant.rs"]
#[cfg(test)]
mod attached_characteristics_grant;
mod attached_combat_prohibition;
#[cfg(test)]
#[path = "compiler_static/attached_combat_prohibition_granted_ability.rs"]
pub(crate) mod attached_combat_prohibition_granted_ability;
#[cfg(test)]
#[path = "compiler_static/attached_conditional_keyword.rs"]
mod attached_conditional_keyword;
#[path = "compiler_static/attached_control.rs"]
mod attached_control;
#[path = "compiler_static/attached_controller_attack_requirement.rs"]
pub(super) mod attached_controller_attack_requirement;
#[path = "compiler_static/attached_granted_characteristics.rs"]
pub(crate) mod attached_granted_characteristics;
#[path = "compiler_static/attached_job.rs"]
mod attached_job;
#[cfg(feature = "oracle-grammar")]
pub(crate) use attached_job::pump_and_add_subtype;
#[cfg(test)]
#[path = "compiler_static/attached_enchantment_damage.rs"]
pub(crate) mod attached_enchantment_damage;
#[cfg(test)]
#[path = "compiler_static/attached_keyword_ability.rs"]
pub(crate) mod attached_keyword_ability;
#[cfg(test)]
pub(crate) mod attached_land_animation;
#[path = "compiler_static/attached_subtype_condition.rs"]
mod attached_subtype_condition;
#[path = "compiler_static_blocking_requirement.rs"]
mod blocking_requirement;
#[cfg(feature = "oracle-grammar")]
pub(crate) use {
    attached_combat_prohibition::attached_creature_combat_prohibition,
    attached_control::control_attached,
    blocking_requirement::{
        attached_must_be_blocked_by_all_able, source_must_be_blocked_by_all_able,
    },
};
#[cfg(test)]
#[path = "compiler_static_cant_be_blocked_tests.rs"]
pub(crate) mod cant_be_blocked_tests;
#[path = "compiler_static_chosen_color_protection.rs"]
mod chosen_color_protection;
#[cfg(test)]
pub(crate) use blocking_requirement::assert_contract as assert_blocking_requirement_contract;
#[cfg(test)]
mod assign_as_unblocked;
#[path = "compiler_static/attack_power.rs"]
mod attack_power;
#[cfg(test)]
mod attack_restriction;
#[cfg(test)]
mod blocker_count;
#[cfg(test)]
mod blocker_minimum;
#[path = "compiler_static_colored_block.rs"]
mod colored_block;
pub(super) use colored_block::lower_block_power_restriction;
#[cfg(test)]
mod blocker_power;
#[cfg(test)]
pub(crate) use attack_restriction::assert_intrinsic_blocker_qualification_support;
#[path = "compiler_static_attack_sacrifice.rs"]
mod attack_sacrifice;
#[path = "compiler_static_card_packet.rs"]
pub(super) mod card_packet;
#[path = "compiler_static_conditional.rs"]
mod conditional;
use conditional::lower_conditional_static_effect;
#[path = "compiler_static_colored_cost.rs"]
mod colored_cost;

#[cfg(test)]
pub(crate) fn assert_assigned_attached_aura_support() {
    attached_characteristics::base_keyword_subtype::assert_support();
    attached_control::assert_support();
}

pub(super) use crate::compiler_entry_choice::{
    enters_choose_characteristics_program, enters_choose_values_program,
};
#[path = "compiler_static_arctic_foxes.rs"]
pub(crate) mod arctic_foxes;
#[path = "compiler_static_snowblind.rs"]
pub(crate) mod snowblind;
#[path = "compiler_static_subtype.rs"]
pub(crate) mod subtype;
pub(super) use attack_power::static_attack_power_restriction_program;
#[cfg(feature = "oracle-grammar")]
pub(crate) use attack_sacrifice::attack_unless_sacrifices_basic_lands;
#[cfg(test)]
pub(crate) use subtype::tests as subtype_test_assertions;
#[path = "compiler_static_haste.rs"]
pub(super) mod haste;
#[path = "compiler_static_restriction_programs.rs"]
mod restriction_programs;
#[path = "compiler_static_supertype_landwalk.rs"]
mod supertype_landwalk;
#[cfg(test)]
pub(crate) use supertype_landwalk::assert_contract as assert_supertype_landwalk_contract;
#[path = "compiler_static_untap.rs"]
mod untap;
pub(super) use restriction_programs::{
    static_additional_block_capacity_program,
    static_attached_power_toughness_half_controller_basic_lands_program,
    static_attack_basic_land_requirement_program, static_attacks_each_combat_program,
    static_block_power_restriction_program, static_block_power_restriction_unless_paid_program,
    static_can_attack_as_though_haste_program, static_cant_be_blocked_by_walls_program,
    static_cant_be_blocked_program, static_cant_block_program,
    static_define_power_toughness_program, static_mana_spend_as_program,
    static_redirect_unblocked_combat_damage_to_self_program,
};
pub(super) use untap::{
    static_optional_source_untap_program, static_players_skip_untap_steps_program,
    static_untap_maximum_program, static_untap_restriction_program,
};
#[path = "compiler_static_programs.rs"]
mod programs;
pub(super) use programs::{
    lower_conditional_static_effects, static_power_toughness_by_counter_program,
    static_power_toughness_program, supplemental_conditional_static_effects,
};
pub(crate) fn attached_plus_one_and_untap() -> Vec<(AbilityAst, &'static str, &'static str)> {
    let (characteristics, characteristics_syntax, _) =
        attached_characteristics::fixed_characteristics(
            attached_selector(PermanentType::Creature),
            Some((1, 1)),
            Vec::new(),
            None,
        );
    vec![
        (
            characteristics,
            characteristics_syntax,
            "continuous.dance_attached_characteristics",
        ),
        (
            crate::ability_spec::static_effect_ast(EffectSpec::StaticUntapRestriction(
                crate::UntapRestrictionSubject::AttachedObject,
            )),
            "static.does_not_untap_during_controller_untap_step",
            "turn.dance_untap_restriction",
        ),
    ]
}
pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if let Some(program) = crate::activated_ability_cards::lower_effect(effect) {
        return Some(program);
    }
    if let Some(program) = colored_cost::lower_effect(effect) {
        return Some(program);
    }
    if let Some(program) = chosen_color_protection::lower_effect(effect) {
        return Some(program);
    }
    if let std::ops::ControlFlow::Break(program) = lower_conditional_static_effect(effect) {
        return program;
    }
    if let EffectSpec::StaticCantBeBlockedByPermanentTypes { restriction } = effect {
        return Some(crate::compiler_effects::blocker_restriction_program(
            restriction,
        ));
    }
    if let EffectSpec::StaticLandwalkSubtype { subtype } = effect {
        return Some(static_subtype_restriction_program(
            subtype,
            RestrictionKind::LandwalkSubtype,
        ));
    }
    if let EffectSpec::LandwalkLandQuality(quality) = effect {
        return Some(supertype_landwalk::lower(*quality));
    }
    if let EffectSpec::SnowLandwalkSubtype { subtype } = effect {
        return Some(static_subtype_restriction_program(
            subtype,
            RestrictionKind::SnowLandwalkSubtype,
        ));
    }
    if let Some(program) = crate::compiler_selected_count::lower_static(effect) {
        return Some(program);
    }
    if let Some(program) = crate::compiler_chroma::lower_static(effect) {
        return Some(program);
    }
    if let Some(program) = crate::compiler_count_scaled::lower_static(effect) {
        return Some(program);
    }
    if let Some(program) = ice::lower_effect(effect) {
        return Some(program);
    }
    if let EffectSpec::StaticOriginalExpansionActionRestriction { expansion } = effect {
        return Some(crate::compiler_effects::constant_restriction_program(
            vec![i64::try_from(expansion.raw()).ok()?],
            RestrictionKind::CantCastSpellsOrPlayLandsFromOriginalExpansion,
        ));
    }
    if let Some(program) = crate::compiler_static_replacement::lower_effect(effect) {
        return Some(program);
    }
    if let Some(program) = crate::compiler_static_turn_restrictions::lower_effect(effect) {
        return Some(program);
    }
    if let Some(program) = lower_counter_scaled_characteristics(effect) {
        return Some(program);
    }
    Some(match effect {
        EffectSpec::StaticPowerToughness {
            power,
            toughness,
            keyword,
            ..
        } => static_power_toughness_program(*power, *toughness, *keyword),
        EffectSpec::StaticGrantAbility {
            granted_ability_ordinal,
            ..
        } => static_grant_ability_program(*granted_ability_ordinal),
        EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics {
            definitions:
                crate::CharacteristicValues {
                    values: [power, toughness],
                    keys: std::marker::PhantomData,
                },
        }) => static_define_power_toughness_program(power.as_ref(), toughness.as_ref()),
        EffectSpec::StaticAttachedPowerToughnessHalfControllerBasicLands { land_type, .. } => {
            static_attached_power_toughness_half_controller_basic_lands_program(*land_type)
        }
        EffectSpec::StaticAnimateNoncreatureArtifactManaValue {
            continues_until_end_of_turn_after_source_leaves,
            ..
        } => static_animate_noncreature_artifact_mana_value_program(
            *continues_until_end_of_turn_after_source_leaves,
        ),
        EffectSpec::StaticRemoveAllAbilities {
            continues_until_end_of_turn_after_source_leaves,
            ..
        } => static_remove_all_abilities_program(*continues_until_end_of_turn_after_source_leaves),
        EffectSpec::StaticSelectedPermanentEffects { effects, .. } => {
            static_selected_permanent_effects_program(effects)
        }
        EffectSpec::StaticControl { .. } => static_set_controller_program(),
        EffectSpec::StaticBasicLandType {
            land_type,
            nonbasic_only,
            ..
        } => {
            if *nonbasic_only {
                static_set_nonbasic_land_type_program(*land_type)
            } else {
                static_set_basic_land_type_program(*land_type)
            }
        }
        EffectSpec::StaticAttachedChosenBasicLandType { .. } => {
            static_attached_chosen_basic_land_type_program()
        }
        EffectSpec::StaticAnimateBasicLand {
            power,
            toughness,
            color,
            ..
        } => static_animate_basic_land_program(*power, *toughness, *color),
        EffectSpec::StaticBlockPowerRestriction(restriction) => {
            lower_block_power_restriction(restriction)
        }
        EffectSpec::StaticAdditionalBlockCapacity(additional) => {
            static_additional_block_capacity_program(*additional)
        }
        EffectSpec::CanBlockAnyNumber => {
            restriction_programs::static_can_block_any_number_program()
        }
        EffectSpec::StaticAttackUnlessDefenderControlsBasicLand(land_type) => {
            static_attack_basic_land_requirement_program(*land_type)
        }
        EffectSpec::AttackIfDefenderControlsUntappedCreaturePowerAtLeast(minimum) => {
            static_attack_power_restriction_program(*minimum)
        }
        EffectSpec::StaticAttacksEachCombatIfAble => static_attacks_each_combat_program(),
        EffectSpec::StaticCantBeBlockedByWalls(crate::ability_spec::BlockProhibition::All) => {
            static_cant_be_blocked_program()
        }
        EffectSpec::StaticCantBeBlockedByWalls(crate::ability_spec::BlockProhibition::Walls) => {
            static_cant_be_blocked_by_walls_program()
        }
        EffectSpec::LandwalkDoesNotApply => static_subtype_restriction_program(
            vizier_content_magic::NO_LANDWALK_SUBTYPE,
            RestrictionKind::LandwalkSubtype,
        ),
        EffectSpec::StaticUntapRestriction(subject) => static_untap_restriction_program(*subject),
        EffectSpec::StaticOptionalSourceUntap => static_optional_source_untap_program(),
        EffectSpec::StaticUntapMaximum {
            permanent_type,
            maximum,
            source_tap_condition,
        } => static_untap_maximum_program(*permanent_type, *maximum, *source_tap_condition),
        EffectSpec::StaticPlayersSkipUntapSteps => static_players_skip_untap_steps_program(),
        EffectSpec::StaticManaSpendAs { actual, allowed_as } => {
            static_mana_spend_as_program(*actual, *allowed_as)
        }
        EffectSpec::Sunburst => vizier_content_magic::sunburst::program(),
        EffectSpec::Bloodthirst(amount) => crate::compiler_bloodthirst::program(*amount),
        EffectSpec::Toxic(amount) => crate::compiler_toxic::program(*amount),
        EffectSpec::StaticAttachedBlockableOnlyByWalls { .. } => {
            static_blockable_only_by_walls_program()
        }
        EffectSpec::StaticAttachedMustBeBlockedByAllAble { flying_only, .. } => {
            if *flying_only {
                crate::compiler_static_flying_blocking::program()
            } else {
                static_must_be_blocked_by_all_able_program()
            }
        }
        EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn {
            selector: Some(_), ..
        } => static_can_attack_as_though_no_defender_program(),
        EffectSpec::StaticAttachedCanAttackAsThoughHaste {
            unless_entered_this_turn,
            ..
        } => static_can_attack_as_though_haste_program(*unless_entered_this_turn),
        EffectSpec::StaticRedirectUnblockedCombatDamageToSelf => {
            static_redirect_unblocked_combat_damage_to_self_program()
        }
        EffectSpec::EntersTapped { .. } => crate::compiler_entry::lower_tapped(effect),
        EffectSpec::EntersAsCopy {
            permanent_type,
            add_card_type,
            copy_colors,
            retain_companion_ability,
        } => crate::compiler_copy::lower_entry_copy(
            *permanent_type,
            *add_card_type,
            *copy_colors,
            *retain_companion_ability,
        ),
        EffectSpec::EntersChooseValues { choices } => lower_entry_choice(choices)?,
        EffectSpec::Primitive(crate::EffectPrimitive::ChooseStoredInteger {
            timing: crate::StoredIntegerTiming::Entry,
            ..
        }) => crate::compiler_stored_integer::lower_entry_effect(effect)?,
        EffectSpec::LifePaymentOnEntry { slot, maximum } => {
            crate::compiler_stored_integer::lower_entry_life_payment(*slot, *maximum)
        }
        _ => return None,
    })
}
fn lower_entry_choice(choices: &crate::ability_spec::EntryChoiceSpec) -> Option<Program> {
    match choices {
        crate::ability_spec::EntryChoiceSpec::Values(values) => {
            enters_choose_values_program(values)
        }
        crate::ability_spec::EntryChoiceSpec::Characteristics(options) => {
            enters_choose_characteristics_program(options)
        }
    }
}

pub(crate) fn entry_characteristics_choice(
    options: Vec<EntryCharacteristicsOptionSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::EntersChooseValues {
            choices: crate::ability_spec::EntryChoiceSpec::Characteristics(options),
        }),
        "replacement.as_enters_choose_characteristics",
        "choice.entry_characteristics",
    )
}
pub(super) fn chosen_basic_land_type(attached: bool) -> (AbilityAst, &'static str, &'static str) {
    let (syntax, mechanic) = if attached {
        (
            "static.attached_chosen_basic_land_type",
            "continuous.chosen_basic_land_type",
        )
    } else {
        (
            "static.chosen_basic_land_type_substitution",
            "continuous.chosen_basic_land_type_substitution",
        )
    };
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticAttachedChosenBasicLandType {
            selector: land_selector(Vec::new(), attached),
        }),
        syntax,
        mechanic,
    )
}

pub(crate) fn land_selector(
    subtypes: Vec<String>,
    attached_to_source: bool,
) -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: vec![PermanentType::Land],
        excluded_permanent_types: Vec::new(),
        subtypes,
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        with_counter: None,
        attacking: false,
        blocking: false,
        object_relation: if attached_to_source {
            crate::StaticObjectRelation::AttachedToSource
        } else {
            crate::StaticObjectRelation::Any
        },
    }
}

pub(super) fn attached_creature_selector(subtypes: Vec<String>) -> StaticPermanentSelector {
    StaticPermanentSelector {
        subtypes,
        ..attached_selector(PermanentType::Creature)
    }
}

pub(crate) fn attached_selector(permanent_type: PermanentType) -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: vec![permanent_type],
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        with_counter: None,
        attacking: false,
        blocking: false,
        object_relation: crate::StaticObjectRelation::AttachedToSource,
    }
}

pub(crate) fn source_cant_block() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticBlockPowerRestriction(
            BlockPowerRestriction::Any,
        )),
        "static.cant_block",
        "combat.cant_block",
    )
}

pub(crate) fn source_must_attack() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticAttacksEachCombatIfAble),
        "static.attacks_each_combat_if_able",
        "combat.attack_requirement",
    )
}

pub(super) const GRANTED_KEYWORDS: &[(&str, crate::GrantedKeyword)] = &[
    ("changeling", crate::GrantedKeyword::Changeling),
    ("deathtouch", crate::GrantedKeyword::Deathtouch),
    ("defender", crate::GrantedKeyword::Defender),
    ("double strike", crate::GrantedKeyword::DoubleStrike),
    ("first strike", crate::GrantedKeyword::FirstStrike),
    ("banding", crate::GrantedKeyword::Banding),
    ("defender", crate::GrantedKeyword::Defender),
    ("fear", crate::GrantedKeyword::Fear),
    ("flying", crate::GrantedKeyword::Flying),
    ("forestwalk", crate::GrantedKeyword::Forestwalk),
    ("haste", crate::GrantedKeyword::Haste),
    // Cursor recognizers need qualified names before their unqualified prefix.
    (
        "hexproof from black",
        crate::GrantedKeyword::HexproofFrom(vizier_content_magic::HexproofFromQuality::Black),
    ),
    (
        "hexproof from blue",
        crate::GrantedKeyword::HexproofFrom(vizier_content_magic::HexproofFromQuality::Blue),
    ),
    (
        "hexproof from green",
        crate::GrantedKeyword::HexproofFrom(vizier_content_magic::HexproofFromQuality::Green),
    ),
    (
        "hexproof from monocolored",
        crate::GrantedKeyword::HexproofFrom(vizier_content_magic::HexproofFromQuality::Monocolored),
    ),
    (
        "hexproof from red",
        crate::GrantedKeyword::HexproofFrom(vizier_content_magic::HexproofFromQuality::Red),
    ),
    (
        "hexproof from white",
        crate::GrantedKeyword::HexproofFrom(vizier_content_magic::HexproofFromQuality::White),
    ),
    ("hexproof", crate::GrantedKeyword::Hexproof),
    ("horsemanship", crate::GrantedKeyword::Horsemanship),
    ("indestructible", crate::GrantedKeyword::Indestructible),
    ("islandwalk", crate::GrantedKeyword::Islandwalk),
    ("infect", crate::GrantedKeyword::Infect),
    ("intimidate", crate::GrantedKeyword::Intimidate),
    ("lifelink", crate::GrantedKeyword::Lifelink),
    ("menace", crate::GrantedKeyword::Menace),
    ("shroud", crate::GrantedKeyword::Shroud),
    ("mountainwalk", crate::GrantedKeyword::Mountainwalk),
    ("phasing", crate::GrantedKeyword::Phasing),
    ("reach", crate::GrantedKeyword::Reach),
    ("shadow", crate::GrantedKeyword::Shadow),
    ("shroud", crate::GrantedKeyword::Shroud),
    ("skulk", crate::GrantedKeyword::Skulk),
    ("swampwalk", crate::GrantedKeyword::Swampwalk),
    ("trample", crate::GrantedKeyword::Trample),
    ("vigilance", crate::GrantedKeyword::Vigilance),
    ("wither", crate::GrantedKeyword::Wither),
];

pub(super) fn parse_granted_keyword(value: &str) -> Option<crate::GrantedKeyword> {
    GRANTED_KEYWORDS
        .iter()
        .find_map(|(name, keyword)| (*name == value).then_some(*keyword))
}

pub(crate) fn static_grant_ability_program(ordinal: u32) -> Program {
    grant_ability_program(ordinal, false)
}

fn grant_ability_program(ordinal: u32, only_if_absent: bool) -> Program {
    let mut program = crate::compiler_effects::constant_contribution_program(
        vec![i64::from(ordinal)],
        ContributionKind::GrantAbility,
    );
    let condition = Register::new(1, ValueType::Bool);
    program.operations.insert(
        1,
        Operation::ConstBool {
            out: condition,
            value: only_if_absent,
        },
    );
    let Operation::EmitContribution { inputs, .. } = &mut program.operations[2] else {
        unreachable!("constant contribution program");
    };
    inputs.push(condition);
    program
}

pub(super) fn targeted_grant_ability_program(ordinal: u32, only_if_absent: bool) -> Program {
    let mut program = grant_ability_program(ordinal, only_if_absent);
    program.captures = vec![vizier_rules::CaptureSpec {
        tag: 0,
        kind: vizier_rules::CaptureKind::LockedTarget,
        value_type: vizier_rules::ValueType::Target,
    }];
    program
}

pub(super) fn static_set_controller_program() -> Program {
    crate::compiler_effects::constant_contribution_program(
        Vec::new(),
        ContributionKind::SetController,
    )
}

pub(super) fn static_subtype_restriction_program(subtype: &str, kind: RestrictionKind) -> Program {
    let subtype_register = Register::new(0, ValueType::Subtype);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstSubtype {
                out: subtype_register,
                value: subtype.to_owned(),
            },
            Operation::EmitRestriction {
                kind,
                inputs: vec![subtype_register],
            },
            Operation::Return,
        ],
    }
}

include!("compiler_static_cost_modifiers.rs");

pub(super) fn static_set_basic_land_type_program(land_type: BasicLandType) -> Program {
    crate::compiler_effects::constant_contribution_program(
        vec![i64::from(land_type.runtime_bit())],
        ContributionKind::SetBasicLandType,
    )
}

pub(super) fn static_set_nonbasic_land_type_program(land_type: BasicLandType) -> Program {
    crate::compiler_effects::constant_contribution_program(
        vec![i64::from(land_type.runtime_bit())],
        ContributionKind::SetNonbasicLandType,
    )
}

pub(super) fn static_attached_chosen_basic_land_type_program() -> Program {
    crate::compiler_effects::state_query_int_contribution_program(
        QueryKind::ObjectChosenBasicLandType,
        1,
        Vec::new(),
        ContributionKind::SetBasicLandType,
    )
}
include!("compiler_static_animation.rs");
include!("compiler_static_tail.rs");

include!("compiler_static_contracts.rs");
