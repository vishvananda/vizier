use vizier_content_magic::{
    AbilityAst, BasicLandType, CharacteristicCount, CharacteristicExpression, EffectSpec,
    PermanentType, StaticControllerScope, StaticObjectRelation, StaticPermanentEffect,
    StaticPermanentSelector, StructuredAbility,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{
    color_operand, granted_keyword_operand, permanent_type_operand, target_subtype_operand,
};
use crate::ComplianceError;
use crate::content_support::{
    ability_ordinal, boolean_operand, composed_static, composed_static_with_zones, integer_operand,
    named_subtype_operand, rule_key_operand,
};
#[path = "static_ability_threshold.rs"]
mod threshold;

pub(super) fn structured(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    if operation.operation_key == "static_graveyard_count_modifier" {
        return threshold::structured(index, operation);
    }
    if operation.operation_key == "static_rampage" {
        let [amount] = operation.operands.as_slice() else {
            return Err(ComplianceError::invalid(
                "rampage requires one positive integer",
            ));
        };
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast: vizier_content_magic::rampage_keyword(integer_operand(amount)?)
                .ok_or_else(|| ComplianceError::invalid("rampage amount must be positive"))?,
        });
    }
    if let Some(ability) = super::stored_integer::static_ability(index, operation)? {
        return Ok(ability);
    }
    if operation.operation_key == "static_selected_permanent_effects" {
        return structured_selected_permanent_effects(index, operation);
    }
    if operation.operation_key
        == "static_source_power_toughness_while_controller_controls_basic_land"
    {
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast: conditional_source_modifier(operation)?,
        });
    }
    if is_cost_modifier(operation) {
        return structured_cost_modifier(index, operation);
    }
    if matches!(
        operation.operation_key.as_str(),
        "enters_with_counters"
            | "enters_with_variable_counters"
            | "static_counter_backed_self_prevention"
    ) {
        return super::clockwork::entry(index, operation);
    }
    if operation.operation_key == "enters_choose_opponent" {
        return structured_opponent_choice(index, operation);
    }
    if operation.operation_key == "static_animate_basic_land" {
        return structured_land_animation(index, operation);
    }
    if operation.operation_key == "static_damage_interception" {
        return structured_damage_interception(index, operation);
    }
    if matches!(
        operation.operation_key.as_str(),
        "enters_choose_basic_land_type" | "static_attached_chosen_basic_land_type"
    ) {
        return structured_chosen_basic_land_type(index, operation);
    }
    if let Some(ast) = attached_combat_effect(operation)? {
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast,
        });
    }
    if let Some(ast) = local_replacement_rule(operation)? {
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast,
        });
    }
    structured_intrinsic(index, operation)
}

fn conditional_source_modifier(
    operation: &proto::TypedOperation,
) -> Result<AbilityAst, ComplianceError> {
    let [power, toughness, land_type] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local conditional source modifier requires power, toughness, and one basic land type",
        ));
    };
    let land_type = basic_land_type_operand(land_type)?;
    let mut selector = attached_creature_selector(Vec::new());
    selector.object_relation = StaticObjectRelation::Source;
    Ok(composed_static(EffectSpec::Conditional {
        condition: vizier_content_magic::EffectCondition::ObjectSetNonEmpty(Box::new(
            vizier_content_magic::ObjectSetSelector {
                region: vizier_content_magic::RegionKind::Battlefield,
                region_owner: None,
                owner: None,
                controller: Some(vizier_content_magic::EffectRecipient::AbilityController),
                color: None,
                color_negated: false,
                permanent_types: vec![PermanentType::Land],
                required_subtypes: vec![land_type.oracle_name().to_owned()],
                excluded_subtypes: Vec::new(),
                excluded_keywords: Vec::new(),
                nontoken: false,
                tapped: None,
                tap_history: vizier_content_magic::ObjectSetTapHistory::Any,
                original_expansion: None,
                exclude_source: false,
            },
        )),
        effect: Box::new(EffectSpec::StaticPowerToughness {
            power: integer_operand(power)?,
            toughness: integer_operand(toughness)?,
            selector,
            keyword: None,
        }),
        otherwise: None,
    }))
}

