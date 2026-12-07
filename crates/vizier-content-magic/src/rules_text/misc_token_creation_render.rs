//! Render token creation with ordinary and captured emerge quantities.
use super::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, ProgramDecoder, RulesTextErrorKind,
    RulesTextToken, TokenBuilder, TokenQuantity, ability_activation_prefix, activation_suffix,
    append_token_creation, require_sacrificed_creature_cost, resolution_program, token_render,
};
use crate::{
    AbilityDefId, AbilityZone, TokenDefinition, TriggerControllerScope, TriggerEventKind,
    TriggerSubject,
};

use super::super::object_count_render::{self, CountedAmount};
use super::super::token::{RulesTextBlock, RulesTextBlockSource};
use crate::ResolutionNumberExpression;

#[derive(Clone, Copy)]
enum CreationQuantity<'a> {
    Ordinary(&'a ResolutionNumberExpression),
    Counted(&'a CountedAmount),
}

impl CreationQuantity<'_> {
    fn token_quantity(&self) -> Result<TokenQuantity, RulesTextErrorKind> {
        match self {
            Self::Ordinary(ResolutionNumberExpression::Constant(value)) => {
                Ok(TokenQuantity::Fixed(*value))
            }
            Self::Ordinary(ResolutionNumberExpression::AnnouncedSpellX) | Self::Counted(_) => {
                Ok(TokenQuantity::AnnouncedX)
            }
            Self::Ordinary(ResolutionNumberExpression::SourcePower) => {
                Ok(TokenQuantity::SourcePower)
            }
            Self::Ordinary(
                ResolutionNumberExpression::OpponentsDamageThisTurn
                | ResolutionNumberExpression::ObjectManaValue { object_index: 0 },
            ) => Ok(TokenQuantity::ObjectManaValue),
            Self::Ordinary(_) => Err(RulesTextErrorKind::InvalidProgramShape(
                "supported token quantity",
            )),
        }
    }
}

pub(in crate::rules_text) fn render_token_creation(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    if vizier_rules::decode_alternative_counted_tokens_and_life(program).is_some() {
        return render_alternative_token_and_life(catalog, face, ability, program);
    }
    if super::attached_token_trigger::supports(catalog, ability) {
        return super::attached_token_trigger::render(catalog, face, ability);
    }
    let program = resolution_program(catalog, ability)?;
    let observes_damaged_player = ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == TriggerEventKind::Damage
            && trigger.subject == TriggerSubject::SourceCombatDamage
            && trigger.object_filter == Some(crate::TargetPredicate::Player)
    });
    if let Some((count, tapped)) =
        object_count_render::decode_token_creation(catalog, program, observes_damaged_player)
    {
        return render_token_creation_quantity(
            catalog,
            face,
            ability,
            CreationQuantity::Counted(&count),
            tapped,
        );
    }
    let decoder = ProgramDecoder::new(program)?;
    let count = if ability.kind == crate::AbilityKind::Spell
        && ability.targets.is_empty()
        && ability.resolution_number_choice.is_none()
        && decoder.creates_announced_x_tokens()
    {
        crate::ResolutionNumberExpression::AnnouncedSpellX
    } else {
        decoder.create_token_count()?
    };
    let tapped = decoder.creates_tapped_token()?;
    if let crate::ResolutionNumberExpression::EmergeSacrificeToughness {
        object_index: 0,
        otherwise,
    } = count
    {
        let mut tokens = render_token_creation_quantity(
            catalog,
            face,
            ability,
            CreationQuantity::Ordinary(&ResolutionNumberExpression::Constant(otherwise)),
            tapped,
        )?;
        tokens.push(RulesTextToken::Text(" If ".to_owned()));
        tokens.extend(super::super::fragments::source_subject(
            catalog, face, ability, false,
        ));
        tokens.push(RulesTextToken::Text("'s emerge cost was paid, instead create X of those tokens, where X is the sacrificed creature's toughness.".to_owned()));
        return Ok(tokens);
    }
    render_token_creation_quantity(
        catalog,
        face,
        ability,
        CreationQuantity::Ordinary(&count),
        tapped,
    )
}

