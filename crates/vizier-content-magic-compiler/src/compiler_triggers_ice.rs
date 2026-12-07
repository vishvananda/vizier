use crate::{
    AbilityAst, AbilityZone, BasicLandType, EffectDuration, EffectSpec, PermanentType,
    SourceTapCondition, TargetSpecPredicate, TriggerControllerScope, TriggerPlayer, TriggerStep,
    TriggerSubject,
};

use super::{ZoneChangeTriggerParts, zone_change_sacrifice_trigger_ast};

pub(crate) fn upkeep_chosen_landwalk() -> (AbilityAst, &'static str, &'static str) {
    let trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    let granted =
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector: crate::StaticPermanentSelector {
                permanent_types: vec![PermanentType::Creature],
                excluded_permanent_types: Vec::new(),
                subtypes: Vec::new(),
                supertype: None,
                color: None,
                color_negated: false,
                controller: crate::StaticControllerScope::Any,
                tapped: None,
                source_tapped: None,
                with_counter: None,
                attacking: false,
                blocking: false,
                object_relation: crate::StaticObjectRelation::Source,
            },
            effects: vec![crate::StaticPermanentEffect::GrantChosenLandTypeLandwalk],
        });
    let mut ast = crate::ability_spec::trigger_ast(
        trigger,
        vec![
            EffectSpec::ScalarValueChoice(crate::compiler_value_choice::source_land_type()),
            EffectSpec::GiveAbility {
                recipient: crate::EffectRecipient::Source,
                granted: Box::new(granted),
                granted_syntax: "keyword.landwalk_chosen_land_type",
                granted_mechanic: "combat.landwalk_chosen_land_type",
                granted_ability_ordinal: 0,
            },
        ],
    );
    if let AbilityAst::TriggeredEffects { duration, .. } = &mut ast {
        *duration = Some(EffectDuration::UntilEndOfTurn);
    }
    (
        ast,
        "trigger.upkeep_choose_land_type_landwalk",
        "choice.upkeep_land_type_landwalk",
    )
}

pub(crate) fn defending_player_may_draw() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            crate::TriggerSpec {
                event: crate::TriggerEventKind::AttackersDeclared,
                step: None,
                source_tap_condition: crate::SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::PlayerMayDraw {
                player: TriggerPlayer::DefendingPlayer,
                count: 1,
            }],
        ),
        "trigger.source_attacks_defending_player_may_draw",
        "trigger.resolution_defending_player_optional_draw",
    )
}

pub(crate) fn optional_source_colors() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            crate::ability_spec::step_trigger_spec(
                TriggerStep::Upkeep,
                TriggerControllerScope::SourceController,
                SourceTapCondition::Any,
            ),
            vec![EffectSpec::ScalarValueChoice(
                crate::compiler_value_choice::optional_source_colors(),
            )],
        ),
        "trigger.upkeep_optional_source_color",
        "trigger.optional_source_color",
    )
}

pub(crate) fn upkeep_parity_controller_change(
    even: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    let transfer = vec![EffectSpec::SetController {
        recipient: crate::EffectRecipient::Source,
        controller: crate::EffectPlayer::Target,
    }];
    let (success, failure) = if even {
        (Vec::new(), transfer)
    } else {
        (transfer, Vec::new())
    };
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Battlefield],
            targets: vec![crate::ability_spec::one(
                TargetSpecPredicate::OpponentPlayer,
            )],
            mode_choice: None,
            effects: vec![EffectSpec::BinaryBranch {
                kind: crate::BinaryBranchKind::PermanentCountParity,
                success,
                failure,
            }],
            duration: None,
        },
        "trigger.upkeep_even_permanent_count_control_change",
        "trigger.upkeep_even_permanent_count_control_change",
    )
}

