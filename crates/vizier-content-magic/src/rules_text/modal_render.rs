use std::collections::BTreeSet;

use vizier_rules::{ActionKind, DurationKind, Operation, ProposalKind, QueryKind, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, GrantedKeyword, StaticOperation,
    TargetPredicate, decode_static_operation,
};

use super::action_render::destroyed_card_types;
use super::decode::{DecodedDestroySelector, ProgramDecoder};
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, append_power_toughness_modifier,
    object_subject, target_phrase,
};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};

#[path = "modal_render_attached_pump.rs"]
mod attached_pump;
pub(super) use attached_pump::render_attached_pump_choice;

/// "Destroy all enchantments or all nonwhite enchantments." Both modes destroy
/// the same card types; the second one spares a single color.
pub(super) fn render_destroy_all_or_noncolor(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let choice = ability
        .mode_choice
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "destroy-all mode choice",
        ))?;
    if choice.minimum != 1 || choice.maximum != 1 || choice.modes.len() != 2 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "destroy-all mode count",
        ));
    }
    if ability.activation.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "sorcery destroy-all modal",
        ));
    }
    let [all, without_color] = choice.modes.as_slice() else {
        unreachable!("checked modal mode count")
    };
    let all = ProgramDecoder::new(mode_program(catalog, all)?)?.destroy_objects()?;
    let without_color =
        ProgramDecoder::new(mode_program(catalog, without_color)?)?.destroy_objects()?;
    let invalid = RulesTextErrorKind::InvalidProgramShape("destroy-all modal selectors");
    let DecodedDestroySelector::PermanentTypes(permanent_types) = &all.selector else {
        return Err(invalid);
    };
    let DecodedDestroySelector::PermanentTypesWithoutColor(spared_types, color) =
        &without_color.selector
    else {
        return Err(invalid);
    };
    if permanent_types != spared_types
        || !all.regeneration_allowed
        || !without_color.regeneration_allowed
    {
        return Err(invalid);
    }
    let mut output = TokenBuilder::default();
    output.text("Destroy all ");
    output.extend(destroyed_card_types(catalog, permanent_types, None)?);
    output.text(" or all ");
    output.extend(destroyed_card_types(
        catalog,
        permanent_types,
        Some(*color),
    )?);
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_counter_choice(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let choice = ability
        .mode_choice
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "counter-choice mode choice",
        ))?;
    if choice.minimum != 1 || choice.maximum != 1 || choice.modes.len() != 2 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two counter-choice modes",
        ));
    }
    let [first, second] = choice.modes.as_slice() else {
        unreachable!("checked counter-choice mode count")
    };
    let [first_target] = first.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "first counter-choice target",
        ));
    };
    let [second_target] = second.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "second counter-choice target",
        ));
    };
    if first_target != second_target {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "shared counter-choice target",
        ));
    }
    let first_change = ProgramDecoder::new(mode_program(catalog, first)?)?.counter_change()?;
    let second_change = ProgramDecoder::new(mode_program(catalog, second)?)?.counter_change()?;
    if first_change.amount != Some(crate::NumberExpr::Constant(1))
        || second_change.amount != Some(crate::NumberExpr::Constant(1))
        || first_change.maximum_total.is_some()
        || second_change.maximum_total.is_some()
        || first_change.history_count
        || second_change.history_count
        || first_change.target_mana_value
        || second_change.target_mana_value
        || first_change.counter != crate::CounterKind::PlusZeroPlusOne
        || second_change.counter != crate::CounterKind::PlusOnePlusZero
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "fixed counter-choice modes",
        ));
    }
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "activated counter choice",
        ))?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Put a ");
    output.token(RulesTextToken::Counter(first_change.counter));
    output.text(" or a ");
    output.token(RulesTextToken::Counter(second_change.counter));
    output.text(" on target ");
    output.extend(target_phrase(catalog, first_target)?);
    output.text(".");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

pub(super) fn render_counter_or_destroy(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    counter_or_destroy(catalog, ability)
}