fn structured_selected_permanent_effects(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    let [
        required,
        excluded,
        controller,
        source_state,
        color,
        remaining @ ..,
    ] = operation.operands.as_slice()
    else {
        return Err(ComplianceError::invalid(
            "selected permanent effects require selector and effect operands",
        ));
    };
    let required = permanent_type_operand(required)?;
    let excluded_permanent_types = if rule_key_operand(excluded) == Some("none") {
        Vec::new()
    } else {
        vec![permanent_type_operand(excluded)?]
    };
    let controller = match rule_key_operand(controller) {
        Some("any_controller") => StaticControllerScope::Any,
        Some("source_controller") => StaticControllerScope::SourceController,
        _ => {
            return Err(ComplianceError::invalid(
                "selected permanent controller scope is unsupported",
            ));
        }
    };
    let source_tapped = match rule_key_operand(source_state) {
        Some("any") => None,
        Some("tapped") => Some(true),
        Some("untapped") => Some(false),
        _ => {
            return Err(ComplianceError::invalid(
                "selected permanent source state is unsupported",
            ));
        }
    };
    let color = match rule_key_operand(color) {
        Some("any_color") => None,
        _ => Some(color_operand(color)?),
    };
    let mut effects = Vec::new();
    let mut cursor = 0;
    while cursor < remaining.len() {
        match rule_key_operand(&remaining[cursor]) {
            Some("grant_keyword") => {
                let keyword = remaining
                    .get(cursor + 1)
                    .ok_or_else(|| ComplianceError::invalid("selected keyword is required"))?;
                effects.push(StaticPermanentEffect::GrantKeyword(
                    granted_keyword_operand(keyword)?,
                ));
                cursor += 2;
            }
            Some("aura_attachment") => {
                let source_attachment_exempt = remaining.get(cursor + 1).ok_or_else(|| {
                    ComplianceError::invalid("Aura attachment source policy is required")
                })?;
                let preserve_existing = remaining.get(cursor + 2).ok_or_else(|| {
                    ComplianceError::invalid("Aura attachment existing policy is required")
                })?;
                effects.push(StaticPermanentEffect::RestrictAuraAttachment {
                    source_attachment_exempt: boolean_operand(source_attachment_exempt)?,
                    preserve_existing: boolean_operand(preserve_existing)?,
                });
                cursor += 3;
            }
            Some("controller_change_other_players") => {
                effects.push(StaticPermanentEffect::RestrictControllerChangeToOtherPlayers);
                cursor += 1;
            }
            Some("attack_cost_sacrifice_land") => {
                effects.push(StaticPermanentEffect::RestrictAttackUnlessControllerSacrificesLand);
                cursor += 1;
            }
            _ => {
                return Err(ComplianceError::invalid(
                    "selected permanent effect is unsupported",
                ));
            }
        }
    }
    if effects.is_empty() {
        return Err(ComplianceError::invalid(
            "selected permanent effects must be nonempty",
        ));
    }
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: composed_static(EffectSpec::StaticSelectedPermanentEffects {
            selector: StaticPermanentSelector {
                permanent_types: vec![required],
                type_match: vizier_content_magic::StaticTypeMatch::Any,
                excluded_permanent_types,
                subtypes: Vec::new(),
                supertype: None,
                color,
                color_negated: false,
                controller,
                tapped: None,
                source_tapped,
                object_filter: None,
                attacking: false,
                blocking: false,
                object_relation: StaticObjectRelation::Any,
                predicate: None,
            },
            effects,
        }),
    })
}

