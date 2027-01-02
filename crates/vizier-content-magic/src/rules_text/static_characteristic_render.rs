use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, CharacteristicCount, CharacteristicExpression,
    DefinitionCatalog, PermanentSetCondition, SourceControllerTurnScope, StaticContribution,
    StaticOperation, decode_static_operation,
};

use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render_characteristic_contributions(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if ability.static_contributions.len() < 2 {
        return Ok(None);
    }
    let mut output = Vec::new();
    for contribution in &ability.static_contributions {
        let program = catalog.program(contribution.program).ok_or(
            RulesTextErrorKind::InvalidProgramShape(
                "registered characteristic contribution program",
            ),
        )?;
        let Ok(StaticOperation::DefinePowerToughness { power, toughness }) =
            decode_static_operation(program)
        else {
            return Ok(None);
        };
        if !output.is_empty() {
            output.push(RulesTextToken::Text(" ".to_owned()));
        }
        output.extend(render_characteristic_operation(
            face,
            ability,
            Some(contribution),
            power.as_ref(),
            toughness.as_ref(),
        )?);
    }
    Ok(Some(output))
}

pub(super) fn render_characteristic_operation(
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    contribution: Option<&StaticContribution>,
    power: Option<&CharacteristicExpression>,
    toughness: Option<&CharacteristicExpression>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut tokens = if let Some(condition) =
        contribution.and_then(|value| value.condition.as_ref())
    {
        render_conditional_characteristic_definition(face, ability, power, toughness, condition)?
    } else {
        render_characteristic_definition(face, ability, power, toughness)
    };
    if [power, toughness].into_iter().flatten().any(|value| {
        matches!(
            value,
            CharacteristicExpression::Count(CharacteristicCount::SourceControllerColors)
        )
    }) {
        tokens.insert(0, RulesTextToken::Text("Vivid — ".to_owned()));
    }
    Ok(tokens)
}

pub(super) fn render_conditional_characteristic_definition(
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    power: Option<&CharacteristicExpression>,
    toughness: Option<&CharacteristicExpression>,
    condition: &PermanentSetCondition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    match condition.predicate.source_controller_turn {
        Some(SourceControllerTurnScope::ActivePlayer) => output.text("During your turn, "),
        Some(SourceControllerTurnScope::NonActivePlayer) => {
            output.text("During turns other than yours, ");
        }
        None => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "turn-scoped characteristic definition",
            ));
        }
    }
    output.extend(render_characteristic_definition(
        face, ability, power, toughness,
    ));
    Ok(output.finish())
}

pub(super) fn render_characteristic_definition(
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    power: Option<&CharacteristicExpression>,
    toughness: Option<&CharacteristicExpression>,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    let name = face.card_name;
    let subject = if ability
        .traits
        .contains(&AbilityTrait::ShortCardNameSelfReference)
    {
        RulesTextToken::ShortCardName(name)
    } else {
        RulesTextToken::CardName(name)
    };
    if power.is_some_and(expression_uses_attacking_forest_count)
        || toughness.is_some_and(expression_uses_attacking_forest_count)
    {
        output.text("As long as ");
        output.token(subject.clone());
        output.text(" isn't attacking, its ");
        render_definition_values(
            &mut output,
            name,
            power,
            toughness,
            ForestCountSubject::Controller,
        );
        output.text(". As long as ");
        output.token(subject.clone());
        output.text(" is attacking, its ");
        render_definition_values(
            &mut output,
            name,
            power,
            toughness,
            ForestCountSubject::DefendingPlayer,
        );
        output.text(".");
        return output.finish();
    }
    output.token(subject.clone());
    output.text("'s ");
    render_definition_values(
        &mut output,
        name,
        power,
        toughness,
        ForestCountSubject::Controller,
    );
    output.text(".");
    output.finish()
}

fn render_definition_values(
    output: &mut TokenBuilder,
    name: crate::CardNameId,
    power: Option<&CharacteristicExpression>,
    toughness: Option<&CharacteristicExpression>,
    forest_subject: ForestCountSubject,
) {
    match (power, toughness) {
        (Some(power), Some(toughness)) if power == toughness => {
            output.text(if matches!(power, CharacteristicExpression::Constant(_)) {
                "power and toughness are each "
            } else {
                "power and toughness are each equal to "
            });
            render_expression(output, name, power, forest_subject);
        }
        (Some(power), Some(toughness)) => {
            output.text("power is equal to ");
            render_expression(output, name, power, forest_subject);
            output.text(" and its toughness is equal to ");
            render_expression_relative(output, name, toughness, power, forest_subject);
        }
        (Some(power), None) => {
            output.text("power is equal to ");
            render_expression(output, name, power, forest_subject);
        }
        (None, Some(toughness)) => {
            output.text("toughness is equal to ");
            render_expression(output, name, toughness, forest_subject);
        }
        (None, None) => unreachable!("a characteristic definition has at least one axis"),
    }
}

