#[path = "static_aura_death_replacement_render.rs"]
mod aura_death_replacement;
use super::fragments::{TokenBuilder, append_power_toughness_modifier, object_subject};
#[path = "static_attached_basic_land_condition_render.rs"]
mod attached_basic_land_condition;
use attached_basic_land_condition::{
    attached_basic_land_condition_subject, render_optional_source_untap,
};

use crate::{
    AbilityDefinition, AbilitySource, BasicLandType, DefinitionCatalog, GrantedKeyword,
    PermanentType, SourceTapCondition, StaticContribution, StaticControllerScope,
    StaticObjectRelation, StaticOperation, StaticRestriction, StaticSelectorDefinition,
    StaticTargetingOrigin, decode_entry_characteristics, decode_static_cost_modifier,
    decode_static_land_play_permission, decode_static_mana_permission, decode_static_restriction,
};

use super::static_selected_render::damage_selector_error;
#[path = "static_attached_graveyard_count_render.rs"]
mod attached_graveyard_count;
#[path = "static_count_scaled_render.rs"]
mod count_scaled;
#[path = "static_entry_values_render.rs"]
mod entry_values;
use entry_values::render_entry_values;
#[path = "static_render_attached_granted_characteristics.rs"]
mod attached_granted_characteristics;
#[path = "static_damage_render.rs"]
mod damage;
#[path = "static_flagbearer_rule_render.rs"]
mod flagbearer_rule;
#[cfg(test)]
pub(super) use damage::assert_unrestricted_attached_object_prevention_renders_both_directions;
#[path = "static_player_rule_render.rs"]
mod player_rule;
#[path = "static_transformation_render.rs"]
pub(super) mod transformation;
use super::static_characteristic_render::{
    render_characteristic_contributions, render_characteristic_operation,
};
use super::static_selected_render::{
    needs_selected_permanent_renderer, render_attached_aura, render_attack_land_sacrifice,
    render_selected_permanent_effects,
};
use super::static_wall_render::{
    render_blockable_only_by_walls, render_blocker_power_restriction,
    render_opponents_types_enter_tapped,
};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};
#[path = "static_attached_chosen_color_render.rs"]
mod attached_chosen_color;
#[path = "static_attached_enchantment_damage_render.rs"]
mod attached_enchantment_damage;
#[path = "static_attached_grant_render.rs"]
mod attached_grant;
#[path = "static_attached_untap_render.rs"]
pub(super) mod attached_untap;
#[path = "static_attached_ward_render.rs"]
mod attached_ward;
#[path = "static_basic_land_render.rs"]
mod basic_land;
#[path = "static_color_evasion_render.rs"]
mod color_evasion;
#[path = "static_control_render.rs"]
mod control;
#[path = "static_owner_bound_evasion_render.rs"]
mod owner_bound_evasion;
#[path = "static_protection_multicolored_render.rs"]
mod protection_multicolored;
use basic_land::render_nonbasic;
mod attack_history;
#[path = "static_banding_render.rs"]
mod banding;
#[path = "static_render_conditional_keyword_pair.rs"]
pub(super) mod conditional_keyword_pair;
#[path = "static_entry_counter_render.rs"]
mod entry_counter;
#[path = "static_entry_exile_render.rs"]
mod entry_exile;
#[path = "static_entry_tapped_render.rs"]
mod entry_tapped;
#[path = "static_equip_render.rs"]
mod equip;
#[path = "static_graveyard_ability_render.rs"]
mod graveyard_ability;
mod graveyard_exile;
#[path = "static_render_ice.rs"]
mod ice;
#[path = "static_living_metal_render.rs"]
mod living_metal;
#[path = "static_render_modifier_prefix.rs"]
pub(super) mod modifier_prefix;
#[path = "static_render_modifier_subtype.rs"]
mod modifier_subtype;
#[path = "static_opponent_counter_render.rs"]
mod opponent_counter;
#[path = "static_split_second_render.rs"]
mod split_second;
#[path = "static_targeted_cost_render.rs"]
mod targeted_cost;
pub(super) use equip::render_static_operation;

fn render_static_operation_inner(
    renderer: &super::render::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(rendered) = attached_enchantment_damage::render(catalog, face, ability) {
        return rendered;
    }
    if catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|mechanic| {
            mechanic.external_id == "continuous.attached_granted_characteristics"
        })
    {
        return attached_granted_characteristics::render(renderer, catalog, face, ability);
    }
    if catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|mechanic| mechanic.external_id == "continuous.living_metal")
    {
        return living_metal::render(catalog, ability);
    }
    if catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|mechanic| mechanic.external_id == "continuous.corrupted")
    {
        return super::corrupted_render::static_bonus(catalog, face, ability);
    }
    if catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|mechanic| {
            matches!(
                mechanic.external_id.as_str(),
                "continuous.lieutenant" | "continuous.commander_control"
            )
        })
    {
        return super::lieutenant_render::static_bonus(renderer, catalog, face, ability);
    }
    render_ordinary_static(renderer, catalog, face, ability)
}

pub(super) fn type_and_base_contribution(
    contribution: Option<&StaticContribution>,
) -> Result<&StaticContribution, RulesTextErrorKind> {
    let contribution = contribution.ok_or(RulesTextErrorKind::InvalidProgramShape(
        "type and base contribution",
    ))?;
    if contribution.layer.is_some()
        || contribution.value.is_some()
        || contribution.condition.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "type and base contribution metadata",
        ));
    }
    Ok(contribution)
}

pub(super) fn render_ordinary_static(
    renderer: &super::render::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(rendered) =
        super::attached_conditional_keyword_render::render(catalog, &[ability.id])
    {
        return rendered;
    }
    if let Some(rendered) = conditional_keyword_pair::render(renderer, catalog, face, ability)? {
        return Ok(rendered);
    }
    if let Some(tokens) = super::static_attached_type_animation_render::render(catalog, ability) {
        return Ok(tokens);
    }
    if let Some(tokens) = render_characteristic_contributions(catalog, face, ability)? {
        return Ok(tokens);
    }
    let contribution = ice::single_static_contribution(ability)?;
    let program = ice::static_program(catalog, ability, contribution)?;
    if let Some(threshold) = crate::decode_teamwork(program) {
        return Ok(vec![RulesTextToken::Text(format!("Teamwork {threshold}"))]);
    }
    if let Some(keyword) = crate::static_program::decode_static_global_keyword_removal(program) {
        if let Some(contribution) = contribution {
            let (mut tokens, singular) =
                static_subject(catalog, Some(&contribution.selector), true)?;
            tokens.push(RulesTextToken::Text(
                if singular { " loses " } else { " lose " }.to_owned(),
            ));
            let keyword = catalog
                .registries
                .keywords
                .id_for(keyword.oracle_name())
                .ok_or(RulesTextErrorKind::InvalidProgramShape("keyword removal"))?;
            tokens.push(RulesTextToken::Keyword(keyword, TermCase::Lowercase));
            tokens.push(RulesTextToken::Text(".".to_owned()));
            return Ok(tokens);
        }
        return render_global_keyword_removal(catalog, keyword);
    }
    let operations = ice::static_operations(program)?;
    // Keep this composition together and reject contribution metadata that
    // the plain unconditional sentence cannot express.
    if operations.iter().any(|operation| {
        matches!(
            operation,
            StaticOperation::ChangeSelectedCardTypes {
                type_change: crate::CardTypeChangeMode::ClearCreatureSubtypes,
                ..
            }
        ) || (contribution.is_some_and(|value| value.selector.predicate.is_some())
            && matches!(operation, StaticOperation::ChangeSelectedCardTypes { .. }))
    }) && operations.iter().any(|operation| {
        matches!(
            operation,
            StaticOperation::SetConstantBasePowerToughness { .. }
        )
    }) {
        let contribution = type_and_base_contribution(contribution)?;
        return render_selected_permanent_effects(
            catalog,
            face,
            Some(&contribution.selector),
            &operations,
            ability,
            contribution.condition.as_ref(),
        );
    }
    if let Some(rendered) = owner_bound_evasion::render_combined(catalog, contribution, &operations)
    {
        return rendered;
    }
    if let Some(rendered) = transformation::render(
        renderer,
        catalog,
        ability,
        contribution.map(|value| &value.selector),
        &operations,
    ) {
        return rendered;
    }
    if let Some(rendered) =
        attached_ward::render(catalog, face, ability, contribution, &operations)?
    {
        return Ok(rendered);
    }
    if let Some(rendered) =
        attached_grant::render(renderer, catalog, face, ability, contribution, &operations)?
    {
        return Ok(rendered);
    }
    if let Some(contribution) = contribution.filter(|value| {
        value.selector.object_relation == crate::StaticObjectRelation::AttachedToSource
    }) && let Some(rendered) =
        render_attached_aura(catalog, &contribution.selector, &operations)?
    {
        return Ok(rendered);
    }
    if operations == [StaticOperation::GrantActivatedAbilitiesFromCraftedExile] {
        let mut output = TokenBuilder::default();
        output.extend(object_subject(catalog, face, true));
        output.text(" has each activated ability of the exiled cards used to craft it. You may activate each of those abilities only once each turn.");
        return Ok(output.finish());
    }
    if operations == [StaticOperation::GrantActivatedAbilitiesFromLinkedExile] {
        return Ok(super::imprint_render::abilities(catalog, face));
    }
    if needs_selected_permanent_renderer(&operations) {
        if let Some(rendered) = super::static_selected_render::render_attached_land(
            catalog,
            contribution.map(|value| &value.selector),
            &operations,
        )? {
            return Ok(rendered);
        }
        return render_selected_permanent_effects(
            catalog,
            face,
            contribution.map(|value| &value.selector),
            &operations,
            ability,
            contribution.and_then(|value| value.condition.as_ref()),
        );
    }
    if let Some(rendered) = ice::render_basic_land_mana_replacements(&operations)? {
        return Ok(rendered);
    }
    let [operation] = operations.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one non-composed static operation",
        ));
    };
    if let StaticOperation::Bloodthirst { amount } = operation {
        let value = amount.map_or_else(|| "X".to_owned(), |amount| amount.to_string());
        return Ok(vec![RulesTextToken::Text(format!("Bloodthirst {value}"))]);
    }
    if let StaticOperation::Tribute { amount } = operation {
        return Ok(vec![RulesTextToken::Text(format!("Tribute {amount}"))]);
    }
    if let StaticOperation::Riot = operation {
        return Ok(vec![RulesTextToken::Text("Riot".to_owned())]);
    }
    if let StaticOperation::Amplify { multiplier } = operation {
        return Ok(vec![RulesTextToken::Text(format!("Amplify {multiplier}"))]);
    }
    if let StaticOperation::Devour {
        multiplier,
        quality,
    } = operation
    {
        let named = match quality {
            crate::DevourQuality::Creature => "",
            crate::DevourQuality::Artifact => " artifact",
            crate::DevourQuality::Land => " land",
            crate::DevourQuality::Food => " Food",
            crate::DevourQuality::CreatureOrPlaneswalker => " creature or planeswalker",
            crate::DevourQuality::Permanent => " permanent",
            crate::DevourQuality::UntappedForest => " untapped Forest",
        };
        return Ok(vec![RulesTextToken::Text(format!(
            "Devour{named} {multiplier}"
        ))]);
    }
    if let StaticOperation::EntersExilingCards { cards, one } = operation {
        let number = match (cards, one) {
            (crate::EntryExiledCards::Creature, true) => "a creature card",
            (crate::EntryExiledCards::Creature, false) => "any number of creature cards",
            (crate::EntryExiledCards::InstantOrSorcery, true) => "an instant or sorcery card",
            (crate::EntryExiledCards::InstantOrSorcery, false) => {
                "any number of instant or sorcery cards"
            }
        };
        return Ok(vec![RulesTextToken::Text(format!(
            "As this permanent enters, exile {number} from your graveyard."
        ))]);
    }
    if let StaticOperation::EntersReading { producer, reader } = operation {
        return Ok(vec![RulesTextToken::Text(entry_reading(
            *producer, *reader,
        ))]);
    }
    if let StaticOperation::Toxic { amount } = operation {
        return Ok(vec![RulesTextToken::Text(format!("Toxic {amount}"))]);
    }
    let operation = operation.clone();
    render_static_operation_kind(
        renderer,
        catalog,
        face,
        ability,
        contribution,
        program,
        operation,
    )
}

