use crate::{
    AbilitySource, DefinitionCatalog, GrantedKeyword, ManaColor, ManaKind, ManaSymbol,
    PermanentType, StaticObjectRelation, StaticOperation, StaticSelectorDefinition,
};

use super::fragments::{TokenBuilder, append_power_toughness_modifier, object_subject};
use super::static_render::{append_selector_noun, static_subject};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn damage_selector_error() -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    Err(RulesTextErrorKind::InvalidProgramShape(
        "combat damage assignment requires a selected permanent",
    ))
}

#[path = "static_selected_attached_aura_render.rs"]
mod attached_aura_render;
pub(super) use attached_aura_render::render as render_attached_aura;
#[path = "static_selected_attached_attack_render.rs"]
mod attached_attack_render;
#[path = "static_selected_attached_combat_damage_render.rs"]
mod attached_combat_damage_render;
#[path = "static_selected_colorless_land_render.rs"]
mod attached_land_render;
#[path = "static_selected_attached_lock_render.rs"]
mod attached_lock_render;
#[path = "static_selected_attack_requirement_render.rs"]
mod attack_requirement_render;
#[path = "static_selected_render_canonical_buff.rs"]
mod canonical_buff;
#[path = "static_selected_characteristic_render.rs"]
pub(crate) mod characteristic_render;
#[path = "static_selected_conditional_keyword_render.rs"]
mod conditional_keyword_render;
#[path = "static_selected_fealty_render.rs"]
pub(crate) mod fealty_render;
#[path = "static_selected_keyword_loss_render.rs"]
mod keyword_loss_render;
#[path = "static_selected_land_aura_render.rs"]
mod land_aura;
#[path = "static_selected_land_effects_render.rs"]
mod land_effects_render;
#[path = "static_selected_override_render.rs"]
mod override_render;
#[path = "static_selected_participation_render.rs"]
mod participation_render;
#[path = "static_selected_restriction_render.rs"]
pub(super) mod restriction_render;
#[path = "static_selected_subtype_condition_render.rs"]
mod subtype_condition_render;

#[cfg(test)]
pub(in crate::rules_text) fn assert_aura_animation_contract() {
    characteristic_render::assert_aura_animation_contract();
}

pub(super) fn is_selected_permanent_operation(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::CanBlockAnyNumber
            | StaticOperation::SetConstantBasePowerToughness { .. }
            | StaticOperation::ChangeSelectedCardTypes { .. }
            | StaticOperation::SetCardName(_)
            | StaticOperation::SetControllerToMonarch
            | StaticOperation::SetColorSet(_)
            | StaticOperation::ChangeCapturedCardTypes { .. }
            | StaticOperation::AddColorSet(_)
            | StaticOperation::AddSourceChosenColor
            | StaticOperation::GrantActivatedAbilitiesFromLandCardsInGraveyards
            | StaticOperation::GrantSelectedKeyword(_)
            | StaticOperation::RemoveSelectedKeyword(_)
            | StaticOperation::GrantSelectedSupertype(_)
            | StaticOperation::RemoveSelectedSupertype(_)
            | StaticOperation::AuraAttachmentRestriction { .. }
            | StaticOperation::ControllerChangeToOtherPlayerRestriction
            | StaticOperation::LandManaProduction(_)
            | StaticOperation::ManaMultiplier(_)
            | StaticOperation::CantAttackIfAttackedDuringControllersLastTurn
            | StaticOperation::CantAttack
            | StaticOperation::AttacksEachCombatIfAble
            | StaticOperation::CantAttackSourceController
            | StaticOperation::CantAttackSourceControllerOrPlaneswalkers
            | StaticOperation::CantAttackSourceControllerUnlessPaid { .. }
            | StaticOperation::CantBlockSourceControllerUnlessPaid { .. }
            | StaticOperation::AssignCombatDamageUsingToughness
            | StaticOperation::CantBlock
            | StaticOperation::CantBeBlockedByMoreThanOne
            | StaticOperation::CantBeBlockedByGreaterPower
            | StaticOperation::CantActivateAbilities
            | StaticOperation::AllowControllerIgnoreAttachedRestrictions { .. }
            | StaticOperation::CantCastSpellsWithPermanentType(_)
            | StaticOperation::CantBeTargetedBySpellsUnlessAttackedOrBlocked
            | StaticOperation::CantBlockUnlessControllerPays { .. }
            | StaticOperation::CantAttackUnlessControllerPays { .. }
            | StaticOperation::AttacksAlone
            | StaticOperation::CantAttackUnlessOtherCreaturesAttack { .. }
            | StaticOperation::CantBlockUnlessOtherCreaturesBlock { .. }
            | StaticOperation::BlockableOnlyByPermanentTypesOrColor { .. }
            | StaticOperation::CantBeBlockedByBlockerPowerAtLeast { .. }
            | StaticOperation::AttacksAttachedControllerEachCombatIfAble
    )
}

