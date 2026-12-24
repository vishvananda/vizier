#[path = "inline_token_keyword.rs"]
mod inline_keyword;

use crate::{DefinitionCatalog, NumberExpr, NumberVariable};

use super::super::fragments::TokenBuilder;
use super::super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken, TermCase};
use super::super::{AbilitySource, RulesTextRenderer};
use super::{TokenQuantity, append_token_characteristics, number, token_banding};

pub(crate) fn append_token_body(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    count: TokenQuantity,
    token: &crate::TokenDefinition,
    name_token: bool,
) -> Result<bool, RulesTextErrorKind> {
    append_token_body_with_entry(output, catalog, source, count, token, name_token, false)
}

pub(crate) fn append_token_body_with_entry(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    count: TokenQuantity,
    token: &crate::TokenDefinition,
    name_token: bool,
    tapped: bool,
) -> Result<bool, RulesTextErrorKind> {
    let named_legendary = name_token
        && !token_banding::has_default_name(catalog, token)
        && token.type_line.supertypes.iter().any(|id| {
            catalog
                .registries
                .supertypes
                .get(*id)
                .is_some_and(|entry| entry.external_id == "Legendary")
        });
    if named_legendary {
        output.token(RulesTextToken::LiteralCardName(token.name));
        output.text(", ");
    }
    match count {
        TokenQuantity::Fixed(1) => output.text("a "),
        TokenQuantity::Fixed(count) => {
            output.token(number(NumberExpr::Constant(count), NumberStyle::Word));
            output.text(" ");
        }
        TokenQuantity::Chosen => output.text("that many "),
        TokenQuantity::AnnouncedX | TokenQuantity::ObjectManaValue | TokenQuantity::SourcePower => {
            output.token(number(
                NumberExpr::Variable(NumberVariable::ChosenX),
                NumberStyle::Digits,
            ));
            output.text(" ");
        }
    }
    if super::super::render::named_token_render::has_cost(catalog, token) {
        output.token(RulesTextToken::LiteralCardName(token.name));
        output.text(if matches!(count, TokenQuantity::Fixed(1)) {
            " token"
        } else {
            " tokens"
        });
        return Ok(true);
    }
    if tapped {
        output.text("tapped ");
    }
    if super::super::map_token_render::is_map(catalog, source, token) {
        output.text("Map token");
        if !matches!(count, TokenQuantity::Fixed(1)) {
            output.text("s");
        }
        return Ok(true);
    }
    if let Some(name) = draw_artifact_name(catalog, token) {
        output.text(name);
        output.text(if matches!(count, TokenQuantity::Fixed(1)) {
            " token"
        } else {
            " tokens"
        });
        return Ok(true);
    }
    if is_powerstone(catalog, token) {
        output.text("Powerstone token");
        if !matches!(count, TokenQuantity::Fixed(1)) {
            output.text("s");
        }
        return Ok(true);
    }
    if is_treasure(catalog, token) {
        output.text("Treasure token");
        if !matches!(count, TokenQuantity::Fixed(1)) {
            output.text("s");
        }
        return Ok(true);
    }
    if is_blood(catalog, token) {
        output.text("Blood token");
        if !matches!(count, TokenQuantity::Fixed(1)) {
            output.text("s");
        }
        return Ok(true);
    }
    for supertype in &token.type_line.supertypes {
        let name = catalog
            .registries
            .supertypes
            .get(*supertype)
            .map(|entry| entry.external_id.as_str())
            .ok_or(RulesTextErrorKind::InvalidProgramShape("token supertype"))?;
        output.text(name.to_lowercase());
        output.text(" ");
    }
    append_token_characteristics(output, token);
    output.text("token");
    if !matches!(count, TokenQuantity::Fixed(1)) {
        output.text("s");
    }
    if let Some(loyalty) = &token.loyalty {
        output.text(" with loyalty ");
        output.token(number(loyalty.clone(), NumberStyle::Digits));
    }
    let named = !named_legendary && name_token && !token_banding::has_default_name(catalog, token);
    let bands_with_other = named && token_banding::has_bands_with_other_ability(catalog, token);
    let sentence_characteristics = token.abilities_as_sentence && !bands_with_other;
    let abilities = unnamed_abilities(catalog, token);
    if !token.keywords.is_empty() && !sentence_characteristics {
        output.text(if token.loyalty.is_some() {
            " and "
        } else {
            " with "
        });
        for (index, keyword) in token.keywords.iter().enumerate() {
            if index != 0 {
                output.text(" and ");
            }
            output.token(RulesTextToken::Keyword(*keyword, TermCase::Lowercase));
        }
    }
    if bands_with_other || (named && sentence_characteristics) {
        output.text(" named ");
        output.token(RulesTextToken::LiteralCardName(token.name));
    }
    if sentence_characteristics && (!token.keywords.is_empty() || !abilities.is_empty()) {
        output.text(if matches!(count, TokenQuantity::Fixed(1)) {
            ". It has "
        } else {
            ". They each have "
        });
        for (index, keyword) in token.keywords.iter().enumerate() {
            if index != 0 {
                output.text(" and ");
            }
            output.token(RulesTextToken::Keyword(*keyword, TermCase::Lowercase));
        }
    }
    let mut keyword_ending = false;
    if !abilities.is_empty() {
        let renderer = RulesTextRenderer::for_embedded_token(catalog, source)?;
        let report = renderer.render_current(token.name, &abilities, &[], &[]);
        if let Some(error) = report.errors.into_iter().next() {
            return Err(error.kind);
        }
        for (index, block) in report.blocks.into_iter().enumerate() {
            keyword_ending = inline_keyword::append(
                output,
                &block.tokens,
                index,
                token.keywords.len(),
                sentence_characteristics,
                bands_with_other,
            );
            if keyword_ending {
                continue;
            }
            output.text(if bands_with_other {
                if index == 0 { ". It has \"" } else { " and \"" }
            } else if sentence_characteristics {
                if index == 0 && token.keywords.is_empty() {
                    "\""
                } else {
                    " and \""
                }
            } else if index == 0 && token.keywords.is_empty() && token.loyalty.is_none() {
                " with \""
            } else {
                " and \""
            });
            let mut tokens = block.tokens;
            if token.self_reference_is_creature {
                for token in &mut tokens {
                    if let RulesTextToken::Text(text) = token {
                        *text = text.replace("this token", "this creature");
                    }
                }
            }
            let reminder = sentence_characteristics
                .then(|| token_ability_reminder(&mut tokens))
                .flatten();
            output.extend(tokens.into_iter().map(|token| match token {
                RulesTextToken::CardName(name) => RulesTextToken::LiteralCardName(name),
                token => token,
            }));
            output.text("\"");
            if let Some(reminder) = reminder {
                output.text(reminder);
            }
        }
    }
    if named && !bands_with_other && !sentence_characteristics {
        output.text(" named ");
        output.token(RulesTextToken::LiteralCardName(token.name));
    }
    if bands_with_other {
        token_banding::append_reminder(output, token.name);
    }
    Ok(
        (abilities.is_empty() || keyword_ending || (named && !sentence_characteristics))
            && !bands_with_other,
    )
}