pub(super) fn render_global_keyword_removal_until_end_of_turn(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != crate::AbilityKind::Spell
        || ability.activation.is_some()
        || !ability.additional_costs.is_empty()
        || !ability.targets.is_empty()
        || !ability.static_contributions.is_empty()
        || ability.programs.continuous.len() != 1
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "global keyword-removal spell",
        ));
    }
    let program = ability
        .primary_program()
        .and_then(|program| catalog.program(program))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "global keyword-removal resolution",
        ))?;
    let keyword = global_keyword_removal_keyword(program)?;
    render_global_keyword_removal_with_duration(catalog, keyword, true)
}

fn render_static_operation_kind(
    renderer: &super::render::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    contribution: Option<&StaticContribution>,
    program: &vizier_rules::Program,
    operation: StaticOperation,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    match operation {
        StaticOperation::InitializeDayAsEnters => Ok(vec![RulesTextToken::Text(
            "If it's neither day nor night, it becomes day as this creature enters.".to_owned(),
        )]),
        StaticOperation::EntersPrepared => Ok(render_source_rule(catalog, face, " enters prepared.")),
        StaticOperation::EntersTapped if ability.programs.condition.is_some() => Err(
            RulesTextErrorKind::InvalidProgramShape("conditional entry tap"),
        ),
        StaticOperation::EntersTapped => Ok(entry_tapped::render(catalog, face)),
        StaticOperation::EntersTappedUnlessAnyPlayerLifeAtMost { threshold } => Ok(
            render_source_rule(catalog, face, &format!(" enters tapped unless a player has {threshold} or less life.")),
        ),
        StaticOperation::EntersTappedUnlessOpponentsAtLeast { minimum } => {
            let mut output = TokenBuilder::default();
            output.extend(object_subject(catalog, face, true));
            output.text(" enters tapped unless you have ");
            output.token(number(i64::from(minimum), NumberStyle::Word));
            output.text(" or more opponents.");
            Ok(output.finish())
        }
        StaticOperation::EntersTappedUnlessControlledPermanentThreshold(threshold) => {
            Ok(entry_tapped::render_permanent_threshold(catalog, face, threshold))
        }
        StaticOperation::EntersChooseValues { choices } => {
            render_entry_values(catalog, face, &choices)
        }
        StaticOperation::EntersByProgram(steps) => Ok(entry_tapped::render_program(&steps)),
        StaticOperation::EntersChooseCharacteristics => render_entry_characteristics(catalog, face, program),
        StaticOperation::EntersChooseCounters(choice) => {
            let kinds = choice
                .offered()
                .map(super::token::counter_text)
                .collect::<Vec<_>>()
                .join(" or ");
            let number = if choice.count == 1 { "a" } else { "two different" };
            Ok(vec![RulesTextToken::Text(format!(
                "This creature enters with your choice of {number} {kinds} counter."
            ))])
        }
        StaticOperation::EntersChooseStoredInteger {
            minimum, maximum, ..
        } => Ok(vec![RulesTextToken::Text(format!(
            "As this creature enters, choose a number between {minimum} and {maximum}."
        ))]),
        StaticOperation::EntersPayLifeAndStore { maximum: None, .. } => {
            Ok(vec![RulesTextToken::Text(
                "As this creature enters, pay any amount of life.".to_owned(),
            )])
        }
        StaticOperation::EntersPayLifeAndStore { .. } => Ok(vec![RulesTextToken::Text(
            "As this creature enters, pay any amount of life. The amount you pay can't be more than the total number of white nontoken permanents your opponents control plus the total number of white cards in their graveyards."
                .to_owned(),
        )]),
        StaticOperation::EntersWithCounters { .. }
        | StaticOperation::EntersWithCountersByCount { .. }
        | StaticOperation::EntersWithVariableCounters { .. }
            if ability.programs.condition.is_some() =>
        {
            Err(RulesTextErrorKind::InvalidProgramShape(
                "conditional entry counters",
            ))
        }
        entry @ (StaticOperation::EntersWithCounters { .. }
        | StaticOperation::EntersWithCountersByCount { .. }
        | StaticOperation::EntersWithVariableCounters { .. }) => {
            entry_counter::render(catalog, face, &entry)
        }
        StaticOperation::EntersExilesCreatureCardsWithVariableCounters { counters } => {
            entry_exile::render(&counters)
        }
        StaticOperation::CantAttackUnlessControllerSacrificesBasicLands {
            count,
            basic_land_type,
        } => Ok(render_attack_basic_land_sacrifice(
            catalog,
            face,
            count,
            basic_land_type,
        )),
        StaticOperation::EntersAsCopy { .. } if ability.programs.condition.is_some() => Err(
            RulesTextErrorKind::InvalidProgramShape("conditional entry copy"),
        ),
        StaticOperation::EntersAsCopy { changes, .. }
            if changes != crate::EntryCopyChanges::default() =>
        {
            Err(RulesTextErrorKind::InvalidProgramShape("entry copy changes"))
        }
        StaticOperation::EntersAsCopy {
            pool,
            copy_colors,
            retain_companion_ability,
            changes: _,
        } => render_entry_copy(
            catalog,
            face,
            ability,
            &pool,
            copy_colors,
            retain_companion_ability,
        ),
        operation => render_post_entry_operation(renderer, catalog, face, ability, contribution, operation),
    }
}

include!("static_post_entry_operation_render.rs");

include!("static_ability_removal_render.rs");