pub(super) fn needs_selected_permanent_renderer(operations: &[StaticOperation]) -> bool {
    operations.iter().any(is_selected_permanent_operation)
        || (operations.len() > 1
            && operations
                .iter()
                .any(|operation| matches!(operation, StaticOperation::RemoveAllAbilities { .. }))
            && operations.iter().any(|operation| {
                matches!(
                    operation,
                    StaticOperation::SetConstantBasePowerToughness { .. }
                )
            }))
        || (operations.len() > 1
            && operations.iter().any(|operation| {
                matches!(
                    operation,
                    StaticOperation::CantBeTargetedByPermanentTypes { .. }
                )
            }))
        || (operations.len() > 1
            && operations.iter().any(|operation| {
                matches!(
                    operation,
                    StaticOperation::RemoveSelectedKeyword(_)
                        | StaticOperation::RemoveCapturedKeywordFromTarget { .. }
                )
            })
            && operations.iter().any(|operation| {
                matches!(
                    operation,
                    StaticOperation::ModifyPowerToughness { keyword: None, .. }
                )
            }))
}

pub(super) fn render_selected_permanent_effects(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    selector: Option<&StaticSelectorDefinition>,
    operations: &[StaticOperation],
    ability: &crate::AbilityDefinition,
    condition: Option<&crate::PermanentSetCondition>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let selector = selector.ok_or(RulesTextErrorKind::InvalidProgramShape(
        "selected permanent effects selector",
    ))?;
    if catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|mechanic| {
            mechanic.external_id == "continuous.descend_additional_blocker_limit"
        })
    {
        let [
            StaticOperation::ModifyPowerToughness {
                power,
                toughness,
                keyword: None,
            },
            StaticOperation::CantBeBlockedByMoreThanOne,
        ] = operations
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "descend blocker limit group",
            ));
        };
        if selector.object_relation != StaticObjectRelation::Source {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "descend blocker limit source",
            ));
        }
        let condition = condition.ok_or(RulesTextErrorKind::InvalidProgramShape(
            "descend blocker limit condition",
        ))?;
        let mut output = TokenBuilder::default();
        output.extend(super::descend_render::ability_word(Some(condition))?);
        output.text("As long as ");
        output.extend(super::permanent_condition_render::render_for_source(
            catalog, face, condition,
        )?);
        output.text(", ");
        output.extend(super::fragments::source_subject(
            catalog, face, ability, false,
        ));
        output.text(" gets an additional ");
        append_power_toughness_modifier(
            &mut output,
            crate::NumberExpr::Constant(*power),
            crate::NumberExpr::Constant(*toughness),
        );
        output.text(" and can't be blocked by more than one creature.");
        return Ok(output.finish());
    }
    if let Some(rendered) =
        conditional_keyword_render::render(catalog, face, selector, operations, ability, condition)?
    {
        return Ok(rendered);
    }
    render_unconditional(catalog, face, selector, operations, ability)
}