fn structured_damage_interception(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    let operands = operation.operands.as_slice();
    let outcome_key = operands
        .first()
        .and_then(rule_key_operand)
        .ok_or_else(|| ComplianceError::invalid("static damage outcome is required"))?;
    let (outcome, mut index_after_outcome) = match outcome_key {
        "prevent" => (vizier_content_magic::StaticDamageOutcome::Prevent, 1),
        "redirect_to_source" => (
            vizier_content_magic::StaticDamageOutcome::RedirectToSource,
            1,
        ),
        "controller_life_floor" => {
            let minimum = operands
                .get(1)
                .map(integer_operand)
                .transpose()?
                .filter(|value| *value > 0)
                .ok_or_else(|| ComplianceError::invalid("life-floor minimum must be positive"))?;
            (
                vizier_content_magic::StaticDamageOutcome::ControllerLifeFloor { minimum },
                2,
            )
        }
        _ => {
            return Err(ComplianceError::invalid(
                "static damage outcome is unsupported",
            ));
        }
    };
    let source_kind = operands
        .get(index_after_outcome)
        .and_then(rule_key_operand)
        .ok_or_else(|| ComplianceError::invalid("static damage source is required"))?;
    index_after_outcome += 1;
    let recipient_index = operands
        .iter()
        .enumerate()
        .skip(index_after_outcome)
        .find_map(|(index, operand)| {
            matches!(
                rule_key_operand(operand),
                Some(
                    "source"
                        | "attached_object"
                        | "source_and_band"
                        | "attached_object_and_source"
                        | "controller",
                )
            )
            .then_some(index)
        })
        .ok_or_else(|| ComplianceError::invalid("static damage recipient is required"))?;
    let source = match source_kind {
        "any" if recipient_index == index_after_outcome => {
            vizier_content_magic::StaticDamageSource::Any
        }
        "subtype" if recipient_index == index_after_outcome + 1 => {
            vizier_content_magic::StaticDamageSource::Subtype(named_subtype_operand(
                &operands[index_after_outcome],
            )?)
        }
        "card_types" if recipient_index > index_after_outcome => {
            let mut permanent_types = operands[index_after_outcome..recipient_index]
                .iter()
                .map(permanent_type_operand)
                .collect::<Result<Vec<_>, _>>()?;
            permanent_types.sort_by_key(|value| value.runtime_bit());
            permanent_types.dedup();
            vizier_content_magic::StaticDamageSource::PermanentTypes(permanent_types)
        }
        _ => {
            return Err(ComplianceError::invalid(
                "static damage source operands are invalid",
            ));
        }
    };
    let recipient = match rule_key_operand(&operands[recipient_index]) {
        Some("source") => vizier_content_magic::StaticDamageRecipient::Source,
        Some("attached_object") => vizier_content_magic::StaticDamageRecipient::AttachedObject,
        Some("source_and_band") => {
            vizier_content_magic::StaticDamageRecipient::SourceAndCreaturesBandedWithSource
        }
        Some("attached_object_and_source") => {
            vizier_content_magic::StaticDamageRecipient::AttachedObjectAndSource
        }
        Some("controller") => vizier_content_magic::StaticDamageRecipient::Controller,
        _ => {
            return Err(ComplianceError::invalid(
                "static damage recipient is unsupported",
            ));
        }
    };
    let condition = match operands.get(recipient_index + 1).and_then(rule_key_operand) {
        Some("always") => vizier_content_magic::StaticDamageCondition::Always,
        Some("attacking") => vizier_content_magic::StaticDamageCondition::SourceAttacking,
        Some("untapped") => vizier_content_magic::StaticDamageCondition::SourceUntapped,
        Some("combat") => vizier_content_magic::StaticDamageCondition::CombatOnly,
        _ => {
            return Err(ComplianceError::invalid(
                "static damage condition is unsupported",
            ));
        }
    };
    if recipient_index + 2 != operands.len() {
        return Err(ComplianceError::invalid(
            "static damage interception has trailing operands",
        ));
    }
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: static_effect(EffectSpec::StaticDamageInterception {
            source,
            recipient,
            condition,
            outcome,
        }),
    })
}