/// The abilities that the keyword list does not name already. A token with
/// flanking has the marker that filters test and the triggered ability (rule
/// 702.25a), and its text names flanking once.
fn unnamed_abilities(
    catalog: &DefinitionCatalog,
    token: &crate::TokenDefinition,
) -> Vec<crate::AbilityDefId> {
    let marked = catalog
        .registries
        .keywords
        .id_for("Flanking")
        .is_some_and(|flanking| token.keywords.contains(&flanking));
    token
        .abilities
        .iter()
        .copied()
        .filter(|id| {
            !marked
                || !catalog
                    .ability(*id)
                    .is_some_and(|ability| crate::flanking::is_flanking(catalog, ability))
        })
        .collect()
}

fn draw_artifact_name(
    catalog: &DefinitionCatalog,
    token: &crate::TokenDefinition,
) -> Option<&'static str> {
    use crate::{
        ActivationAuthority, ActivationSourceDisposition, ActivationTiming, ActivationTracking,
        AdditionalCostDefinition, ManaSymbol,
    };
    use vizier_rules::ProposalKind;

    if token.type_line.card_types != [catalog.registries.card_types.id_for("Artifact")?]
        || !token.type_line.supertypes.is_empty()
        || token.colors != crate::ColorSet::default()
        || token.power.is_some()
        || token.toughness.is_some()
        || !token.keywords.is_empty()
    {
        return None;
    }
    let [ability_id] = token.abilities.as_slice() else {
        return None;
    };
    let ability = catalog.ability(*ability_id)?;
    let activation = ability.activation.as_ref()?;
    let cost = catalog.cost(activation.mana_cost?)?;
    if activation.source_disposition != ActivationSourceDisposition::Sacrifice
        || activation.timing != ActivationTiming::Any
        || activation.authority != ActivationAuthority::Controller
        || activation.tracking != ActivationTracking::None
        || !activation.conditions.is_empty()
        || activation.untaps_source
    {
        return None;
    }
    let subtype = match (
        cost.symbols.as_slice(),
        activation.taps_source,
        ability.additional_costs.as_slice(),
    ) {
        ([ManaSymbol::Generic(2)], false, []) => "Clue",
        ([ManaSymbol::Generic(1)], true, [AdditionalCostDefinition::DiscardChosenCard]) => "Blood",
        _ => return None,
    };
    if !named_after_subtype(catalog, token, subtype)
        || token.type_line.subtypes != [catalog.registries.subtypes.id_for(subtype)?]
    {
        return None;
    }
    let program = super::resolution_program(catalog, ability).ok()?;
    let decoder = super::super::decode::ProgramDecoder::new(program).ok()?;
    let [player, count] = decoder.proposal(ProposalKind::Draw).ok()? else {
        return None;
    };
    decoder.require_player_parameter(*player).ok()?;
    (decoder.integer(*count).ok() == Some(1)).then_some(subtype)
}