fn render_unconditional(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
    ability: &crate::AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(rendered) = attached_attack_render::render(catalog, selector, operations)? {
        return Ok(rendered);
    }
    if let Some(rendered) = attached_combat_damage_render::render(catalog, selector, operations)? {
        return Ok(rendered);
    }
    if let Some(rendered) = attached_lock_render::render(catalog, selector, operations)? {
        return Ok(rendered);
    }
    if let Some(rendered) = attack_requirement_render::render(catalog, selector, operations) {
        return Ok(rendered);
    }
    if let Some(rendered) = subtype_condition_render::render(catalog, selector, operations) {
        return Ok(rendered);
    }
    if let Some(rendered) = canonical_buff::render(catalog, selector, operations) {
        return Ok(rendered);
    }
    if let Some(rendered) = render_base_power_toughness(catalog, selector, operations)? {
        return Ok(rendered);
    }
    if let Some(rendered) = override_render::render(catalog, selector, operations, ability) {
        return Ok(rendered);
    }
    if let Some(rendered) = characteristic_render::render(catalog, face, selector, operations) {
        return Ok(rendered);
    }
    if let Some(rendered) = land_effects_render::render(catalog, selector, operations)? {
        return Ok(rendered);
    }
    if let [StaticOperation::ManaMultiplier(factor)] = operations {
        let what = if selector.supertype.is_some() {
            "basic land"
        } else {
            "permanent"
        };
        return Ok(vec![RulesTextToken::Text(format!(
            "If a {what} is tapped for mana, it produces {factor} times as much of that mana instead."
        ))]);
    }
    if let Some(rendered) = render_land_mana_production(catalog, selector, operations)? {
        return Ok(rendered);
    }
    if let Some(rendered) = restriction_render::render(catalog, face, selector, operations)? {
        return Ok(rendered);
    }
    if let Some(rendered) = participation_render::render(catalog, face, selector, operations) {
        return Ok(rendered);
    }
    let keywords = operations
        .iter()
        .filter_map(|operation| match operation {
            StaticOperation::GrantSelectedKeyword(keyword) => Some(*keyword),
            _ => None,
        })
        .collect::<Vec<_>>();
    let modifier = operations.iter().find_map(|operation| match operation {
        StaticOperation::ModifyPowerToughness {
            power,
            toughness,
            keyword: None,
        } => Some((*power, *toughness)),
        _ => None,
    });
    let removed_keywords =
        keyword_loss_render::decode_removed_keywords(catalog, ability, operations)?;
    let attacks_each_combat = operations.contains(&StaticOperation::AttacksEachCombatIfAble);
    let attack_alone = operations.contains(&StaticOperation::AttacksAlone);
    let aura = operations.iter().find_map(|operation| match operation {
        StaticOperation::AuraAttachmentRestriction {
            source_attachment_exempt,
            preserve_existing,
        } => Some((*source_attachment_exempt, *preserve_existing)),
        _ => None,
    });
    let restricts_control =
        operations.contains(&StaticOperation::ControllerChangeToOtherPlayerRestriction);
    let targeting = operations.iter().find_map(|operation| match operation {
        StaticOperation::CantBeTargetedByPermanentTypes {
            origin,
            permanent_types,
        } => Some((*origin, permanent_types.as_slice())),
        _ => None,
    });
    let attached = AttachedSelectedEffects {
        keywords: &keywords,
        removed_keywords: &removed_keywords,
        modifier,
        attack_alone,
        attacks_each_combat,
        aura,
        restricts_control,
        targeting,
    };
    if let Some(rendered) =
        render_attached_characteristics(catalog, selector, operations.len(), &attached)?
    {
        return Ok(rendered);
    }
    if let Some(rendered) = render_selected_restriction(catalog, selector, operations) {
        return Ok(rendered);
    }
    if let Some(rendered) = render_controller_creatures_menace(catalog, selector, operations)? {
        return Ok(rendered);
    }
    render_keyword_and_aura_effects(catalog, face, selector, operations.len(), &attached)
}