fn render_token_creation_quantity(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    count: CreationQuantity<'_>,
    tapped: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let quantity = count.token_quantity()?;
    let token = created_token(catalog, ability)?;
    let mut output = TokenBuilder::default();
    if let Some(trigger) = &ability.trigger {
        if trigger.event == crate::TriggerEventKind::StepOrPhase
            && trigger.step == Some(crate::TriggerStep::Upkeep)
            && trigger.controller_scope == crate::TriggerControllerScope::Any
            && !ability
                .traits
                .contains(&crate::AbilityTrait::UsesAttachedObject)
        {
            output.text("At the beginning of each upkeep");
        } else if trigger.event == TriggerEventKind::ZoneChange
            && trigger.subject == TriggerSubject::Any
            && trigger.from_zone.is_none()
            && trigger.to_zone == Some(AbilityZone::Battlefield)
        {
            let ability_word =
                match super::super::artifact_animation_render::mechanic_name(catalog, ability) {
                    Some("object.create_token.landfall") => "Landfall — ",
                    Some("object.create_token.constellation") => "Constellation — ",
                    _ => "",
                };
            super::super::controlled_entry_counter_render::append_prefix(
                &mut output,
                catalog,
                ability,
                ability_word,
            )?;
        } else if trigger.event == crate::TriggerEventKind::ZoneChange {
            if !crate::rules_text::nontoken_death_token_render::append_prefix(
                &mut output,
                catalog,
                face,
                ability,
            )? && !super::super::trigger_render::append_source_entry_or_attack_prefix(
                &mut output,
                catalog,
                face,
                ability,
                trigger,
            )? && !super::attached_object_token_trigger::append_prefix(
                &mut output,
                catalog,
                face,
                ability,
                trigger,
            )? {
                let context = super::super::trigger_render::append_simple_trigger_prefix(
                    &mut output,
                    catalog,
                    face,
                    ability,
                    trigger,
                )?;
                if !matches!(
                    context,
                    super::super::trigger_render::SimpleTriggerContext::SourceEnters
                        | super::super::trigger_render::SimpleTriggerContext::SourceDies
                        | super::super::trigger_render::SimpleTriggerContext::SourceLeaves
                ) {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "source or attached-object zone-change token trigger",
                    ));
                }
            }
        } else if trigger.event == crate::TriggerEventKind::SpellCast {
            super::super::trigger_render::append_spell_cast_prefix(&mut output, catalog, trigger)?;
        } else if trigger.event == crate::TriggerEventKind::DrawCard {
            super::super::second_draw_counter_render::append_prefix(&mut output, ability)?;
        } else if trigger.event == crate::TriggerEventKind::Damage {
            super::attached_object_token_trigger::append_damage_prefix(
                &mut output,
                catalog,
                face,
                trigger,
            )?;
        } else {
            super::super::trigger_render::append_simple_trigger_prefix(
                &mut output,
                catalog,
                face,
                ability,
                trigger,
            )?;
        }
        output.text(", ");
        if crate::optional_token_program::supports(ability, resolution_program(catalog, ability)?) {
            output.text("you may ");
        }
    } else if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    let appended = append_creation(
        &mut output,
        catalog,
        face,
        quantity,
        token,
        tapped,
        ability.trigger.is_none(),
    )?;
    match count {
        CreationQuantity::Counted(count) => {
            if appended && !token.abilities_as_sentence {
                output.text(", where X is ");
            } else {
                output.text(if appended { ". X is " } else { " X is " });
            }
            count.append_total(&mut output, catalog);
            output.text(".");
        }
        CreationQuantity::Ordinary(ResolutionNumberExpression::OpponentsDamageThisTurn)
            if appended =>
        {
            output.text(", where X is the damage dealt to your opponents this turn.");
        }
        CreationQuantity::Ordinary(ResolutionNumberExpression::ObjectManaValue { .. })
            if appended =>
        {
            if !token.abilities.is_empty() {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "object-mana-value token without embedded abilities",
                ));
            }
            require_sacrificed_creature_cost(catalog, ability)?;
            output.text(", where X is the sacrificed creature's mana value.");
        }
        CreationQuantity::Ordinary(ResolutionNumberExpression::SourcePower) if appended => {
            output.text(", where X is this creature's power.");
        }
        CreationQuantity::Ordinary(_) if appended => output.text("."),
        CreationQuantity::Ordinary(_) => {}
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(in crate::rules_text) fn append_creation(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    quantity: TokenQuantity,
    token: &TokenDefinition,
    tapped: bool,
    capitalized: bool,
) -> Result<bool, RulesTextErrorKind> {
    if tapped {
        output.text(if capitalized { "Create " } else { "create " });
        token_render::append_token_body_with_entry(
            output, catalog, face, quantity, token, true, true,
        )
    } else {
        append_token_creation(output, catalog, face, quantity, token, true, capitalized)
    }
}

fn created_token<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a TokenDefinition, RulesTextErrorKind> {
    let [token_id] = ability.token_definitions.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one created token definition",
        ));
    };
    catalog
        .token(*token_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered token definition",
        ))
}