fn local_replacement_rule(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    let ast = match operation.operation_key.as_str() {
        "static_maximum_hand_size" => maximum_hand_size(operation)?,
        "static_effect_discard_may_topdeck" => static_effect(
            vizier_content_magic::EffectSpec::StaticEffectDiscardMayTopdeck(
                vizier_content_magic::StaticRuleEffect::DiscardMayTopdeck,
            ),
        ),
        "static_cant_lose_for_life_total" => {
            static_effect(vizier_content_magic::EffectSpec::StaticCantLoseForLifeTotal)
        }
        "static_replace_life_gain_with_draw" => {
            static_effect(vizier_content_magic::EffectSpec::StaticReplaceLifeGainWithDraw)
        }
        "enters_lose_controller_life_total" => {
            static_effect(vizier_content_magic::EffectSpec::EntersLoseControllerLifeTotal)
        }
        _ => return Ok(None),
    };
    if operation.operation_key != "static_maximum_hand_size" && !operation.operands.is_empty() {
        return Err(ComplianceError::invalid(
            "local replacement rules take no operands",
        ));
    }
    Ok(Some(ast))
}

fn maximum_hand_size(operation: &proto::TypedOperation) -> Result<AbilityAst, ComplianceError> {
    let [player, maximum] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "maximum hand size requires player and maximum operands",
        ));
    };
    let player = match rule_key_operand(player) {
        Some("source_controller") => vizier_content_magic::StaticPlayerReference::SourceController,
        Some("chosen_player") => vizier_content_magic::StaticPlayerReference::ChosenPlayer,
        _ => {
            return Err(ComplianceError::invalid(
                "maximum hand size player is unsupported",
            ));
        }
    };
    let maximum = if rule_key_operand(maximum) == Some("unlimited") {
        vizier_content_magic::MaximumHandSize::Unlimited
    } else {
        vizier_content_magic::MaximumHandSize::Fixed(
            u16::try_from(integer_operand(maximum)?)
                .map_err(|_| ComplianceError::invalid("maximum hand size is out of range"))?,
        )
    };
    Ok(static_effect(
        vizier_content_magic::EffectSpec::StaticMaximumHandSize { player, maximum },
    ))
}