fn render_color_targeting_restriction(
    catalog: &DefinitionCatalog,
    contribution: Option<&StaticContribution>,
    origin: StaticTargetingOrigin,
    color: crate::ManaColor,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    color_evasion::render_targeting_restriction(
        catalog,
        contribution.map(|value| &value.selector),
        origin,
        color,
    )
}
pub(super) fn render_global_keyword_removal(
    catalog: &DefinitionCatalog,
    keyword: GrantedKeyword,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_global_keyword_removal_with_duration(catalog, keyword, false)
}

fn render_global_keyword_removal_with_duration(
    catalog: &DefinitionCatalog,
    keyword: GrantedKeyword,
    until_end_of_turn: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let keyword = catalog
        .registries
        .keywords
        .id_for(keyword.oracle_name())
        .map(|id| RulesTextToken::Keyword(id, TermCase::Lowercase))
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::Keyword,
        ))?;
    let mut output = TokenBuilder::default();
    output.text("All creatures lose ");
    output.token(keyword);
    if until_end_of_turn {
        output.text(" until end of turn");
    }
    output.text(".");
    Ok(output.finish())
}

fn global_keyword_removal_keyword(
    program: &vizier_rules::Program,
) -> Result<GrantedKeyword, RulesTextErrorKind> {
    let Some(vizier_rules::Operation::ForEach { operations, .. }) = program
        .operations
        .iter()
        .find(|operation| matches!(operation, vizier_rules::Operation::ForEach { .. }))
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "global keyword-removal selection",
        ));
    };
    let [
        vizier_rules::Operation::AsTarget { out: target, .. },
        vizier_rules::Operation::ConstInt {
            out: keyword_register,
            value,
        },
        vizier_rules::Operation::Capture {
            capture_tag: 0,
            value: captured_target,
        },
        vizier_rules::Operation::Capture {
            capture_tag: 1,
            value: captured_keyword,
        },
        vizier_rules::Operation::ConstDuration {
            out: duration,
            value: vizier_rules::DurationKind::UntilEndOfTurn,
        },
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::CreateContinuousEffect,
            inputs,
            ..
        },
    ] = operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "global keyword-removal selected effect",
        ));
    };
    if captured_target != target
        || captured_keyword != keyword_register
        || inputs.len() != 2
        || inputs[1] != *duration
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "global keyword-removal selected effect operands",
        ));
    }
    GrantedKeyword::from_runtime_tag(*value).ok_or(RulesTextErrorKind::InvalidProgramShape(
        "global keyword-removal keyword",
    ))
}
pub(super) fn render_static_restriction(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    reminders: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program_id = ability
        .primary_program()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "static restriction program",
        ))?;
    let program = catalog
        .program(program_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered static restriction program",
        ))?;
    if crate::source_count_condition::decode_source_count_branch(program).is_some() {
        return super::spell_mastery_render::render(catalog, face, ability);
    }
    let restriction = decode_static_restriction(program).map_err(|_| {
        RulesTextErrorKind::InvalidProgramShape("registered typed static restriction")
    })?;
    render_restriction(catalog, face, ability, restriction, reminders)
}
pub(super) fn render_static_auxiliary(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .primary_program()
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered static auxiliary program",
        ))?;
    if let Some(tokens) = super::collect_evidence_render::alternative(program) {
        return Ok(tokens);
    }
    if let Some(condition) = crate::decode_companion(program) {
        return Ok(vec![RulesTextToken::Text(format!(
            "Companion — {}",
            condition.rules_text()
        ))]);
    }
    if crate::is_opening_battlefield_program(program) {
        return Ok(vec![RulesTextToken::Text(
            crate::OPENING_BATTLEFIELD_TEXT.to_owned(),
        )]);
    }
    if let Some(maximum) = vizier_rules::graveyard_cast_permission::decode(program) {
        return Ok(vec![RulesTextToken::Text(format!(
            "Once during each of your turns, you may cast a permanent spell with mana value {maximum} or less from your graveyard."
        ))]);
    }
    if let Some(permissions) = crate::decode_static_play_permissions(program) {
        let mut tokens = super::static_cost_filter_render::play_permissions(&permissions)?;
        if let Some(rider) = crate::decode_play_rider(program) {
            let gets = match rider {
                crate::PlayGift::Ability => " The spell or land gets another ability.".to_owned(),
                crate::PlayGift::KeywordThisTurn(keyword) => format!(
                    " The spell gains {} until end of turn.",
                    keyword.oracle_name().to_lowercase()
                ),
            };
            tokens.push(RulesTextToken::Text(gets));
        }
        if !ability.additional_costs.is_empty() {
            let mut added = super::fragments::TokenBuilder::default();
            added.text(" To cast a spell this way, also ");
            for (index, cost) in ability.additional_costs.iter().enumerate() {
                if index > 0 {
                    added.text(", ");
                }
                super::fragments::append_additional_cost(catalog, &mut added, cost)?;
            }
            added.text(".");
            tokens.extend(added.finish());
        }
        return Ok(tokens);
    }
    if let Ok(permission) = crate::decode_static_library_top_permission(program) {
        return Ok(vec![RulesTextToken::Text(permission.rules_text())]);
    }
    if let Some(rule) = crate::decode_static_look_rule(program) {
        return Ok(vec![RulesTextToken::Text(rule.rules_text().to_owned())]);
    }
    if let Ok(permission) = decode_static_land_play_permission(program) {
        let text = match permission {
            crate::StaticLandPlayPermission::FromGraveyard => {
                "You may play lands from your graveyard.".to_owned()
            }
            crate::StaticLandPlayPermission::Unlimited => {
                "You may play any number of lands on each of your turns.".to_owned()
            }
            crate::StaticLandPlayPermission::EachPlayerAdditional(1) => {
                "Each player may play an additional land on each of their turns.".to_owned()
            }
            crate::StaticLandPlayPermission::EachPlayerAdditional(additional) => format!(
                "Each player may play {} additional lands on each of their turns.",
                super::vocabulary::cardinal_word(i64::from(additional))
                    .map_or_else(|| additional.to_string(), str::to_owned),
            ),
            crate::StaticLandPlayPermission::Additional(1) => {
                "You may play an additional land on each of your turns.".to_owned()
            }
            crate::StaticLandPlayPermission::Additional(additional) => format!(
                "You may play {} additional lands on each of your turns.",
                super::vocabulary::cardinal_word(i64::from(additional))
                    .map_or_else(|| additional.to_string(), str::to_owned),
            ),
        };
        return Ok(vec![RulesTextToken::Text(text)]);
    }
    if let Ok(permission) = decode_static_mana_permission(program) {
        return Ok(super::static_cost_modifier_render::mana_permission(
            permission,
        ));
    }
    if let Some(quality) = crate::decode_affinity(program) {
        return Ok(super::affinity_render::render(&quality));
    }
    if let Ok(modifier) = decode_static_cost_modifier(program) {
        return render_cost_modifier(catalog, modifier);
    }
    if let Some((class, activations)) = crate::decode_keyword_cost_offer(program) {
        return Ok(super::spell_cost_offer_render::keyword(class, activations));
    }
    if let Some(offer) = crate::decode_spell_cost_offer(program) {
        return Ok(super::spell_cost_offer_render::render(offer));
    }
    Err(RulesTextErrorKind::InvalidProgramShape(
        "supported typed static auxiliary",
    ))
}
fn render_cost_modifier(
    catalog: &DefinitionCatalog,
    modifier: crate::StaticCostModifier<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    match modifier {
        crate::StaticCostModifier::MorphCostIncrease { generic } => {
            super::static_cost_modifier_render::render_morph_cost_increase(&mut output, generic);
        }
        crate::StaticCostModifier::Spell { color, generic } => {
            output.token(RulesTextToken::Color(color, TermCase::Capitalized));
            output.text(" spells cost ");
            output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
                generic,
            )));
            output.text(" more to cast.");
        }
        crate::StaticCostModifier::SpellColored {
            spell_color,
            color,
            amount,
        } => {
            return Ok(
                super::static_cost_modifier_render::spell_colored_cost_increase(
                    spell_color,
                    color,
                    amount,
                ),
            );
        }
        crate::StaticCostModifier::InstantSorcerySpellReduction { generic } => {
            return Ok(
                super::static_cost_modifier_render::instant_sorcery_spell_reduction(generic),
            );
        }
        crate::StaticCostModifier::FilteredSpellIncrease {
            payer,
            card_types,
            exclude,
            generic,
        } => {
            return Ok(super::static_cost_modifier_render::filtered_spell_increase(
                catalog, payer, card_types, exclude, generic,
            ));
        }
        crate::StaticCostModifier::FilteredSpellReduction {
            card_types,
            colors,
            generic,
        } => {
            return Ok(
                super::static_cost_modifier_render::filtered_spell_reduction(
                    catalog, card_types, colors, generic,
                ),
            );
        }
        crate::StaticCostModifier::SpellSubtypeReduction {
            first,
            second,
            generic,
        } => {
            for (index, name) in std::iter::once(first).chain(second).enumerate() {
                if index > 0 {
                    output.text(" and ");
                }
                let subtype = catalog.registries.subtypes.id_for(name).ok_or(
                    RulesTextErrorKind::InvalidProgramShape("spell reduction subtype"),
                )?;
                output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
            }
            output.text(" spells you cast cost ");
            output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
                generic,
            )));
            output.text(" less to cast.");
        }
        crate::StaticCostModifier::SpellReduction { generic } => {
            return Ok(super::static_cost_modifier_render::spell_reduction(generic));
        }
        crate::StaticCostModifier::SpellGraveyardNameReduction { .. }
        | crate::StaticCostModifier::SpellChosenColorReduction { .. } => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "cost modifier requires attributed display template",
            ));
        }
        crate::StaticCostModifier::FilteredSpellAdjustment {
            payer,
            predicate,
            words,
            bound: _,
            generic,
            colored,
            increase,
            count,
            life,
        } => {
            // Life that is an increase is an additional cost, not an offer.
            if let Some(life) = life.filter(|_| increase) {
                return super::static_cost_filter_render::additional_life_adjustment(
                    payer, predicate, words, life,
                );
            }
            let adjustment = super::static_cost_filter_render::filtered_spell_adjustment(
                payer,
                predicate,
                words,
                generic,
                colored,
                increase,
                count.is_some(),
            )?;
            let Some(life) = life else {
                return Ok(adjustment);
            };
            output.text("You may pay ");
            output.token(number(i64::from(life), NumberStyle::Digits));
            output.text(" life as you cast these spells. If you pay it: ");
            output.extend(adjustment);
        }
        crate::StaticCostModifier::SpellChosenCardTypeReduction { generic } => {
            return Ok(
                super::static_cost_modifier_render::spell_chosen_card_type_reduction(generic),
            );
        }
        crate::StaticCostModifier::SelfSpellReductionIfControlsSubtype { subtype, generic } => {
            let id = catalog.registries.subtypes.id_for(subtype).ok_or(
                RulesTextErrorKind::InvalidProgramShape("controlled permanent subtype"),
            )?;
            output.text("This spell costs ");
            output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
                generic,
            )));
            output.text(" less to cast if you control ");
            output.text(super::fragments::indefinite_article_for_text(subtype));
            output.token(RulesTextToken::Subtype(id, TermCase::Canonical));
            output.text(".");
        }
        crate::StaticCostModifier::SelfSpellReductionIfOpponentCounters { generic, condition } => {
            return super::corrupted_render::cost(generic, condition);
        }
        crate::StaticCostModifier::SelfSpellReductionByCount {
            generic,
            colored,
            flashback,
            ..
        } => {
            return Ok(
                super::static_cost_modifier_render::conditional_self_reduction(
                    generic,
                    colored,
                    if flashback {
                        " less to cast this way for each one it counts."
                    } else {
                        " less to cast for each one it counts."
                    },
                ),
            );
        }
        crate::StaticCostModifier::SelfSpellReductionIfBargained { generic } => {
            return Ok(super::bargain_render::cost_reduction(generic));
        }
        crate::StaticCostModifier::SelfSpellReductionIfControllerAttacked { generic } => {
            return Ok(super::raid_render::cost_reduction(generic));
        }
        crate::StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature { generic } => {
            return Ok(super::tapped_target_cost_render::cost_reduction(generic));
        }
        crate::StaticCostModifier::SelfSpellReductionIfCondition {
            generic, colored, ..
        } => {
            return Ok(
                super::static_cost_modifier_render::conditional_self_reduction(
                    generic,
                    colored,
                    " less to cast if its condition is met.",
                ),
            );
        }
        crate::StaticCostModifier::SelfSpellIncreaseIfTargetMatches { generic, target } => {
            return Ok(
                super::static_cost_modifier_render::conditional_self_reduction(
                    generic,
                    None,
                    match target {
                        crate::CostTargetRole::Spell => {
                            " more to cast if it targets a qualifying spell."
                        }
                        crate::CostTargetRole::Permanent => {
                            " more to cast if it targets a qualifying permanent."
                        }
                        crate::CostTargetRole::Card => {
                            " more to cast if it targets a qualifying card."
                        }
                        crate::CostTargetRole::StackObject => {
                            " more to cast if it targets a qualifying spell or ability."
                        }
                    },
                ),
            );
        }
        crate::StaticCostModifier::SelfSpellReductionIfTargetMatches {
            generic,
            colored,
            target,
        } => {
            return Ok(
                super::static_cost_modifier_render::conditional_self_reduction(
                    generic,
                    colored,
                    match target {
                        crate::CostTargetRole::Spell => {
                            " less to cast if it targets a qualifying spell."
                        }
                        crate::CostTargetRole::Permanent => {
                            " less to cast if it targets a qualifying permanent."
                        }
                        crate::CostTargetRole::Card => {
                            " less to cast if it targets a qualifying card."
                        }
                        crate::CostTargetRole::StackObject => {
                            " less to cast if it targets a qualifying spell or ability."
                        }
                    },
                ),
            );
        }
        crate::StaticCostModifier::SpellTargetReduction { generic } => {
            return Ok(super::static_cost_modifier_render::spell_target_reduction(
                generic,
            ));
        }
        crate::StaticCostModifier::ActivationAdjustment {
            payer,
            predicate,
            words,
            bound: _,
            control,
            class,
            count,
            modification,
        } => {
            return super::static_cost_filter_render::activation_adjustment(
                payer,
                predicate,
                words,
                control,
                class,
                modification,
                count.is_some(),
            );
        }
        crate::StaticCostModifier::ControllerNonmanaActivationReduction { generic } => {
            return Ok(super::static_cost_modifier_render::nonmana_activation_reduction(generic));
        }
        crate::StaticCostModifier::ActivatedAbility {
            selector,
            modification,
        } => targeted_cost::render_activated_cost_modifier(
            &mut output,
            catalog,
            selector,
            modification,
        )?,
        modifier @ (crate::StaticCostModifier::CommanderSpellReductionPerCast
        | crate::StaticCostModifier::SpellSacrificeSwampPerBlackManaSymbol
        | crate::StaticCostModifier::ActivatedAbilitySacrificeSwampPerBlackManaSymbol) => {
            output.text(super::static_cost_modifier_render::drought_text(modifier));
        }
    }
    Ok(output.finish())
}
fn render_entry_characteristics(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    program: &vizier_rules::Program,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let choice = decode_entry_characteristics(program)
        .map_err(|_| {
            RulesTextErrorKind::InvalidProgramShape("entry characteristic choice profiles")
        })?
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "entry characteristic choice profiles",
        ))?;
    let mut output = TokenBuilder::default();
    output.text("As ");
    output.extend(object_subject(catalog, face, false));
    output.text(" enters, it becomes your choice of ");
    for (index, option) in choice.options.iter().enumerate() {
        if index > 0 {
            output.text(if index + 1 == choice.options.len() {
                ", or "
            } else {
                ", "
            });
        }
        output.text("a ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: crate::NumberExpr::Constant(option.power),
            style: NumberStyle::Digits,
        }));
        output.text("/");
        output.token(RulesTextToken::Number(NumberToken {
            expression: crate::NumberExpr::Constant(option.toughness),
            style: NumberStyle::Digits,
        }));
        output.text(" ");
        if let Some(subtype) = &option.add_subtype {
            let subtype = catalog.registries.subtypes.id_for(subtype).ok_or(
                RulesTextErrorKind::MissingSemanticToken(super::SemanticTokenKind::Subtype),
            )?;
            output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
            output.text(" ");
        }
        for (type_index, card_type) in face.type_line.card_types.iter().enumerate() {
            if type_index > 0 {
                output.text(" ");
            }
            output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
        }
        if !option.keywords.is_empty() {
            output.text(" with ");
            for (keyword_index, keyword) in option.keywords.iter().enumerate() {
                if keyword_index > 0 {
                    output.text(if keyword_index + 1 == option.keywords.len() {
                        " and "
                    } else {
                        ", "
                    });
                }
                let keyword = catalog
                    .registries
                    .keywords
                    .id_for(keyword.oracle_name())
                    .ok_or(RulesTextErrorKind::MissingSemanticToken(
                        super::SemanticTokenKind::Keyword,
                    ))?;
                output.token(RulesTextToken::Keyword(keyword, TermCase::Lowercase));
            }
        }
        if option.add_subtype.is_some() {
            output.text(" in addition to its other types");
        }
    }
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_entry_counters(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    counter: crate::CounterKind,
    count: &crate::NumberExpr,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(" enters with ");
    if *count == crate::NumberExpr::Constant(1) {
        output.text(counter.source_article());
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: count.clone(),
            style: NumberStyle::Word,
        }));
        output.text(" ");
    }
    output.token(RulesTextToken::Counter(counter));
    if *count != crate::NumberExpr::Constant(1) {
        output.text("s");
    }
    output.text(" on it.");
    output.finish()
}