pub(crate) fn permanent_count_parity_mountain_mana() -> (AbilityAst, &'static str, &'static str) {
    let pump = |power, toughness| {
        EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
            changes: crate::CharacteristicValues {
                values: [
                    crate::NumberExpr::Constant(power),
                    crate::NumberExpr::Constant(toughness),
                ],
                keys: std::marker::PhantomData,
            },
            selection: crate::MagicCharacteristicSetSelection {
                color: Some(crate::ManaColor::Red),
                attacking: false,
                blocking: false,
                exclude_source: false,
                selector: None,
                relation: crate::MagicCharacteristicSetRelation::Any,
            },
            scale_by_count: false,
            rider: None,
        })
    };
    (
        crate::ability_spec::step_trigger_ast(
            TriggerStep::Upkeep,
            TriggerControllerScope::Any,
            SourceTapCondition::Any,
            EffectSpec::BinaryBranch {
                kind: crate::BinaryBranchKind::PermanentCountParity,
                success: vec![
                    pump(1, 1),
                    EffectSpec::ManaProduction {
                        land_type: Some(BasicLandType::Mountain),
                        controller: None,
                        output: crate::ManaColor::Red,
                        amount: Some(1),
                    },
                ],
                failure: vec![
                    pump(-1, -1),
                    EffectSpec::ManaProduction {
                        land_type: Some(BasicLandType::Mountain),
                        controller: None,
                        output: crate::ManaColor::Colorless,
                        amount: None,
                    },
                ],
            },
        ),
        "trigger.each_upkeep_permanent_count_parity",
        "trigger.permanent_count_parity_effects",
    )
}

pub(crate) fn entry_tap_selector(
    permanent_types: Vec<PermanentType>,
    required_subtypes: Vec<String>,
    color: Option<crate::PermanentSetColor>,
) -> crate::ObjectSetSelector {
    crate::ObjectSetSelector {
        color,
        color_negated: false,
        region: vizier_rules::RegionKind::Battlefield,
        region_owner: None,
        permanent_types,
        controller: None,
        owner: None,
        required_subtypes,
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    }
}

#[derive(Clone, Copy)]
pub(crate) enum ZoneSacrifice {
    CreatureDeath,
    SourceCreatureEntry,
}

pub(crate) fn zone_sacrifice(form: ZoneSacrifice) -> (AbilityAst, &'static str, &'static str) {
    let (parts, sacrifice, syntax, mechanic) = match form {
        ZoneSacrifice::CreatureDeath => (
            ZoneChangeTriggerParts {
                from_zone: Some(AbilityZone::Battlefield),
                to_zone: Some(AbilityZone::Graveyard),
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                permanent_types: vec![PermanentType::Creature],
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Any,
            },
            crate::ResolutionSacrificeSpec {
                unless_opponent_counters: None,
                predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]),
                controller: TriggerPlayer::SubjectController,
                chooser: crate::ResolutionSacrificeChooser::Controller,
                exclude_source: false,
                source_only: false,
                minimum: 1,
                effect_on: crate::ResolutionSacrificeOutcome::Sacrificed,
            },
            "trigger.creature_dies_controller_sacrifices_land",
            "trigger.creature_death_controller_sacrifice_land",
        ),
        ZoneSacrifice::SourceCreatureEntry => (
            ZoneChangeTriggerParts {
                from_zone: None,
                to_zone: Some(AbilityZone::Battlefield),
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                permanent_types: vec![PermanentType::Creature],
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::Source,
            },
            crate::ResolutionSacrificeSpec {
                unless_opponent_counters: None,
                predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
                controller: TriggerPlayer::AbilityController,
                chooser: crate::ResolutionSacrificeChooser::Controller,
                exclude_source: false,
                source_only: false,
                minimum: 1,
                effect_on: crate::ResolutionSacrificeOutcome::Sacrificed,
            },
            "trigger.enters_sacrifice_creature",
            "trigger.enters_sacrifice_creature",
        ),
    };
    (
        zone_change_sacrifice_trigger_ast(parts, sacrifice),
        syntax,
        mechanic,
    )
}