fn structured_intrinsic(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    let ast = match (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        ("enters_tapped", []) => {
            static_effect(vizier_content_magic::EffectSpec::EntersTapped { unless: None })
        }
        ("enters_tapped_unless_any_player_life_at_most", [threshold]) => {
            static_effect(vizier_content_magic::EffectSpec::EntersTapped {
                unless: Some(
                    vizier_content_magic::EntryTapException::AnyPlayerLifeAtMost(integer_operand(
                        threshold,
                    )?),
                ),
            })
        }
        ("static_protection_from_artifacts", []) => {
            composed_static(EffectSpec::StaticEffectDiscardMayTopdeck(
                vizier_content_magic::StaticRuleEffect::ProtectionFromArtifacts,
            ))
        }
        ("static_protection_from_color", [color]) => {
            composed_static(EffectSpec::StaticProtectionFromColor(
                vizier_content_magic::PermanentSetColor::Constant(color_operand(color)?),
            ))
        }
        ("static_attached_protection_from_color", [color, source_attachment_exempt]) => {
            composed_static(EffectSpec::StaticAttachedProtectionFromColor {
                color: vizier_content_magic::PermanentSetColor::Constant(color_operand(color)?),
                selector: attached_creature_selector(Vec::new()),
                source_attachment_exempt: boolean_operand(source_attachment_exempt)?,
            })
        }
        ("static_basic_land_type", [land_type, selector])
            if rule_key_operand(selector) == Some("attached_land") =>
        {
            composed_static(EffectSpec::StaticBasicLandType {
                land_type: basic_land_type_operand(land_type)?,
                selector: land_selector(Vec::new(), true),
                nonbasic_only: false,
            })
        }
        ("static_basic_land_type", [land_type, selector, subtype])
            if rule_key_operand(selector) == Some("land_subtype") =>
        {
            let subtype = basic_land_type_operand(subtype)?;
            composed_static(EffectSpec::StaticBasicLandType {
                land_type: basic_land_type_operand(land_type)?,
                selector: land_selector(vec![subtype.oracle_name().to_owned()], false),
                nonbasic_only: false,
            })
        }
        ("static_animate_attached_noncreature_artifact_mana_value", []) => {
            attached_artifact_animation()
        }
        ("static_attached_keyword_aura_restriction", [keyword, permanent_type]) => {
            composed_static(EffectSpec::StaticSelectedPermanentEffects {
                selector: attached_selector(permanent_type_operand(permanent_type)?),
                effects: vec![
                    StaticPermanentEffect::GrantKeyword(granted_keyword_operand(keyword)?),
                    StaticPermanentEffect::RestrictAuraAttachment {
                        source_attachment_exempt: true,
                        preserve_existing: false,
                    },
                ],
            })
        }
        (
            "static_define_power_toughness_from_count" | "static_power_toughness_equal_to_count",
            [selector],
        ) => static_power_toughness_from_count(selector, 0)?,
        ("static_define_power_toughness_from_count", [selector, offset]) => {
            static_power_toughness_from_count(selector, integer_operand(offset)?)?
        }
        (
            "static_define_power_toughness_from_count" | "static_power_toughness_equal_to_count",
            _,
        ) => {
            return Err(ComplianceError::invalid(
                "local characteristic count requires one selector and an optional integer offset",
            ));
        }
        ("static_attached_power_toughness_half_controller_basic_lands", [land_type]) => {
            composed_static(
                EffectSpec::StaticAttachedPowerToughnessHalfControllerBasicLands {
                    land_type: basic_land_type_operand(land_type)?,
                    selector: attached_creature_selector(Vec::new()),
                },
            )
        }
        ("static_redirect_unblocked_combat_damage_to_self", []) => static_effect(
            vizier_content_magic::EffectSpec::StaticRedirectUnblockedCombatDamageToSelf,
        ),
        ("static_players_skip_untap_steps", []) => {
            static_effect(vizier_content_magic::EffectSpec::StaticPlayersSkipUntapSteps)
        }
        ("static_optional_skip_turn_while_tapped", []) => {
            static_effect(vizier_content_magic::EffectSpec::StaticOptionalSkipTurnWhileTapped)
        }
        ("static_optional_skip_draw_during_draw_step", []) => {
            static_effect(vizier_content_magic::EffectSpec::OmitDrawStep {
                optional: true,
                life_gain: None,
            })
        }
        ("enters_tapped", _) => {
            return Err(ComplianceError::invalid(
                "local enters-tapped ability takes no operands",
            ));
        }
        ("static_protection_from_color", _) => {
            return Err(ComplianceError::invalid(
                "local protection ability requires one color",
            ));
        }
        ("static_attached_protection_from_color", _) => {
            return Err(ComplianceError::invalid(
                "local attached protection requires one color and one source exemption",
            ));
        }
        ("static_attached_blockable_only_by_subtype", _) => {
            return Err(ComplianceError::invalid(
                "local attached blocking restriction requires the Wall subtype",
            ));
        }
        ("static_attached_must_be_blocked_by_all_able", _) => {
            return Err(ComplianceError::invalid(
                "local attached blocking requirement takes no operands",
            ));
        }
        ("static_attached_can_attack_as_though_no_defender", _) => {
            return Err(ComplianceError::invalid(
                "local attached defender exception requires one subtype",
            ));
        }
        ("static_attached_can_attack_as_though_haste", _) => {
            return Err(ComplianceError::invalid(
                "local attached attack-haste exception requires the creature card type",
            ));
        }
        ("static_basic_land_type", _) => {
            return Err(ComplianceError::invalid(
                "local land type change requires one basic land type and a typed selector",
            ));
        }
        ("static_animate_basic_land", _) => {
            return Err(ComplianceError::invalid(
                "local animated land requires a basic land type, power, toughness, and optional color",
            ));
        }
        ("static_animate_attached_noncreature_artifact_mana_value", _) => {
            return Err(ComplianceError::invalid(
                "local attached artifact animation takes no operands",
            ));
        }
        ("static_attached_keyword_aura_restriction", _) => {
            return Err(ComplianceError::invalid(
                "local attached keyword Aura restriction requires one keyword and one card type",
            ));
        }
        ("static_attached_power_toughness_half_controller_basic_lands", _) => {
            return Err(ComplianceError::invalid(
                "local attached half-count modifier requires one basic land type",
            ));
        }
        ("static_redirect_unblocked_combat_damage_to_self", _) => {
            return Err(ComplianceError::invalid(
                "local unblocked combat-damage redirection takes no operands",
            ));
        }
        ("static_players_skip_untap_steps", _) => {
            return Err(ComplianceError::invalid(
                "local skip-untap restriction takes no operands",
            ));
        }
        ("static_optional_skip_turn_while_tapped", _) => {
            return Err(ComplianceError::invalid(
                "local optional turn-skip replacement takes no operands",
            ));
        }
        ("static_optional_skip_draw_during_draw_step", _) => {
            return Err(ComplianceError::invalid(
                "local optional draw-skip replacement takes no operands",
            ));
        }
        _ => unreachable!("intrinsic static operation was prefiltered"),
    };
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast,
    })
}