fn render_expression_relative(
    output: &mut TokenBuilder,
    name: crate::CardNameId,
    expression: &CharacteristicExpression,
    antecedent: &CharacteristicExpression,
    forest_subject: ForestCountSubject,
) {
    if expression == antecedent {
        output.text("that number");
        return;
    }
    match expression {
        CharacteristicExpression::Add(left, right) => {
            render_expression_relative(output, name, left, antecedent, forest_subject);
            output.text(" plus ");
            render_expression_relative(output, name, right, antecedent, forest_subject);
        }
        CharacteristicExpression::Subtract(left, right) => {
            render_expression_relative(output, name, left, antecedent, forest_subject);
            output.text(" minus ");
            render_expression_relative(output, name, right, antecedent, forest_subject);
        }
        _ => render_expression(output, name, expression, forest_subject),
    }
}

fn render_expression(
    output: &mut TokenBuilder,
    name: crate::CardNameId,
    expression: &CharacteristicExpression,
    forest_subject: ForestCountSubject,
) {
    match expression {
        CharacteristicExpression::Constant(value) => output.text(value.to_string()),
        CharacteristicExpression::Count(count) => {
            render_count(output, name, *count, forest_subject);
        }
        CharacteristicExpression::OtherBattlefieldSubtype(subtype) => {
            output.text("the number of other ");
            output.text(subtype);
            output.text("s on the battlefield");
        }
        CharacteristicExpression::StoredInteger { .. } => output.text("the last chosen number"),
        CharacteristicExpression::EntryLifePaid => output.text("the life paid as it entered"),
        CharacteristicExpression::Add(left, right) => {
            render_expression(output, name, left, forest_subject);
            output.text(" plus ");
            render_expression(output, name, right, forest_subject);
        }
        CharacteristicExpression::Subtract(left, right) => {
            render_expression(output, name, left, forest_subject);
            output.text(" minus ");
            render_expression(output, name, right, forest_subject);
        }
    }
}

fn expression_uses_attacking_forest_count(expression: &CharacteristicExpression) -> bool {
    match expression {
        CharacteristicExpression::Constant(_)
        | CharacteristicExpression::OtherBattlefieldSubtype(_)
        | CharacteristicExpression::StoredInteger { .. }
        | CharacteristicExpression::EntryLifePaid => false,
        CharacteristicExpression::Count(count) => {
            *count == CharacteristicCount::SourceControllerOrAttackingDefenderForests
        }
        CharacteristicExpression::Add(left, right)
        | CharacteristicExpression::Subtract(left, right) => {
            expression_uses_attacking_forest_count(left)
                || expression_uses_attacking_forest_count(right)
        }
    }
}

#[derive(Clone, Copy)]
enum ForestCountSubject {
    Controller,
    DefendingPlayer,
}