fn render_attack_basic_land_sacrifice(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    count: u16,
    basic_land_type: BasicLandType,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(" can't attack unless you sacrifice ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(count)),
        style: NumberStyle::Word,
    }));
    output.text(" ");
    output.text(basic_land_type.oracle_name());
    if count != 1 {
        output.text("s");
    }
    output.text(". (This cost is paid as attackers are declared.)");
    output.finish()
}

fn render_entry_copy(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    pool: &crate::EntryCopyPool,
    copy_colors: bool,
    retain_companion_ability: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    // Only one card type on the battlefield, with no listed exception, has
    // a decoded wording. Other forms have printed display text.
    let copied_type = if let Some(vizier_rules::ObjectPredicate::CardTypes(mask)) = &pool.predicate
        && pool.zone == crate::EntryCopyZone::Battlefield
        && ability.token_definitions.is_empty()
    {
        PermanentType::ALL
            .into_iter()
            .find(|kind| kind.runtime_bit() == *mask)
    } else {
        None
    }
    .ok_or(RulesTextErrorKind::InvalidProgramShape("entry copy pool"))?;
    let copied_type = permanent_card_type(catalog, copied_type)?;
    let mut output = TokenBuilder::default();
    output.text("You may have ");
    output.extend(object_subject(catalog, face, false));
    output.text(" enter as a copy of any ");
    output.token(RulesTextToken::CardType(copied_type, TermCase::Lowercase));
    output.text(" on the battlefield");
    if !copy_colors {
        output.text(", except it doesn't copy that ");
        output.token(RulesTextToken::CardType(copied_type, TermCase::Lowercase));
        output.text("'s color");
    }
    if retain_companion_ability {
        output.text(" and it has \"At the beginning of your upkeep, you may have this creature become a copy of target creature, except it doesn't copy that creature's color and it has this ability.\"");
    }
    if !retain_companion_ability {
        output.text(".");
    }
    Ok(output.finish())
}