fn attached_combat_effect(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    let effect = match (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        ("static_attached_blockable_only_by_subtype", [subtype])
            if target_subtype_operand(subtype)? == "Wall" =>
        {
            vizier_content_magic::EffectSpec::StaticAttachedBlockableOnlyByWalls {
                selector: attached_creature_selector(Vec::new()),
            }
        }
        ("static_attached_must_be_blocked_by_all_able", []) => {
            vizier_content_magic::EffectSpec::StaticAttachedMustBeBlockedByAllAble {
                selector: attached_creature_selector(Vec::new()),
                flying_only: false,
            }
        }
        ("static_attached_can_attack_as_though_no_defender", [subtype]) => {
            vizier_content_magic::EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn {
                selector: Some(attached_creature_selector(vec![target_subtype_operand(
                    subtype,
                )?])),
            }
        }
        ("static_attached_can_attack_as_though_haste", [permanent_type])
            if permanent_type_operand(permanent_type)? == PermanentType::Creature =>
        {
            vizier_content_magic::EffectSpec::StaticAttachedCanAttackAsThoughHaste {
                selector: attached_creature_selector(Vec::new()),
                unless_entered_this_turn: false,
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(static_effect(effect)))
}

fn static_effect(effect: vizier_content_magic::EffectSpec) -> AbilityAst {
    AbilityAst::StaticEffects {
        active_zones: vec![vizier_content_magic::AbilityZone::Battlefield],
        effects: vec![effect],
        duration: Some(vizier_content_magic::EffectDuration::WhileSource),
    }
}

fn attached_artifact_animation() -> AbilityAst {
    composed_static(EffectSpec::StaticAnimateNoncreatureArtifactManaValue {
        selector: attached_selector(PermanentType::Artifact),
        continues_until_end_of_turn_after_source_leaves: false,
    })
}

fn structured_opponent_choice(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    if !operation.operands.is_empty() {
        return Err(ComplianceError::invalid(
            "local opponent entry choice takes no operands",
        ));
    }
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: static_effect(vizier_content_magic::EffectSpec::EntersChooseValues {
            choices: vec![vizier_content_magic::EntryValueKind::Opponent].into(),
        }),
    })
}

fn structured_chosen_basic_land_type(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    let ast = match (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        ("enters_choose_basic_land_type", []) => {
            static_effect(vizier_content_magic::EffectSpec::EntersChooseValues {
                choices: vec![vizier_content_magic::EntryValueKind::BasicLandType].into(),
            })
        }
        ("static_attached_chosen_basic_land_type", [chosen])
            if rule_key_operand(chosen) == Some("chosen") =>
        {
            composed_static(EffectSpec::StaticAttachedChosenBasicLandType {
                selector: land_selector(Vec::new(), true),
            })
        }
        ("enters_choose_basic_land_type", _) => {
            return Err(ComplianceError::invalid(
                "local basic-land-type entry choice takes no operands",
            ));
        }
        ("static_attached_chosen_basic_land_type", _) => {
            return Err(ComplianceError::invalid(
                "local attached chosen land type requires the chosen selector",
            ));
        }
        _ => unreachable!("chosen basic-land-type operation was prefiltered"),
    };
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast,
    })
}