fn render_keyword_and_aura_effects(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    selector: &StaticSelectorDefinition,
    operation_count: usize,
    effects: &AttachedSelectedEffects<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let AttachedSelectedEffects {
        keywords,
        removed_keywords,
        aura,
        restricts_control,
        ..
    } = *effects;
    if operation_count
        != keywords.len()
            + removed_keywords.len()
            + usize::from(aura.is_some())
            + usize::from(restricts_control)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unique selected permanent effects",
        ));
    }

    let mut output = TokenBuilder::default();
    if let Some(source_tapped) = selector.source_tapped {
        output.text("As long as ");
        output.extend(object_subject(catalog, face, false));
        output.text(if source_tapped {
            " is tapped, "
        } else {
            " is untapped, "
        });
    }
    let is_global_selector = selector.object_relation == StaticObjectRelation::Any
        && selector.controller == crate::StaticControllerScope::Any
        && selector.excluded_permanent_types.is_empty()
        && selector.color.is_none()
        && selector.tapped.is_none()
        && selector.source_tapped.is_none()
        && !selector.attacking;
    let (subject, singular) = if selector.object_relation == StaticObjectRelation::Source
        && selector.permanent_types.is_empty()
        && selector.excluded_permanent_types.is_empty()
        && selector.subtypes.is_empty()
        && selector.color.is_none()
        && selector.tapped.is_none()
        && !selector.attacking
    {
        (
            object_subject(catalog, face, selector.source_tapped.is_none()),
            true,
        )
    } else {
        static_subject(
            catalog,
            Some(selector),
            selector.source_tapped.is_none() && !is_global_selector,
        )?
    };
    if is_global_selector && !singular {
        output.text("All ");
    }
    output.extend(subject);

    if selector.object_relation == StaticObjectRelation::AttachedToSource {
        if (keywords.is_empty() && removed_keywords.is_empty()) || restricts_control {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attached selected keyword",
            ));
        }
        if !keywords.is_empty() {
            output.text(" has ");
            append_keywords(&mut output, catalog, keywords)?;
        }
        if !removed_keywords.is_empty() {
            output.text(if keywords.is_empty() {
                " loses "
            } else {
                " and loses "
            });
            append_keywords(&mut output, catalog, removed_keywords)?;
        }
        if aura.is_some() {
            let Some((true, false)) = aura else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "attached Aura restriction",
                ));
            };
            output.text(" and can't be enchanted by other Auras");
        }
        output.text(".");
        return Ok(output.finish());
    }

    if aura.is_some() {
        output.text(" can't be enchanted");
    }
    if !keywords.is_empty() {
        if aura.is_some() {
            output.text(if singular {
                ", it has "
            } else {
                ", they have "
            });
        } else {
            output.text(if singular { " has " } else { " have " });
        }
        append_keywords(&mut output, catalog, keywords)?;
    }
    if !removed_keywords.is_empty() {
        output.text(if aura.is_some() || !keywords.is_empty() {
            if singular {
                ", and loses "
            } else {
                ", and lose "
            }
        } else if singular {
            " loses "
        } else {
            " lose "
        });
        append_keywords(&mut output, catalog, removed_keywords)?;
    }
    if restricts_control {
        if aura.is_some() || !keywords.is_empty() || !removed_keywords.is_empty() {
            output.text(", and ");
        } else {
            output.text(" and ");
        }
        output.text(if singular {
            "other players can't gain control of it"
        } else {
            "other players can't gain control of them"
        });
    }
    output.text(".");
    if let Some((_, true)) = aura {
        output.text(" This effect doesn't remove Auras already attached to those ");
        append_selector_noun(catalog, &mut output, selector, true, false)?;
        output.text(".");
    }
    Ok(output.finish())
}

pub(super) fn render_attached_land(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    operations: &[StaticOperation],
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let Some(selector) = selector else {
        return Ok(None);
    };
    attached_land_render::render(catalog, selector, operations)
}

fn render_controller_creatures_menace(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if !exact_creature_selector(
        catalog,
        selector,
        crate::StaticControllerScope::SourceController,
        StaticObjectRelation::Any,
    ) || operations
        != [StaticOperation::GrantSelectedKeyword(
            GrantedKeyword::Menace,
        )]
    {
        return Ok(None);
    }
    let mut output = TokenBuilder::default();
    output.text("Creatures you control have ");
    output.token(selected_keyword(catalog, GrantedKeyword::Menace)?);
    output.text(". (They can't be blocked except by two or more creatures.)");
    Ok(Some(output.finish()))
}