fn render_animate_basic_land(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    power: i64,
    toughness: i64,
    color: Option<crate::ManaColor>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let selector = selector.ok_or(RulesTextErrorKind::InvalidProgramShape(
        "animated basic-land selector",
    ))?;
    let subtype = match selector.subtypes.as_slice() {
        [] => {
            let [permanent_type] = selector.permanent_types.as_slice() else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "generic animated land selector",
                ));
            };
            let is_land = catalog
                .registries
                .card_types
                .get(*permanent_type)
                .is_some_and(|entry| entry.external_id == "Land");
            if !is_land {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "generic animated land selector",
                ));
            }
            None
        }
        [subtype] => Some(*subtype),
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one animated basic-land subtype",
            ));
        }
    };
    let mut output = TokenBuilder::default();
    output.text("All ");
    if let Some(subtype) = subtype {
        output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
        output.text("s");
    } else {
        output.text("lands");
    }
    output.text(" are ");
    output.token(number(power, NumberStyle::Digits));
    output.text("/");
    output.token(number(toughness, NumberStyle::Digits));
    output.text(" ");
    if let Some(color) = color {
        output.token(RulesTextToken::Color(color, TermCase::Lowercase));
        output.text(" ");
    }
    output.text("creatures that are still lands.");
    Ok(output.finish())
}

fn render_noncreature_artifact_animation(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let selector = selector.ok_or(RulesTextErrorKind::InvalidProgramShape(
        "noncreature artifact selector",
    ))?;
    let (subject, _) = static_subject(catalog, Some(selector), false)?;
    let mut output = TokenBuilder::default();
    if selector.object_relation == StaticObjectRelation::AttachedToSource {
        output.text("As long as ");
        output.extend(subject);
        output.text(" isn't a creature, it's an artifact creature with power and toughness each equal to its mana value.");
    } else {
        output.text("Each noncreature ");
        output.extend(subject);
        output.text(
            " becomes an artifact creature with power and toughness each equal to its mana value.",
        );
    }
    Ok(output.finish())
}

fn render_attached_half_land_count(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    land_type: BasicLandType,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (subject, _) = static_subject(catalog, selector, true)?;
    let subtype = basic_land_subtype(catalog, land_type)?;
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output.text(" gets +X/+Y, where X is half the number of ");
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text("s you control, rounded down, and Y is half the number of ");
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text("s you control, rounded up.");
    Ok(output.finish())
}

fn render_counter_prevention(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    counter: crate::CounterKind,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("For each 1 damage that would be dealt to ");
    output.extend(object_subject(catalog, face, false));
    output.text(", if it has ");
    output.text(super::fragments::counter_indefinite_article(counter));
    output.token(RulesTextToken::Counter(counter));
    output.text(" on it, remove ");
    output.text(super::fragments::counter_indefinite_article(counter));
    output.token(RulesTextToken::Counter(counter));
    output.text(" from it and prevent that 1 damage.");
    output.finish()
}

fn permanent_card_type(
    catalog: &DefinitionCatalog,
    permanent_type: PermanentType,
) -> Result<crate::CardTypeId, RulesTextErrorKind> {
    catalog
        .registries
        .card_types
        .id_for(permanent_type.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::CardType,
        ))
}

fn basic_land_subtype(
    catalog: &DefinitionCatalog,
    land_type: BasicLandType,
) -> Result<crate::SubtypeId, RulesTextErrorKind> {
    catalog
        .registries
        .subtypes
        .id_for(land_type.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::Subtype,
        ))
}

fn render_restriction(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    restriction: StaticRestriction,
    reminders: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    match restriction {
        StaticRestriction::SpellLimitPerTurn { subject, maximum } => {
            use crate::SpellLimitSubject;
            let mut output = TokenBuilder::default();
            output.text(match subject {
                SpellLimitSubject::EachPlayer => "Each player",
                SpellLimitSubject::Controller => "You",
                SpellLimitSubject::EnchantedPlayer => "Enchanted player",
            });
            output.text(" can't cast more than ");
            output.token(number(i64::from(maximum), NumberStyle::Word));
            output.text(if maximum == 1 {
                " spell each turn."
            } else {
                " spells each turn."
            });
            Ok(output.finish())
        }
        StaticRestriction::SkipExtraTurns { subject } => {
            let players = match subject {
                crate::StaticPlayerReference::EachPlayer => "a player",
                crate::StaticPlayerReference::Opponents => "an opponent",
                crate::StaticPlayerReference::SourceController => "you",
                crate::StaticPlayerReference::ChosenPlayer => "the chosen player",
            };
            Ok(vec![RulesTextToken::Text(format!(
                "If {players} would begin an extra turn, that player skips that turn instead."
            ))])
        }
        StaticRestriction::DrawLimitPerTurn { subject, maximum } => {
            use crate::StaticPlayerReference;
            let mut output = TokenBuilder::default();
            output.text(match subject {
                StaticPlayerReference::EachPlayer => "Each player",
                StaticPlayerReference::Opponents => "Each opponent",
                StaticPlayerReference::SourceController => "You",
                StaticPlayerReference::ChosenPlayer => "The chosen player",
            });
            output.text(" can't draw more than ");
            output.token(number(i64::from(maximum), NumberStyle::Word));
            output.text(if maximum == 1 {
                " card each turn."
            } else {
                " cards each turn."
            });
            Ok(output.finish())
        }
        StaticRestriction::TapPowerBonus { crew, saddle } => {
            let mut output = TokenBuilder::default();
            output.extend(object_subject(catalog, face, true));
            output.text(match (crew > 0, saddle > 0) {
                (true, false) => " crews Vehicles",
                (false, true) => " saddles Mounts",
                (true, true) => " saddles Mounts and crews Vehicles",
                (false, false) => {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "positive tap power bonus",
                    ));
                }
            });
            output.text(" as though its power were ");
            output.token(number(i64::from(crew.max(saddle)), NumberStyle::Digits));
            output.text(" greater.");
            Ok(output.finish())
        }
        StaticRestriction::AdditionalBlockCapacity { additional } => {
            Ok(render_additional_blocks(catalog, face, additional))
        }
        StaticRestriction::BlockCapacityPerEquipment => Ok(block_capacity_per_equipment()),
        StaticRestriction::CanBlockAnyNumber => Ok(vec![RulesTextToken::Text(
            "This creature can block any number of creatures.".to_owned(),
        )]),
        StaticRestriction::CantAttackUnlessDefenderControlsBasicLand { land_type } => {
            render_land_attack_restriction(catalog, face, land_type)
        }
        StaticRestriction::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast {
            minimum_power,
        } => Ok(render_attack_power_restriction(
            catalog,
            face,
            minimum_power,
        )),
        StaticRestriction::CantAttack => Ok(vec![RulesTextToken::Text(
            "Creatures you control can't attack.".to_owned(),
        )]),
        StaticRestriction::CantAttackOwner => Ok(render_source_rule(
            catalog,
            face,
            " can't attack its owner.",
        )),
        StaticRestriction::CantAttackOwnerOrPlaneswalkers => Ok(render_source_rule(
            catalog,
            face,
            " can't attack its owner or planeswalkers its owner controls.",
        )),
        StaticRestriction::CantAttackPlayerItAttacked => Ok(render_source_rule(
            catalog,
            face,
            " can't attack a player it has already attacked this turn.",
        )),
        StaticRestriction::CantActivateAbilities => Ok(render_source_rule(
            catalog,
            face,
            " can't have its activated abilities activated.",
        )),
        StaticRestriction::AttacksEachCombatIfAble => Ok(render_source_rule(
            catalog,
            face,
            " attacks each combat if able.",
        )),
        StaticRestriction::AssignCombatDamageUsingToughness => damage_selector_error(),
        StaticRestriction::LethalDamageUsesPower => Err(RulesTextErrorKind::InvalidProgramShape(
            "lethal damage rule requires a selected permanent",
        )),
        StaticRestriction::ProtectionFromArtifacts => Ok(vec![
            RulesTextToken::Text("Protection from ".to_owned()),
            RulesTextToken::Text("artifacts".to_owned()),
        ]),
        StaticRestriction::ProtectionFromInstants => Ok(vec![RulesTextToken::Text(
            "Protection from instants".to_owned(),
        )]),
        restriction => render_evasion_restriction(catalog, face, ability, restriction, reminders),
    }
}