/// "Add three mana in any combination of {R} and/or {G}." compiles to one mode
/// per legal split, so the printed sentence is recovered from the modes that
/// add the most of each listed color.
pub(super) fn render_mana_combination(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let choice = ability
        .mode_choice
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "mana combination mode choice",
        ))?;
    let splits =
        choice
            .modes
            .iter()
            .map(|mode| {
                let program = catalog.program(mode.program).ok_or(
                    RulesTextErrorKind::InvalidProgramShape("mana combination mode program"),
                )?;
                ProgramDecoder::new(program)?
                    .added_mana()?
                    .into_iter()
                    .map(|added| {
                        Ok((
                            added.kind.ok_or(RulesTextErrorKind::InvalidProgramShape(
                                "added mana color",
                            ))?,
                            added.amount,
                        ))
                    })
                    .collect::<Result<Vec<_>, RulesTextErrorKind>>()
            })
            .collect::<Result<Vec<_>, RulesTextErrorKind>>()?;
    if let Some(rendered) = render_any_color_combination(catalog, face, ability, &splits) {
        return Ok(rendered);
    }
    let ([(first, amount)], [(second, trailing)]) = (
        splits
            .first()
            .map(Vec::as_slice)
            .ok_or(RulesTextErrorKind::InvalidProgramShape("combination modes"))?,
        splits
            .last()
            .map(Vec::as_slice)
            .ok_or(RulesTextErrorKind::InvalidProgramShape("combination modes"))?,
    ) else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "single-color combination endpoints",
        ));
    };
    if first == second || amount != trailing || *amount < 2 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two distinct combination colors",
        ));
    }
    let expected = (0..=*amount)
        .rev()
        .map(|leading| {
            [(*first, leading), (*second, amount - leading)]
                .into_iter()
                .filter(|(_, value)| *value > 0)
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    if splits != expected {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "every combination split",
        ));
    }
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "activated mana combination",
        ))?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Add ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(*amount),
        style: NumberStyle::Word,
    }));
    output.text(" mana in any combination of ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(*first)));
    output.text(" and/or ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(*second)));
    output.text(".");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn render_any_color_combination(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    splits: &[Vec<(crate::ManaKind, i64)>],
) -> Option<Vec<RulesTextToken>> {
    let amount = splits
        .first()?
        .iter()
        .try_fold(0_i64, |total, (_, value)| total.checked_add(*value))?;
    (2..=10).contains(&amount).then_some(())?;
    let expected = (1..=4).fold(1_i64, |count, step| count * (amount + step) / step);
    let mut distributions = BTreeSet::new();
    for split in splits {
        let mut counts = [0_i64; 5];
        for (kind, value) in split {
            let index = match kind {
                crate::ManaKind::White => 0,
                crate::ManaKind::Blue => 1,
                crate::ManaKind::Black => 2,
                crate::ManaKind::Red => 3,
                crate::ManaKind::Green => 4,
                crate::ManaKind::Colorless => return None,
            };
            if *value <= 0 || *value > amount {
                return None;
            }
            counts[index] = counts[index].checked_add(*value)?;
        }
        (counts.iter().sum::<i64>() == amount).then_some(())?;
        distributions.insert(counts);
    }
    (i64::try_from(distributions.len()).ok()? == expected).then_some(())?;
    let activation = ability.activation.as_ref()?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability).ok()?);
    output.text("Add ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(amount),
        style: NumberStyle::Word,
    }));
    output.text(" mana in any combination of colors.");
    output.extend(activation_suffix(catalog, face, activation));
    Some(output.finish())
}