fn render_count(
    output: &mut TokenBuilder,
    name: crate::CardNameId,
    count: CharacteristicCount,
    forest_subject: ForestCountSubject,
) {
    output.text("the number of ");
    match count {
        CharacteristicCount::OwnManaSymbols(color) => {
            output.text(format!(
                "{} mana symbols in its mana cost",
                super::chroma_render::color_name(color)
            ));
        }
        CharacteristicCount::ControllerGraveyardManaSymbols(color) => {
            output.text(format!(
                "{} mana symbols in the mana costs of cards in your graveyard",
                super::chroma_render::color_name(color)
            ));
        }
        CharacteristicCount::ControllerPermanentManaSymbols(color) => {
            output.text(format!(
                "{} mana symbols in the mana costs of permanents you control",
                super::chroma_render::color_name(color)
            ));
        }
        CharacteristicCount::CraftedMaterialColor(color) => {
            let color = match color {
                crate::ManaColor::White => "white",
                crate::ManaColor::Blue => "blue",
                crate::ManaColor::Black => "black",
                crate::ManaColor::Red => "red",
                crate::ManaColor::Green => "green",
                crate::ManaColor::Colorless => "colorless",
            };
            output.text(format!(
                "{color} colors among the exiled cards used to craft it"
            ));
        }
        CharacteristicCount::SourceControllerColors => {
            output.text("colors among permanents you control");
        }
        CharacteristicCount::SourceControllerMonocolor(color) => {
            output.text(format!(
                "{} colors among monocolored permanents you control",
                super::chroma_render::color_name(color)
            ));
        }
        CharacteristicCount::SourceControllerColor(color) => {
            output.text(format!(
                "{} among permanents you control",
                match color {
                    crate::ManaColor::White => "white",
                    crate::ManaColor::Blue => "blue",
                    crate::ManaColor::Black => "black",
                    crate::ManaColor::Red => "red",
                    crate::ManaColor::Green => "green",
                    crate::ManaColor::Colorless => "colorless",
                }
            ));
        }
        CharacteristicCount::CraftedMaterialColors => {
            output.text("colors among the exiled cards used to craft it");
        }
        CharacteristicCount::BattlefieldCreaturesNamedSource => {
            output.text("creatures named ");
            output.token(RulesTextToken::CardName(name));
            output.text(" on the battlefield");
        }
        CharacteristicCount::SourceControllerCreatures => output.text("creatures you control"),
        CharacteristicCount::SourceControllerNonWallCreatures => {
            output.text("non-Wall creatures you control");
        }
        CharacteristicCount::SourceControllerSwamps => output.text("Swamps you control"),
        CharacteristicCount::SourceControllerLands => output.text("lands you control"),
        CharacteristicCount::SourceControllerForests => output.text("Forests you control"),
        CharacteristicCount::SourceControllerSnowLands => output.text("snow lands you control"),
        CharacteristicCount::SourceControllerBasicLandTypes => {
            output.text("basic land types among lands you control");
        }
        CharacteristicCount::SourceControllerOrAttackingDefenderForests => {
            output.text(match forest_subject {
                ForestCountSubject::Controller => "Forests you control",
                ForestCountSubject::DefendingPlayer => "Forests defending player controls",
            });
        }
        CharacteristicCount::SourceControllerArtifacts => output.text("artifacts you control"),
        CharacteristicCount::SourceControllerEnchantments => {
            output.text("enchantments you control");
        }
        CharacteristicCount::OpponentsArtifacts => output.text("artifacts your opponents control"),
        CharacteristicCount::ChosenPlayerCreatures => {
            output.text("creatures the chosen player controls");
        }
        CharacteristicCount::AllGraveyardCreatureCards => {
            output.text("creature cards in all graveyards");
        }
        CharacteristicCount::AllGraveyardArtifactCards => {
            output.text("artifact cards in all graveyards");
        }
        CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards => {
            output.text("instant and/or sorcery cards in your graveyard");
        }
        CharacteristicCount::SourceControllerGraveyardCreatureCards => {
            output.text("creature cards in your graveyard");
        }
        CharacteristicCount::SourceControllerGraveyardCards => {
            output.text("cards in your graveyard");
        }
        CharacteristicCount::AllGraveyardCards => output.text("cards in all graveyards"),
        CharacteristicCount::AllGraveyardCardTypes => {
            output.text("card types among cards in all graveyards");
        }
        CharacteristicCount::OpponentsSwamps => output.text("Swamps your opponents control"),
        CharacteristicCount::OpponentsWhiteNontokenPermanentsAndGraveyardCards => {
            output.text(
                "white nontoken permanents your opponents control plus white cards in their graveyards",
            );
        }
        CharacteristicCount::ActivePlayerChosenColorNontokenPermanents => {
            output.text("nontoken permanents of the chosen color that player controls");
        }
        CharacteristicCount::ManaSpentToCast => output.text("mana spent to cast it"),
        CharacteristicCount::SourceControllerHandSize => output.text("cards in your hand"),
        CharacteristicCount::AttachedAurasAndEquipment => {
            output.text("Auras and Equipment attached to it");
        }
        CharacteristicCount::OtherCreaturesSharingCreatureType => {
            output.text("other creature on the battlefield that shares a creature type with it");
        }
        CharacteristicCount::OtherControlledCreaturesSharingName => {
            output.text("other creature you control with the same name as it");
        }
        CharacteristicCount::AttachedEquipment => {
            output.text("Equipment attached to it");
        }
        CharacteristicCount::OwnColors => output.text("of its colors"),
        CharacteristicCount::OwnBushidoValue => output.text("points of bushido it has"),
    }
}