fn defender_assigns(catalog: &DefinitionCatalog, face: AbilitySource<'_>) -> Vec<RulesTextToken> {
    let text = ": you assign the combat damage of each creature attacking you.";
    render_source_rule(catalog, face, text)
}

fn invalid_restriction_shape(
    reason: &'static str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    Err(RulesTextErrorKind::InvalidProgramShape(reason))
}

fn render_evasion_restriction(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    restriction: StaticRestriction,
    reminders: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let source_rule = |face, suffix: &str| Ok(render_source_rule(catalog, face, suffix));
    match restriction {
        StaticRestriction::CantBeBlocked => source_rule(face, " can't be blocked."),
        StaticRestriction::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent => source_rule(face, owner_bound_evasion::SUFFIX),
        StaticRestriction::AttackingPlayerChoosesBlocks => source_rule(face, ": the attacking player chooses how each creature blocks each combat."),
        StaticRestriction::AttackInChosenDirection(_) => {
            let mut output = TokenBuilder::default();
            output.text("Each player may attack only the nearest opponent in the last chosen direction and planeswalkers controlled by that opponent.");
            Ok(output.finish())
        }
        StaticRestriction::DefenderAssignsAttackersDamage => Ok(defender_assigns(catalog, face)),
        StaticRestriction::MayAssignCombatDamageAsUnblocked => Ok(super::static_assign_as_unblocked_render::render()),
        StaticRestriction::CantBeBlockedByLowerPower => Ok(super::static_blocker_power_render::lower_power()),
        StaticRestriction::CantBeBlockedExceptByThreeOrMore => source_rule(face, " can't be blocked except by three or more creatures."),
        StaticRestriction::BlockedOnlyByAll => source_rule(face, " can't be blocked unless all creatures defending player controls block it."),
        StaticRestriction::CantBeBlockedByMoreThanOne => source_rule(face, " can't be blocked by more than one creature."),
        StaticRestriction::CantBeBlockedByGreaterPower => source_rule(face, " can't be blocked by creatures with greater power."),
        StaticRestriction::CantBeBlockedByWalls => source_rule(face, " can't be blocked by Walls."),
        StaticRestriction::BlockableOnlyByWallsOrFlying => source_rule(face, " can't be blocked except by Walls and/or creatures with flying."),
        StaticRestriction::CantBlock => source_rule(face, " can't block."),
        StaticRestriction::CanBlockOnlyFlying => source_rule(face, " can block only creatures with flying."),
        StaticRestriction::CantBlockAttackerPowerAtLeast { minimum_power } => {
            Ok(render_block_power_restriction(catalog, face, minimum_power))
        }
        StaticRestriction::CantBeBlockedByBlockerPowerAtLeast { minimum_power } => Ok(render_blocker_power_restriction(catalog, face, minimum_power)),
        StaticRestriction::CantBeBlockedByBlockerPowerAtMost { maximum_power } => Ok(super::static_blocker_power_render::render(catalog, face, maximum_power)),
        StaticRestriction::CantBlockAttackerColorPowerAtLeast {
            color,
            minimum_power,
        } => Ok(render_colored_block_power_restriction(
            catalog,
            face,
            color,
            minimum_power,
        )),
        StaticRestriction::CantBlockAttackerPowerAtLeastUnlessPaid {
            minimum_power,
            generic_cost,
        } => Ok(render_block_power_restriction_unless_paid(
            catalog,
            face,
            minimum_power,
            generic_cost,
        )),
        StaticRestriction::CantAttackUnlessOtherCreaturesAttack { minimum } => Ok(
            render_other_creatures_restriction(catalog, face, "attack", "attack", minimum),
        ),
        StaticRestriction::CantBlockUnlessOtherCreaturesBlock { minimum } => Ok(
            render_other_creatures_restriction(catalog, face, "block", "block", minimum),
        ),
        StaticRestriction::DoesNotUntapDuringControllersUntapStep { subject } => {
            attached_untap::render_untap_restriction(catalog, face, ability, subject)
        }
        StaticRestriction::MayChooseNotToUntapSource => {
            Ok(render_optional_source_untap(catalog, face))
        }
        StaticRestriction::UntapMaximum {
            permanents,
            players,
            maximum,
            source_tap_condition,
        } => render_untap_maximum(
            catalog,
            face,
            permanents,
            players,
            maximum,
            source_tap_condition,
        ),
        StaticRestriction::PlayersSkipUntapSteps => {
            Ok(vec![RulesTextToken::Text("Players skip their untap steps.".to_owned())])
        }
        StaticRestriction::CantCastSpellsOrPlayLandsFromOriginalExpansion { expansion } => {
            render_expansion_cast_and_land_prohibition(expansion)
        }
        StaticRestriction::PlayersCantPlayLands => {
            Ok(vec![RulesTextToken::Text("Players can't play lands.".to_owned())])
        }
        StaticRestriction::LandsCantEnterBattlefield => Ok(vec![RulesTextToken::Text(
            "Lands can't enter the battlefield.".to_owned(),
        )]),
        StaticRestriction::FlashWithCleanupSacrifice => Ok(vec![RulesTextToken::Text("You may cast this spell as though it had flash. If you cast it any time a sorcery couldn't have been cast, the controller of the permanent it becomes sacrifices it at the beginning of the next cleanup step.".to_owned())]),
        StaticRestriction::SpellCantBeCountered => Ok(vec![RulesTextToken::Text("This spell can't be countered.".to_owned())]),
        StaticRestriction::SpellPaidOnlyWith(source) => Ok(vec![RulesTextToken::Text(
            match source {
                crate::SpellManaSource::NoMana => "You can't spend mana to cast this spell.",
                crate::SpellManaSource::Only(crate::ManaProducer::BasicLand) => {
                    "Spend only mana produced by basic lands to cast this spell."
                }
                crate::SpellManaSource::Only(crate::ManaProducer::Creature) => {
                    "Spend only mana produced by creatures to cast this spell."
                }
            }
            .to_owned(),
        )]),
        StaticRestriction::CantPhaseIn => Ok(vec![RulesTextToken::Text("Permanents can't phase in.".to_owned())]),
        StaticRestriction::CantPhaseOut => Ok(vec![RulesTextToken::Text("This permanent can't phase out.".to_owned())]),
        StaticRestriction::DoubleDamageFromControlledOddManaSources => Ok(vec![RulesTextToken::Text("If a source you control with an odd mana value would deal damage to a permanent or player, it deals double that damage to that permanent or player instead.".to_owned())]),
        StaticRestriction::ControllerCreatureSpellsCantBeCountered => Ok(vec![RulesTextToken::Text("Creature spells you control can't be countered.".to_owned())]),
        StaticRestriction::GraveyardExile(rule) => graveyard_exile::render(face.name, &rule),
        StaticRestriction::RollExtraDie => Ok(vec![RulesTextToken::Text(
            "If you would roll one or more dice, instead roll that many dice plus one and ignore the lowest roll.".to_owned(),
        )]),
        StaticRestriction::ReplaceLifeGain {
            each_player,
            loses,
            own_effect,
        } => {
            let who = if each_player { "a player" } else { "an opponent" };
            let instead = if loses {
                "loses that much life"
            } else {
                "gains no life"
            };
            let gain = if own_effect {
                format!("a spell or ability would cause its controller, {who}, to gain life")
            } else {
                format!("{who} would gain life")
            };
            Ok(vec![RulesTextToken::Text(format!(
                "If {gain}, that player {instead} instead."
            ))])
        }
        StaticRestriction::DyingSourceToLibrary { bottom } => {
            let end = if bottom { "on the bottom" } else { "on top" };
            Ok(vec![RulesTextToken::Text(format!(
                "If this creature would die, put it {end} of its owner's library instead."
            ))])
        }
        StaticRestriction::SourceToLibraryShuffled => Ok(vec![RulesTextToken::Text(
            "If this card would be put into a graveyard from anywhere, reveal it and shuffle it \
             into its owner's library instead."
                .to_owned(),
        )]),
        StaticRestriction::SourceLeavesBattlefieldExile => Ok(vec![RulesTextToken::Text(
            "If this permanent would leave the battlefield, exile it instead of putting it \
             anywhere else."
                .to_owned(),
        )]),
        StaticRestriction::CountersFollowBetweenZones => Ok(vec![RulesTextToken::Text(
            "Counters remain on this object as it moves to any zone other than a player's hand or library.".to_owned(),
        )]),
        StaticRestriction::CountersReplaceDestruction => Ok(counters_replace_destruction()),
        StaticRestriction::RegeneratesWhenDestroyed => Ok(vec![RulesTextToken::Text(
            "If this permanent would be destroyed, regenerate it.".to_owned(),
        )]),
        StaticRestriction::SplitSecond => Ok(split_second::render(reminders)),
        StaticRestriction::TriggerRule => invalid_restriction_shape("trigger rule"),
        StaticRestriction::CastOnlyIf => invalid_restriction_shape("casting condition"),
        StaticRestriction::HeldAsCast => invalid_restriction_shape("condition kept as cast"),
        StaticRestriction::FlashIfCondition => invalid_restriction_shape("conditional flash"),
        StaticRestriction::OpponentsCantCastSpellsWithManaValueAtMost { maximum } => Ok(vec![RulesTextToken::Text(format!("Your opponents can't cast spells with mana value {maximum} or less."))]),
        StaticRestriction::Prohibition { .. }
        | StaticRestriction::DescribedBlock { .. }
        | StaticRestriction::ByPlayer { .. } => invalid_restriction_shape("described prohibition"),
        StaticRestriction::SpellRule { .. } => invalid_restriction_shape("described spell rule"),
        StaticRestriction::CastingAbility(grant) => Ok(vec![RulesTextToken::Text(format!(
            "{}.",
            grant.keyword_name()
        ))]),
        StaticRestriction::DamageRule(_) => invalid_restriction_shape("described damage rule"),
        StaticRestriction::DrawRule(_) => invalid_restriction_shape("described draw rule"),
        StaticRestriction::CountRule(_) => invalid_restriction_shape("described count rule"),
        StaticRestriction::OpponentsCantCastSpellsDuringControllersTurn => Ok(vec![RulesTextToken::Text(
            "Your opponents can't cast spells during your turn.".to_owned(),
        )]),
        StaticRestriction::OpponentsPermanentTypesEnterTapped { permanent_types } => render_opponents_types_enter_tapped(&permanent_types),
        StaticRestriction::PermanentsEnterTapped => Ok(vec![RulesTextToken::Text(
            "Permanents enter tapped.".to_owned(),
        )]),
        StaticRestriction::PermanentTypesEnterTapped { permanent_types } => super::static_wall_render::render_types_enter_tapped(&permanent_types),
        StaticRestriction::OptionalSkipTurnWhileTapped => Ok(vec![RulesTextToken::Text(
            "If you would begin your turn while this artifact is tapped, you may skip that turn instead. If you do, untap this artifact."
                .to_owned(),
        )]),
        StaticRestriction::Dredge { count } => Ok(vec![RulesTextToken::Text(format!("Dredge {count}"))]),
        StaticRestriction::OptionalSkipDrawDuringDrawStep => Ok(vec![RulesTextToken::Text(
            "If you would draw a card during your draw step, instead you may skip that draw. If you do, until your next turn, you can't be attacked except by creatures with flying and/or islandwalk."
                .to_owned(),
        )]),
        StaticRestriction::RevealFirstDraw { optional: true, .. } => Ok(vec![RulesTextToken::Text(
            "You may reveal the first card you draw each turn as you draw it.".into(),
        )]),
        StaticRestriction::RevealFirstDraw {
            own_turns_only,
            optional: false,
        } => Ok(vec![RulesTextToken::Text(
            if own_turns_only {
                "Reveal the first card you draw on each of your turns."
            } else {
                "Reveal the first card you draw each turn."
            }
            .to_owned(),
        )]),
        StaticRestriction::PlayWithHandRevealed => Ok(vec![RulesTextToken::Text(
            "Play with your hand revealed.".to_owned(),
        )]),
        StaticRestriction::ReplaceDrawWithRevealTopCreature => Ok(vec![RulesTextToken::Text(
            "If you would draw a card, reveal the top card of your library instead. If it's a creature card, put it into your graveyard. Otherwise, draw a card."
                .to_owned(),
        )]),
        StaticRestriction::SkipDrawDuringDrawStep => Ok(vec![RulesTextToken::Text(
            "Skip your draw step.".to_owned(),
        )]),
        StaticRestriction::IncreaseLifeGain { amount } => Ok(vec![RulesTextToken::Text(format!(
            "If you would gain life, you gain that much life plus {amount} instead."
        ))]),
        StaticRestriction::OpponentDiscardToBattlefield { amount, counter } => {
            let counters = if amount == 0 {
                String::new()
            } else {
                let kind = crate::CounterKind::from_runtime_tag(counter)
                    .ok_or(RulesTextErrorKind::InvalidProgramShape("discard counter"))?;
                let plural = if amount == 1 { "" } else { "s" };
                format!(
                    " with {amount} {} counter{plural} on it",
                    kind.source_name()
                )
            };
            Ok(vec![RulesTextToken::Text(format!(
                "If a spell or ability an opponent controls causes you to \
                 discard this card, put it onto the battlefield{counters} \
                 instead of putting it into your graveyard."
            ))])
        }
        StaticRestriction::MultiplyLifeGain { factor } => {
            let times = if factor == 2 {
                "twice".to_owned()
            } else {
                format!("{factor} times")
            };
            Ok(vec![RulesTextToken::Text(format!(
                "If you would gain life, you gain {times} that much life instead."
            ))])
        }
        StaticRestriction::OptionalSkipDrawStepGainLife { life } => Ok(vec![
            RulesTextToken::Text(format!(
                "If you would begin your draw step, you may skip that step instead. If you do, you gain {life} life."
            )),
        ]),
        StaticRestriction::OpponentsMustChooseFlagbearer => {
            flagbearer_rule::render(catalog)
        }
        StaticRestriction::RevealedDrawDeniableForLife { life } => {
            Ok(super::static_selected_render::render_revealed_draw_denial(life))
        }
        player @ (StaticRestriction::MaximumHandSize { .. }
        | StaticRestriction::PlayersHandsRevealed
        | StaticRestriction::OpponentsHandsRevealed
        | StaticRestriction::PlayersTopCardsRevealed
        | StaticRestriction::EffectDiscardMayTopdeck
        | StaticRestriction::ControllerDamageKeepsLife
        | StaticRestriction::ControllerGainsLifeFromRadiation
        | StaticRestriction::ControllerHasHexproof
        | StaticRestriction::PlayersHaveHexproof
        | StaticRestriction::ControllerIgnoresOpponentsHexproof
        | StaticRestriction::ControllerIgnoresOpponentsCreatureHexproof
        | StaticRestriction::ControllerHasShroud
        | StaticRestriction::TapOthersForMana { .. }
        | StaticRestriction::ControllerHasProtection(_)
        | StaticRestriction::GraveyardCardsCantBeTargeted
        | StaticRestriction::KeepsUnspentMana { .. }
        | StaticRestriction::UnspentManaBecomes { .. }
        | StaticRestriction::ControllerDevotionBonus { .. }
        | StaticRestriction::AdditionalVote { .. }
        | StaticRestriction::CantLoseForLifeTotal
        | StaticRestriction::ControllerPlaneswalkersKeepZeroLoyalty
        // Its sentence is the printed one; no words come from the restriction.
        | StaticRestriction::ReplaceGameLossWithBody
        | StaticRestriction::ReplaceActionWithBody { .. }
        | StaticRestriction::PlayersCantGainLife
        | StaticRestriction::ReplaceLifeGainWithDraw) => player_rule::render(&player),
        StaticRestriction::RedirectUnblockedCombatDamageToSource => Ok(vec![
            RulesTextToken::Text(
                "As long as this creature is untapped, all damage that would be dealt to you by unblocked creatures is dealt to this creature instead."
                    .to_owned(),
            ),
        ]),
        StaticRestriction::DamageInterception {
            source,
            recipient,
            condition,
            outcome,
        } => damage::render_damage_interception(
            catalog, face, &source, recipient, condition, outcome,
        ),
        StaticRestriction::CantBeBlockedByPermanentTypes { permanent_types } => {
            render_cant_be_blocked_by_types(catalog, face, &permanent_types)
        }
        StaticRestriction::CantBeBlockedByColors { colors } => {
            color_evasion::render_source(catalog, face, &colors)
        }
        StaticRestriction::CantBeBlockedByKeyword { keyword } => {
            Ok(render_source_rule(catalog, face, &super::token::blocker_suffix(keyword)))
        }
        StaticRestriction::LandwalkSubtype { subtype } => {
            Ok(super::static_landwalk_render::render(&subtype))
        }
        StaticRestriction::LandwalkLandQuality(quality) => {
            Ok(super::static_landwalk_render::render_land_quality(quality))
        }
        StaticRestriction::SnowLandwalkSubtype { subtype } => {
            Ok(super::static_landwalk_render::render_snow(&subtype))
        }
        StaticRestriction::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand {
            minimum_power,
        } => Ok(render_snow_land_block_restriction(catalog, face, minimum_power)),
        StaticRestriction::LandwalkDoesNotApply => Ok(vec![RulesTextToken::Text(
            "Creatures with landwalk abilities can be blocked as though they didn't have those abilities."
                .to_owned(),
        )]),
        StaticRestriction::DamageSourceColorOverride { colors } => {
            render_damage_source_color_override(&colors)
        }
        aura @ (StaticRestriction::AuraSacrificeForIndestructible
        | StaticRestriction::EnchantedCreatureWouldDieReturnToHand) => aura_death_replacement::render(&aura),
        StaticRestriction::SpellLimitPerTurn { .. }
        | StaticRestriction::DrawLimitPerTurn { .. }
        | StaticRestriction::SkipExtraTurns { .. }
        | StaticRestriction::TapPowerBonus { .. }
        | StaticRestriction::AdditionalBlockCapacity { .. }
        | StaticRestriction::BlockCapacityPerEquipment
        | StaticRestriction::CanBlockAnyNumber
        | StaticRestriction::CantAttackUnlessDefenderControlsBasicLand { .. }
        | StaticRestriction::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast { .. }
        | StaticRestriction::CantAttack
        | StaticRestriction::CantAttackOwner
        | StaticRestriction::CantAttackOwnerOrPlaneswalkers
        | StaticRestriction::CantAttackPlayerItAttacked
        | StaticRestriction::CantActivateAbilities
        | StaticRestriction::AttacksEachCombatIfAble
        | StaticRestriction::AssignCombatDamageUsingToughness
        | StaticRestriction::LethalDamageUsesPower
        | StaticRestriction::ProtectionFromArtifacts | StaticRestriction::ProtectionFromInstants => unreachable!("leading restrictions render before evasion dispatch"),
    }
}