fn render_selected_restriction(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<Vec<RulesTextToken>> {
    let (controller, relation, text) = match operations {
        [StaticOperation::CantAttackIfAttackedDuringControllersLastTurn] => (
            crate::StaticControllerScope::Any,
            StaticObjectRelation::Any,
            "Creatures that attacked during their controller's last turn can't attack.",
        ),
        [StaticOperation::CantAttack] => (
            crate::StaticControllerScope::SourceController,
            StaticObjectRelation::Any,
            "Creatures you control can't attack.",
        ),
        [StaticOperation::CantCastSpellsWithPermanentType(crate::PermanentType::Creature)] => (
            crate::StaticControllerScope::Any,
            StaticObjectRelation::AttachedToSource,
            "Enchanted creature's controller can't cast creature spells.",
        ),
        [
            StaticOperation::BlockableOnlyByPermanentTypesOrColor {
                permanent_types,
                color,
            },
        ] if permanent_types.as_slice() == [PermanentType::Artifact, PermanentType::Creature]
            && *color == ManaColor::White =>
        {
            (
                crate::StaticControllerScope::Any,
                StaticObjectRelation::AttachedToSource,
                "Enchanted creature can't be blocked except by artifact creatures and/or white creatures.",
            )
        }
        _ => return None,
    };
    exact_creature_selector(catalog, selector, controller, relation)
        .then(|| vec![RulesTextToken::Text(text.to_owned())])
}

fn render_land_mana_production(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let [StaticOperation::LandManaProduction(kind)] = operations else {
        return Ok(None);
    };
    if selector.permanent_types.as_slice()
        != catalog.registries.card_types.id_for("Land").as_slice()
        || !selector.excluded_permanent_types.is_empty()
        || !selector.subtypes.is_empty()
        || selector.color.is_some()
        || selector.controller != crate::StaticControllerScope::Any
        || selector.tapped.is_some()
        || selector.source_tapped.is_some()
        || selector.attacking
        || selector.object_relation != StaticObjectRelation::Any
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "global land mana production selector",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("If a land is tapped for mana, it produces ");
    if *kind == ManaKind::Colorless {
        output.text("colorless mana");
    } else {
        output.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(*kind)));
    }
    output.text(" instead of any other type.");
    Ok(Some(output.finish()))
}

struct AttachedSelectedEffects<'a> {
    keywords: &'a [GrantedKeyword],
    removed_keywords: &'a [GrantedKeyword],
    modifier: Option<(i64, i64)>,
    attack_alone: bool,
    attacks_each_combat: bool,
    aura: Option<(bool, bool)>,
    restricts_control: bool,
    targeting: Option<(crate::StaticTargetingOrigin, &'a [crate::PermanentType])>,
}

fn render_attached_characteristics(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operation_count: usize,
    effects: &AttachedSelectedEffects<'_>,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if selector.object_relation != StaticObjectRelation::AttachedToSource
        || (effects.modifier.is_none()
            && effects.removed_keywords.is_empty()
            && !effects.attack_alone
            && !effects.attacks_each_combat
            && effects.targeting.is_none())
    {
        return Ok(None);
    }
    if effects.aura.is_some()
        || effects.restricts_control
        || effects.targeting.is_some_and(|(origin, permanent_types)| {
            origin != crate::StaticTargetingOrigin::Spell || !permanent_types.is_empty()
        })
        || operation_count
            != usize::from(effects.modifier.is_some())
                + effects.keywords.len()
                + effects.removed_keywords.len()
                + usize::from(effects.attack_alone)
                + usize::from(effects.attacks_each_combat)
                + usize::from(effects.targeting.is_some())
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached selected characteristics",
        ));
    }
    let (subject, _) = static_subject(catalog, Some(selector), true)?;
    let mut output = TokenBuilder::default();
    output.extend(subject);
    if let Some((power, toughness)) = effects.modifier {
        output.text(" gets ");
        append_power_toughness_modifier(
            &mut output,
            crate::NumberExpr::Constant(power),
            crate::NumberExpr::Constant(toughness),
        );
    }
    if !effects.keywords.is_empty() {
        output.text(if effects.modifier.is_some() {
            " and has "
        } else {
            " has "
        });
        append_keywords(&mut output, catalog, effects.keywords)?;
    }
    if !effects.removed_keywords.is_empty() {
        output.text(
            if effects.modifier.is_some()
                || !effects.keywords.is_empty()
                || effects.attack_alone
                || effects.attacks_each_combat
                || effects.targeting.is_some()
            {
                " and loses "
            } else {
                " loses "
            },
        );
        append_keywords(&mut output, catalog, effects.removed_keywords)?;
    }
    if effects.attack_alone {
        output.text(
            if effects.modifier.is_some() || !effects.keywords.is_empty() {
                " and can only attack alone"
            } else {
                " can only attack alone"
            },
        );
    }
    if effects.attacks_each_combat {
        output.text(
            if effects.modifier.is_some()
                || !effects.keywords.is_empty()
                || effects.attack_alone
                || !effects.removed_keywords.is_empty()
            {
                " and attacks each combat if able"
            } else {
                " attacks each combat if able"
            },
        );
    }
    if effects.targeting.is_some() {
        output.text(
            if effects.modifier.is_some()
                || !effects.keywords.is_empty()
                || effects.attack_alone
                || effects.attacks_each_combat
            {
                " and can't be the target of spells"
            } else {
                " can't be the target of spells"
            },
        );
    }
    output.text(".");
    Ok(Some(output.finish()))
}