pub(in crate::rules_text) fn render_entry_or_death_group(
    renderer: &super::super::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    ability_ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let [entry_id, death_id] = ability_ids else {
        return Ok(None);
    };
    let entry = catalog
        .ability(*entry_id)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let death = catalog
        .ability(*death_id)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let mechanic = super::super::artifact_animation_render::mechanic_name(catalog, entry);
    if !matches!(
        mechanic,
        Some("object.create_token" | "object.create_token.treasure_reminder")
    ) || entry.mechanic != death.mechanic
        || entry.owner != death.owner
        || !has_source_zone_trigger(entry, None, AbilityZone::Battlefield)
        || !has_source_zone_trigger(
            death,
            Some(AbilityZone::Battlefield),
            AbilityZone::Graveyard,
        )
    {
        return Ok(None);
    }
    let face = renderer
        .ability_source(entry.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    let creation_tokens = |ability| {
        let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
        let crate::ResolutionNumberExpression::Constant(count) = decoder.create_token_count()?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "fixed entry-or-death token count",
            ));
        };
        let mut output = TokenBuilder::default();
        if append_creation(
            &mut output,
            catalog,
            face,
            TokenQuantity::Fixed(count),
            created_token(catalog, ability)?,
            decoder.creates_tapped_token()?,
            false,
        )? {
            output.text(".");
        }
        Ok(output.finish())
    };
    let body = creation_tokens(entry)?;
    if body != creation_tokens(death)? {
        return Ok(None);
    }
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(super::super::fragments::source_subject(
        catalog, face, entry, false,
    ));
    output.text(" enters or");
    output.text(super::super::trigger_render::source_death_event(
        catalog, face, None,
    ));
    output.text(", ");
    output.extend(body);
    let tokens = if mechanic == Some("object.create_token.treasure_reminder") {
        super::super::misc_draw_token_render::append_treasure_reminder(
            catalog,
            face,
            entry,
            output.finish(),
            false,
        )?
    } else {
        output.finish()
    };
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ability_ids.to_vec()),
        tokens,
    }))
}

fn has_source_zone_trigger(
    ability: &AbilityDefinition,
    from_zone: Option<AbilityZone>,
    to_zone: AbilityZone,
) -> bool {
    ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == TriggerEventKind::ZoneChange
            && trigger.subject == TriggerSubject::Source
            && trigger.controller_scope == TriggerControllerScope::Any
            && trigger.from_zone == from_zone
            && trigger.to_zone == Some(to_zone)
            && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
            && trigger.source_tap_condition == crate::SourceTapCondition::Any
            && trigger.condition_program.is_none()
            && trigger.intervening_condition.is_none()
            && trigger.observation_condition.is_none()
            && trigger.object_filter.is_none()
            && trigger.additional_events.is_empty()
            && trigger.captures.is_empty()
            && !trigger.exclude_source
    })
}

/// Render only a completely verified Madness alternative with a linked token.
fn render_alternative_token_and_life(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &vizier_rules::Program,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("alternative token and life spell");
    let Some((vizier_rules::AlternativeCountCost::Madness, fixed, tapped)) =
        vizier_rules::decode_alternative_counted_tokens_and_life(program)
    else {
        return Err(invalid());
    };
    let crate::AbilityOwner::Face(face_id) = face.id else {
        return Err(invalid());
    };
    let cost = catalog
        .face(face_id)
        .and_then(|face| face.madness_cost)
        .and_then(|id| catalog.cost(id))
        .ok_or_else(invalid)?;
    if ability.kind != crate::AbilityKind::Spell
        || ability.activation.is_some()
        || ability.trigger.is_some()
        || !ability.targets.is_empty()
        || ability.mode_choice.is_some()
        || ability.resolution_number_choice.is_some()
        || !cost.symbols.contains(&crate::ManaSymbol::Variable)
    {
        return Err(invalid());
    }
    let token = match ability.token_definitions.as_slice() {
        [token] => *token,
        [first, second] if first == second => *first,
        _ => return Err(invalid()),
    };
    let token = catalog.token(token).ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.text("Create ");
    if !token_render::append_token_body_with_entry(
        &mut output,
        catalog,
        face,
        TokenQuantity::Fixed(i64::from(fixed)),
        token,
        true,
        tapped,
    )? {
        return Err(invalid());
    }
    output.text(format!(" and you gain {fixed} life. If this spell's madness cost was paid, instead create X of those tokens and you gain X life."));
    Ok(output.finish())
}