/// Whether the token has the name that rule 111.4 derives from this subtype.
fn named_after_subtype(
    catalog: &DefinitionCatalog,
    token: &crate::TokenDefinition,
    subtype: &str,
) -> bool {
    catalog
        .registries
        .card_names
        .id_for(&format!("{subtype} Token"))
        == Some(token.name)
}

fn is_treasure(catalog: &DefinitionCatalog, token: &crate::TokenDefinition) -> bool {
    named_after_subtype(catalog, token, "Treasure")
        && catalog
            .registries
            .subtypes
            .id_for("Treasure")
            .is_some_and(|subtype| token.type_line.subtypes == [subtype])
        && catalog
            .registries
            .card_types
            .id_for("Artifact")
            .is_some_and(|artifact| token.type_line.card_types == [artifact])
        && token.power.is_none()
        && token.toughness.is_none()
        && token.abilities.len() == 1
        && token.keywords.is_empty()
}

fn is_blood(catalog: &DefinitionCatalog, token: &crate::TokenDefinition) -> bool {
    let Some(artifact) = catalog.registries.card_types.id_for("Artifact") else {
        return false;
    };
    let Some(blood) = catalog.registries.subtypes.id_for("Blood") else {
        return false;
    };
    let [ability] = token.abilities.as_slice() else {
        return false;
    };
    let Some(ability) = catalog.ability(*ability) else {
        return false;
    };
    let Some(activation) = ability.activation.as_ref() else {
        return false;
    };
    let Some(cost) = activation.mana_cost.and_then(|id| catalog.cost(id)) else {
        return false;
    };
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    named_after_subtype(catalog, token, "Blood")
        && token.type_line.card_types == [artifact]
        && token.type_line.subtypes == [blood]
        && token.type_line.supertypes.is_empty()
        && token.colors.bits() == 0
        && token.transform_into.is_none()
        && token.power.is_none()
        && token.toughness.is_none()
        && token.keywords.is_empty()
        && activation.taps_source
        && !activation.is_mana_ability
        && activation.timing == crate::ActivationTiming::Any
        && activation.authority == crate::ActivationAuthority::Controller
        && activation.tracking == crate::ActivationTracking::None
        && activation.conditions.is_empty()
        && activation.source_counter_cost.is_none()
        && activation.dynamic_mana_cost.is_none()
        && activation.variable_mana_cost_counter.is_none()
        && activation.source_disposition == crate::ActivationSourceDisposition::Sacrifice
        && cost.symbols == [crate::ManaSymbol::Generic(1)]
        && ability.targets.is_empty()
        && ability.additional_costs == [crate::AdditionalCostDefinition::DiscardChosenCard]
        && *program
            == vizier_content_text::draw_program(
                vizier_content_text::IntegerOperand::Constant(1),
                None,
            )
}

fn token_ability_reminder(tokens: &mut [RulesTextToken]) -> Option<String> {
    let RulesTextToken::Text(text) = tokens.last_mut()? else {
        return None;
    };
    let reminder_start = text.rfind(". (")? + 1;
    Some(text.split_off(reminder_start))
}

fn is_powerstone(catalog: &DefinitionCatalog, token: &crate::TokenDefinition) -> bool {
    let Some(artifact) = catalog.registries.card_types.id_for("Artifact") else {
        return false;
    };
    named_after_subtype(catalog, token, "Powerstone")
        && catalog
            .registries
            .subtypes
            .id_for("Powerstone")
            .is_some_and(|subtype| token.type_line.subtypes == [subtype])
        && token.type_line.card_types == [artifact]
        && token.power.is_none()
        && token.toughness.is_none()
        && token.keywords.is_empty()
        && token.abilities.len() == 1
        && catalog
            .ability(token.abilities[0])
            .and_then(|ability| ability.activation.as_ref())
            .is_some_and(|activation| {
                activation.taps_source
                    && activation.is_mana_ability
                    && activation.source_disposition == crate::ActivationSourceDisposition::None
                    && activation.mana_spend_restrictions
                        == crate::ManaSpendRestrictionDefinition::cast_card_type_or_non_spell_costs(
                            artifact,
                        )
            })
}