pub(in crate::rules_text) fn exact_creature_selector(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    controller: crate::StaticControllerScope,
    relation: StaticObjectRelation,
) -> bool {
    catalog
        .registries
        .card_types
        .id_for("Creature")
        .is_some_and(|creature| selector.permanent_types == [creature])
        && selector.excluded_permanent_types.is_empty()
        && selector.subtypes.is_empty()
        && selector.color.is_none()
        && selector.controller == controller
        && selector.tapped.is_none()
        && selector.source_tapped.is_none()
        && !selector.attacking
        && !selector.blocking
        && selector.supertype.is_none()
        && selector.object_filter.is_none()
        && selector.predicate.is_none()
        && !selector.color_negated
        && selector.object_relation == relation
}

fn selected_keyword(
    catalog: &DefinitionCatalog,
    keyword: GrantedKeyword,
) -> Result<RulesTextToken, RulesTextErrorKind> {
    catalog
        .registries
        .keywords
        .id_for(keyword.oracle_name())
        .map(|keyword| RulesTextToken::Keyword(keyword, TermCase::Lowercase))
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::Keyword,
        ))
}

pub(super) fn append_keywords(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    keywords: &[GrantedKeyword],
) -> Result<(), RulesTextErrorKind> {
    for (index, keyword) in keywords.iter().copied().enumerate() {
        if index != 0 {
            output.text(if index + 1 == keywords.len() && keywords.len() > 2 {
                ", and "
            } else if index + 1 == keywords.len() {
                " and "
            } else {
                ", "
            });
        }
        output.token(selected_keyword(catalog, keyword)?);
    }
    Ok(())
}

/// "If a player would draw a card, they reveal it instead. Then any other
/// player may pay N life. ..." with its typed life cost.
pub(super) fn render_revealed_draw_denial(life: i64) -> Vec<RulesTextToken> {
    let mut output = super::fragments::TokenBuilder::default();
    output.text(
        "If a player would draw a card, they reveal it instead. Then any other player may pay ",
    );
    output.token(RulesTextToken::Number(super::token::NumberToken {
        expression: crate::NumberExpr::Constant(life),
        style: super::token::NumberStyle::Digits,
    }));
    output.text(" life. If a player does, put that card into its owner's graveyard. Otherwise, that player draws a card.");
    output.finish()
}

pub(super) fn render_attack_land_sacrifice(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let color = selector.and_then(|selector| selector.color).ok_or(
        RulesTextErrorKind::InvalidProgramShape("colored attack-cost selector"),
    )?;
    let (subject, singular) = static_subject(catalog, selector, true)?;
    if singular {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "colored attack-cost subject",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output
        .text(" can't attack unless their controller sacrifices a land of their choice for each ");
    output.token(RulesTextToken::Color(color, TermCase::Lowercase));
    output.text(" creature they control that's attacking.");
    Ok(output.finish())
}

fn render_base_power_toughness(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let [StaticOperation::SetConstantBasePowerToughness { power, toughness }] = operations else {
        return Ok(None);
    };
    let mut output = TokenBuilder::default();
    output.extend(static_subject(catalog, Some(selector), true)?.0);
    output.text(format!(
        " has base power and toughness {power}/{toughness}."
    ));
    Ok(Some(output.finish()))
}