fn structured_land_animation(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    let ast = match operation.operands.as_slice() {
        [land_type, power, toughness] => composed_static(EffectSpec::StaticAnimateBasicLand {
            selector: basic_land_selector(basic_land_type_operand(land_type)?),
            power: integer_operand(power)?,
            toughness: integer_operand(toughness)?,
            color: None,
        }),
        [land_type, power, toughness, color] => {
            composed_static(EffectSpec::StaticAnimateBasicLand {
                selector: basic_land_selector(basic_land_type_operand(land_type)?),
                power: integer_operand(power)?,
                toughness: integer_operand(toughness)?,
                color: Some(color_operand(color)?),
            })
        }
        _ => {
            return Err(ComplianceError::invalid(
                "local animated land requires a basic land type, power, toughness, and optional color",
            ));
        }
    };
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast,
    })
}

fn is_cost_modifier(operation: &proto::TypedOperation) -> bool {
    matches!(
        operation.operation_key.as_str(),
        "static_spell_cost_increase"
            | "static_morph_cost_increase"
            | "static_activated_ability_cost_modifier"
    )
}

fn structured_cost_modifier(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    let ast = match (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        ("static_morph_cost_increase", [generic]) => {
            composed_static(EffectSpec::MorphCostIncrease {
                generic: positive_u32(generic, "morph cost increase")?,
            })
        }
        ("static_spell_cost_increase", [color, generic]) => {
            composed_static(EffectSpec::StaticSpellCostIncrease {
                color: Some(color_operand(color)?),
                modification: vizier_content_magic::StaticGenericCostModification::Increase(
                    positive_u32(generic, "spell cost increase")?,
                ),
            })
        }
        (
            "static_activated_ability_cost_modifier",
            [
                relation,
                color,
                permanent_type,
                modification,
                amount,
                minimum,
                target_relation,
                ability_filter,
            ],
        ) => {
            let object_relation = match rule_key_operand(relation) {
                Some("any") => vizier_content_magic::StaticObjectRelation::Any,
                Some("attached") => vizier_content_magic::StaticObjectRelation::AttachedToSource,
                _ => {
                    return Err(ComplianceError::invalid(
                        "cost modifier relation is unsupported",
                    ));
                }
            };
            let target_relation = match rule_key_operand(target_relation) {
                Some("any") => vizier_content_magic::StaticActivatedAbilityTargetRelation::Any,
                Some("targets_source") => {
                    vizier_content_magic::StaticActivatedAbilityTargetRelation::TargetsSource
                }
                _ => {
                    return Err(ComplianceError::invalid(
                        "cost modifier target relation is unsupported",
                    ));
                }
            };
            let ability_filter = match rule_key_operand(ability_filter) {
                Some("any") => vizier_content_magic::StaticActivatedAbilityFilter::Any,
                Some("equip") => vizier_content_magic::StaticActivatedAbilityFilter::Equip,
                _ => {
                    return Err(ComplianceError::invalid(
                        "cost modifier ability filter is unsupported",
                    ));
                }
            };
            let color = match rule_key_operand(color) {
                Some("any") => None,
                _ => Some(color_operand(color)?),
            };
            let amount = positive_u32(amount, "activated-ability cost modifier")?;
            let minimum = u32::try_from(integer_operand(minimum)?)
                .map_err(|_| ComplianceError::invalid("cost modifier minimum is out of range"))?;
            let modification = match rule_key_operand(modification) {
                Some("increase") if minimum == 0 => {
                    vizier_content_magic::StaticGenericCostModification::Increase(amount)
                }
                Some("reduce") => vizier_content_magic::StaticGenericCostModification::Reduce {
                    amount,
                    minimum_total_mana: minimum,
                },
                _ => {
                    return Err(ComplianceError::invalid(
                        "cost modifier operation is unsupported",
                    ));
                }
            };
            composed_static(EffectSpec::StaticActivatedAbilityCostModification {
                selector: vizier_content_magic::ActivatedCostScope::Permanent(
                    vizier_content_magic::StaticActivatedAbilitySelector {
                        color,
                        permanent_type: permanent_type_operand(permanent_type)?,
                        object_relation,
                        target_relation,
                        ability_filter,
                    },
                ),
                modification,
            })
        }
        ("static_spell_cost_increase", _) => {
            return Err(ComplianceError::invalid(
                "local spell cost increase requires one color and positive generic amount",
            ));
        }
        ("static_morph_cost_increase", _) => {
            return Err(ComplianceError::invalid(
                "local morph cost increase requires a positive generic amount",
            ));
        }
        ("static_activated_ability_cost_modifier", _) => {
            return Err(ComplianceError::invalid(
                "local activated-ability cost modifier requires relation, color, card type, operation, amount, minimum, target relation, and ability filter",
            ));
        }
        _ => unreachable!("cost-modifier operation was prefiltered"),
    };
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast,
    })
}