pub(super) fn render_self_pump_keyword_choice(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let choice = ability
        .mode_choice
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "self pump keyword mode choice",
        ))?;
    if choice.minimum != 1 || choice.maximum != 1 || choice.modes.len() < 2 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "choose exactly one of multiple keywords",
        ));
    }
    let [power_toughness, keyword] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "power/toughness and keyword contributions",
        ));
    };
    let StaticOperation::ModifyCapturedPowerToughness {
        target_capture,
        power_capture,
        toughness_capture,
    } = decode_static_operation(catalog.program(*power_toughness).ok_or(
        RulesTextErrorKind::InvalidProgramShape("power/toughness contribution"),
    )?)
    .map_err(|_| RulesTextErrorKind::InvalidProgramShape("power/toughness contribution"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured power/toughness contribution",
        ));
    };
    let StaticOperation::GrantCapturedKeyword {
        target_capture: keyword_target_capture,
        keyword_capture,
    } = decode_static_operation(catalog.program(*keyword).ok_or(
        RulesTextErrorKind::InvalidProgramShape("keyword contribution"),
    )?)
    .map_err(|_| RulesTextErrorKind::InvalidProgramShape("keyword contribution"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured keyword contribution",
        ));
    };
    if target_capture != keyword_target_capture {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "shared modal effect target capture",
        ));
    }
    let mut values = choice
        .modes
        .iter()
        .map(|mode| {
            let decoder = ProgramDecoder::new(catalog.program(mode.program).ok_or(
                RulesTextErrorKind::InvalidProgramShape("keyword-choice mode program"),
            )?)?;
            decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
            decoder.require_capture(target_capture, ValueType::Target)?;
            Ok((
                decoder.captured_number(power_capture)?,
                decoder.captured_number(toughness_capture)?,
                decoder.captured_keyword(keyword_capture)?,
            ))
        })
        .collect::<Result<Vec<_>, RulesTextErrorKind>>()?;
    let Some((power, toughness, _)) = values.first().cloned() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "keyword-choice mode values",
        ));
    };
    if values
        .iter()
        .any(|(mode_power, mode_toughness, _)| *mode_power != power || *mode_toughness != toughness)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "shared modal power/toughness change",
        ));
    }
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "activated keyword choice",
        ))?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.extend(object_subject(catalog, face, true));
    output.text(" gets ");
    append_power_toughness_modifier(&mut output, power, toughness);
    output.text(" and gains your choice of ");
    let last = values.len() - 1;
    for (index, (_, _, keyword)) in values.drain(..).enumerate() {
        if index != 0 {
            output.text(if index == last { ", or " } else { ", " });
        }
        output.token(RulesTextToken::Keyword(
            keyword_id(catalog, keyword)?,
            TermCase::Lowercase,
        ));
    }
    output.text(" until end of turn.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

pub(super) fn keyword_id(
    catalog: &DefinitionCatalog,
    keyword: GrantedKeyword,
) -> Result<crate::KeywordAbilityId, RulesTextErrorKind> {
    catalog
        .registries
        .keywords
        .id_for(keyword.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::token::SemanticTokenKind::Keyword,
        ))
}

fn counter_or_destroy(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one colored spell-or-permanent target",
        ));
    };
    let (colors, conditional) = match &target.predicate {
        TargetPredicate::SpellOrPermanentColors(colors) => (colors, false),
        TargetPredicate::SpellOrPermanentColorsConditional(colors) => (colors, true),
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "colored spell-or-permanent target",
            ));
        }
    };
    if conditional {
        require_color_guarded_counter_or_destroy(program, colors)?;
    } else {
        let decoder = ProgramDecoder::new(program)?;
        decoder.require_action(ActionKind::CounterStackObject)?;
        decoder.require_action(ActionKind::DestroyObject)?;
    }
    let [color] = colors.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one modal target color",
        ));
    };
    let mut output = TokenBuilder::default();
    if conditional {
        output.text("Choose one —\n• Counter target spell if it's ");
        output.token(RulesTextToken::Color(*color, TermCase::Lowercase));
        output.text(".\n• Destroy target permanent if it's ");
        output.token(RulesTextToken::Color(*color, TermCase::Lowercase));
        output.text(".");
    } else {
        output.text("Choose one —\n• Counter target ");
        output.token(RulesTextToken::Color(*color, TermCase::Lowercase));
        output.text(" spell.\n• Destroy target ");
        output.token(RulesTextToken::Color(*color, TermCase::Lowercase));
        output.text(" permanent.");
    }
    Ok(output.finish())
}