fn counters_replace_destruction() -> Vec<RulesTextToken> {
    vec![RulesTextToken::Text(
        "If another creature you control with a +1/+1 counter on it would be destroyed, instead \
         remove all +1/+1 counters from it and all damage already dealt to it is healed."
            .to_owned(),
    )]
}

fn render_damage_source_color_override(
    colors: &[crate::ManaColor],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [first, rest @ ..] = colors else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damage source color override colors",
        ));
    };
    let mut output = TokenBuilder::default();
    output.token(RulesTextToken::Color(*first, TermCase::Capitalized));
    for color in rest {
        output.text(" and/or ");
        output.token(RulesTextToken::Color(*color, TermCase::Lowercase));
    }
    output.text(" permanents and spells are colorless sources of damage.");
    Ok(output.finish())
}

fn render_cant_be_blocked_by_types(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    permanent_types: &[PermanentType],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if permanent_types != [PermanentType::Artifact, PermanentType::Creature] {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "renderable blocking card types",
        ));
    }
    Ok(render_source_rule(
        catalog,
        face,
        " can't be blocked by artifact creatures.",
    ))
}

fn render_selected_cant_be_blocked_by_types(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    permanent_types: &[PermanentType],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let suffix = super::static_wall_render::blocker_type_prohibition_text(permanent_types)?;
    render_attached_rule(
        catalog,
        selector,
        &format!(" can't be blocked by {suffix}."),
    )
}