fn basic_land_type_operand(value: &proto::Value) -> Result<BasicLandType, ComplianceError> {
    super::basic_land::operand(value)
}

fn static_power_toughness_from_count(
    selector: &proto::Value,
    offset: i64,
) -> Result<AbilityAst, ComplianceError> {
    let count = match rule_key_operand(selector) {
        Some("battlefield_creatures_named_source") => {
            CharacteristicCount::BattlefieldCreaturesNamedSource
        }
        Some("source_controller_non_wall_creatures") => {
            CharacteristicCount::SourceControllerNonWallCreatures
        }
        Some("source_controller_swamps") => CharacteristicCount::SourceControllerSwamps,
        Some("source_controller_or_attacking_defender_forests") => {
            CharacteristicCount::SourceControllerOrAttackingDefenderForests
        }
        Some("opponents_artifacts") => CharacteristicCount::OpponentsArtifacts,
        Some("chosen_player_creatures") => CharacteristicCount::ChosenPlayerCreatures,
        _ => {
            return Err(ComplianceError::unsupported(
                "local characteristic count selector is unsupported",
            ));
        }
    };
    let count = CharacteristicExpression::Count(count);
    let value = if offset == 0 {
        count
    } else {
        CharacteristicExpression::Add(
            Box::new(CharacteristicExpression::Constant(offset)),
            Box::new(count),
        )
    };
    Ok(composed_static_with_zones(
        EffectSpec::Primitive(
            vizier_content_magic::EffectPrimitive::DefineCharacteristics {
                definitions: vizier_content_magic::CharacteristicValues {
                    values: [Some(value.clone()), Some(value)],
                    keys: std::marker::PhantomData,
                },
            },
        ),
        vec![vizier_content_magic::AbilityZone::Any],
    ))
}

fn positive_u32(value: &proto::Value, label: &str) -> Result<u32, ComplianceError> {
    u32::try_from(integer_operand(value)?)
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| ComplianceError::invalid(format!("local {label} must be positive")))
}

fn land_selector(subtypes: Vec<String>, attached_to_source: bool) -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: vec![PermanentType::Land],
        type_match: vizier_content_magic::StaticTypeMatch::Any,
        excluded_permanent_types: Vec::new(),
        subtypes,
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        object_filter: None,
        attacking: false,
        blocking: false,
        object_relation: if attached_to_source {
            StaticObjectRelation::AttachedToSource
        } else {
            StaticObjectRelation::Any
        },
        predicate: None,
    }
}

pub(super) fn attached_creature_selector(subtypes: Vec<String>) -> StaticPermanentSelector {
    StaticPermanentSelector {
        subtypes,
        ..attached_selector(PermanentType::Creature)
    }
}

fn attached_selector(permanent_type: PermanentType) -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: vec![permanent_type],
        type_match: vizier_content_magic::StaticTypeMatch::Any,
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        object_filter: None,
        attacking: false,
        blocking: false,
        object_relation: StaticObjectRelation::AttachedToSource,
        predicate: None,
    }
}

fn basic_land_selector(land_type: BasicLandType) -> StaticPermanentSelector {
    land_selector(vec![land_type.oracle_name().to_owned()], false)
}