/// Requires the resolution to counter and destroy only behind a color query
/// whose mask matches the target's declared conditional colors.
fn require_color_guarded_counter_or_destroy(
    program: &vizier_rules::Program,
    colors: &[crate::ManaColor],
) -> Result<(), RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("color-guarded counter or destroy");
    let [
        Operation::ValidateTarget { target, .. },
        Operation::ConstInt { out: mask, value },
        Operation::Query {
            out: matched,
            kind: QueryKind::TargetHasColors,
            inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if inputs.as_slice() != [*target, *mask]
        || condition != matched
        || !else_operations.is_empty()
        || *value
            != i64::from(
                colors
                    .iter()
                    .fold(0_u8, |bits, color| bits | color.runtime_bit()),
            )
    {
        return Err(invalid());
    }
    let [
        Operation::ApplyAction {
            kind: ActionKind::CounterStackObject,
            inputs: countered,
            ..
        },
        Operation::ConstBool {
            out: regeneration,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs: destroyed,
            ..
        },
    ] = then_operations.as_slice()
    else {
        return Err(invalid());
    };
    (countered.as_slice() == [*target] && destroyed.as_slice() == [*target, *regeneration])
        .then_some(())
        .ok_or_else(invalid)
}

pub(super) fn render_life_or_prevention(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let choice = ability
        .mode_choice
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "life-or-prevention mode choice",
        ))?;
    if choice.minimum != 1 || choice.maximum != 1 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "choose exactly one mode",
        ));
    }
    let [life_mode, prevention_mode] = choice.modes.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two life-or-prevention modes",
        ));
    };
    let life = ProgramDecoder::new(
        catalog
            .program(life_mode.program)
            .ok_or(RulesTextErrorKind::InvalidProgramShape("life mode program"))?,
    )?;
    let [_, life_amount] = life.proposal(ProposalKind::LifeChange)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape("life-gain mode"));
    };
    let prevention = ProgramDecoder::new(catalog.program(prevention_mode.program).ok_or(
        RulesTextErrorKind::InvalidProgramShape("prevention mode program"),
    )?)?;
    let prevention_amount = prevention.prevention_shield()?;
    let life_amount = life.number(*life_amount)?;
    if life_amount != prevention_amount {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "shared modal numeric amount",
        ));
    }
    let life_subject = match life_mode.targets.as_slice() {
        [] => "You gain ",
        [target] if target.predicate == TargetPredicate::Player => "Target player gains ",
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "life-gain mode recipient",
            ));
        }
    };
    let [
        target @ crate::TargetGroupDefinition {
            maximum_source_counter: None,
            minimum: 1,
            maximum: 1,
            distinct: true,
            chooser: crate::TargetChooser::AbilityController,
            ..
        },
    ] = prevention_mode.targets.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "single-target prevention mode",
        ));
    };
    let number = RulesTextToken::Number(NumberToken {
        expression: life_amount,
        style: NumberStyle::Digits,
    });
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Choose one —\n• ");
    output.text(life_subject);
    output.token(number.clone());
    output.text(" life.\n• Prevent the next ");
    output.token(number);
    output.text(" damage that would be dealt to ");
    if target.predicate != TargetPredicate::Any {
        output.text("target ");
    }
    output.extend(target_phrase(catalog, target)?);
    output.text(" this turn.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_attachment_destroy_or_destruction_replacement(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let choice = ability
        .mode_choice
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "destruction replacement mode choice",
        ))?;
    if choice.minimum != 1 || choice.maximum != 1 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "choose exactly one destruction mode",
        ));
    }
    let [destroy_mode, replacement_mode] = choice.modes.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attachment destruction and destruction replacement modes",
        ));
    };
    let [destroy_target] = destroy_mode.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one attachment destruction target",
        ));
    };
    if !matches!(
        destroy_target.predicate,
        TargetPredicate::PermanentAttachedToTypes { .. }
    ) || !ProgramDecoder::new(mode_program(catalog, destroy_mode)?)?.destroy_target()?
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "regenerable attachment destruction",
        ));
    }
    let [replacement_target] = replacement_mode.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one destruction replacement target",
        ));
    };
    if !matches!(
        replacement_target.predicate,
        TargetPredicate::PermanentTypes(_)
    ) || !matches!(
        crate::decode_created_replacement(mode_program(catalog, replacement_mode)?),
        Some(crate::CreatedReplacement::DestructionRemoveDamage { .. })
    ) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one-shot remove-damage destruction replacement",
        ));
    }

    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Choose one —\n• Destroy target ");
    output.extend(target_phrase(catalog, destroy_target)?);
    output.text(".\n• The next time target ");
    output.extend(target_phrase(catalog, replacement_target)?);
    output.text(" would be destroyed this turn, remove all damage marked on it instead.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn mode_program<'a>(
    catalog: &'a DefinitionCatalog,
    mode: &crate::ModeDefinition,
) -> Result<&'a vizier_rules::Program, RulesTextErrorKind> {
    catalog
        .program(mode.program)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered mode program",
        ))
}

fn resolution_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a vizier_rules::Program, RulesTextErrorKind> {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "modal resolution program",
        ))
}