fn render_targeting_restriction(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    origin: StaticTargetingOrigin,
    permanent_types: &[PermanentType],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let source = match permanent_types {
        [PermanentType::Artifact] => "artifact sources",
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "renderable targeting source card types",
            ));
        }
    };
    let origin = match origin {
        StaticTargetingOrigin::Spell => "spells",
        StaticTargetingOrigin::Ability => "abilities",
        StaticTargetingOrigin::SpellOrAbility => "spells or abilities",
    };
    let (subject, _) = static_subject(catalog, selector, true)?;
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output.text(format!(" can't be the target of {origin} from {source}."));
    Ok(output.finish())
}

fn block_capacity_per_equipment() -> Vec<RulesTextToken> {
    vec![RulesTextToken::Text(
        "This creature can block an additional creature each combat for each Equipment attached to this creature.".to_owned(),
    )]
}

fn render_additional_blocks(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    additional: u16,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(" can block ");
    if additional == 1 {
        output.text("an additional creature");
    } else {
        output.token(number(i64::from(additional), NumberStyle::Word));
        output.text(" additional creatures");
    }
    output.text(" each combat.");
    output.finish()
}

fn render_block_power_restriction(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    minimum_power: i64,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(" can't block creatures with power ");
    output.token(number(minimum_power, NumberStyle::Digits));
    output.text(" or greater.");
    output.finish()
}

fn render_colored_block_power_restriction(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    color: crate::ManaColor,
    minimum_power: i64,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(" can't block ");
    output.token(RulesTextToken::Color(color, TermCase::Lowercase));
    output.text(" creatures with power ");
    output.token(number(minimum_power, NumberStyle::Digits));
    output.text(" or greater.");
    output.finish()
}

include!("static_render_untap_maximum.rs");

fn render_source_rule(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    suffix: &str,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(suffix);
    output.finish()
}

include!("static_render_modifier.rs");

fn render_expansion_cast_and_land_prohibition(
    expansion: crate::ExpansionCode,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let name = expansion
        .oracle_name()
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::Expansion,
        ))?;
    Ok(vec![RulesTextToken::Text(format!(
        "Players can't cast spells or play lands with a name originally printed in the {name} expansion."
    ))])
}

include!("static_render_subject.rs");
include!("static_render_combat.rs");
include!("static_render_snow.rs");

/// The sentences of an entry whose permanent reads what an instruction gave.
fn entry_reading(producer: crate::EntryProducer, reader: crate::EntryReader) -> String {
    use crate::{DevourQuality, EntryExiledCards, EntryProducer, EntryReader};
    let (action, unit) = match producer {
        EntryProducer::CountersRemovedFromAll => (
            "remove all counters from all permanents".to_owned(),
            "counter removed this way",
        ),
        EntryProducer::DiceTotal { sides } => (
            format!("roll X d{sides}"),
            "point of the total of those results",
        ),
        EntryProducer::Sacrificed(quality) => {
            let kind = match quality {
                DevourQuality::Creature => "creatures",
                DevourQuality::Artifact => "artifacts",
                DevourQuality::Land => "lands",
                DevourQuality::Food => "Foods",
                DevourQuality::CreatureOrPlaneswalker => "creatures and/or planeswalkers",
                DevourQuality::Permanent => "permanents",
                DevourQuality::UntappedForest => "untapped Forests",
            };
            (
                format!("sacrifice any number of {kind}"),
                "permanent sacrificed this way",
            )
        }
        EntryProducer::Exiled {
            cards,
            up_to_announced,
        } => {
            let kind = match cards {
                EntryExiledCards::Creature => "creature cards",
                EntryExiledCards::InstantOrSorcery => "instant or sorcery cards",
            };
            let number = if up_to_announced {
                "up to X"
            } else {
                "any number of"
            };
            (
                format!("exile {number} {kind} from your graveyard"),
                "card exiled this way",
            )
        }
    };
    let read = match reader {
        EntryReader::Counters { each } => {
            format!("It enters with {each} +1/+1 counters on it for each {unit}.")
        }
        EntryReader::TotalPowerToughness => {
            "Its base power and toughness become their total power and toughness.".to_owned()
        }
        EntryReader::Record => "It keeps the number.".to_owned(),
    };
    format!("As this permanent enters, {action}. {read}")
}

#[cfg(test)]
mod block_capacity_per_equipment_tests {
    use super::*;

    #[test]
    fn counted_block_capacity_has_english_rules_text() {
        assert_eq!(
            block_capacity_per_equipment(),
            vec![RulesTextToken::Text(
                "This creature can block an additional creature each combat for each Equipment attached to this creature.".to_owned(),
            )],
        );
    }
}

#[cfg(test)]
mod template_cost_tests {
    use super::*;

    #[test]
    fn counted_name_reduction_requires_an_attributed_template() {
        let catalog =
            crate::rules_text::static_selected_render::base_power_toughness_tests::catalog();
        for generic in [1, 2] {
            assert!(matches!(
                render_cost_modifier(
                    &catalog,
                    crate::StaticCostModifier::SpellGraveyardNameReduction { generic },
                ),
                Err(RulesTextErrorKind::InvalidProgramShape(
                    "cost modifier requires attributed display template"
                ))
            ));
        }
        assert_eq!(
            render_cost_modifier(
                &catalog,
                crate::StaticCostModifier::SpellReduction { generic: 2 },
            )
            .unwrap(),
            vec![
                RulesTextToken::Text("Spells you cast cost ".to_owned()),
                RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(2)),
                RulesTextToken::Text(" less to cast.".to_owned()),
            ]
        );
    }
}
