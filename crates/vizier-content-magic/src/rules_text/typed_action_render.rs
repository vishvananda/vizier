use crate::{
    AbilityDefId, AbilityDefinition, AbilitySource, AbilityTrait, AbilityZone, DefinitionCatalog,
    ManaKind, ManaSymbol, NumberExpr, TargetPredicate, TriggerControllerScope, TriggerEventKind,
    TriggerSubject,
};
use vizier_rules::{ActionKind, HandShufflePlayers, ProgramKind, hand_shuffle_players};

use super::decode_support::operations_contain_action;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, source_subject,
};
use super::token::{
    NumberStyle, NumberToken, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind,
    RulesTextToken,
};

const CONTROLLER_SHUFFLE: &str =
    "shuffle the cards from your hand into your library, then draw that many cards.";

pub(super) fn render_hand_shuffle_then_draw(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    match hand_shuffle_players(resolution_program(catalog, ability)?) {
        Some(HandShufflePlayers::All) => {
            if ability.activation.is_some() {
                output.extend(ability_activation_prefix(catalog, face, ability)?);
            }
            output.text("Each player shuffles the cards from their hand into their library, then draws that many cards.");
            if let Some(activation) = &ability.activation {
                output.extend(activation_suffix(catalog, face, activation));
            }
        }
        Some(HandShufflePlayers::AbilityController) => {
            let event = controller_shuffle_event(catalog, ability).ok_or(
                RulesTextErrorKind::InvalidProgramShape("source hand shuffle trigger"),
            )?;
            output.text("When ");
            output.extend(source_subject(catalog, face, ability, false));
            output.text(event);
            output.text(", ");
            output.text(CONTROLLER_SHUFFLE);
        }
        None => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "hand shuffle then draw program",
            ));
        }
    }
    Ok(output.finish())
}

pub(super) fn render_hand_shuffle_entry_or_death(
    renderer: &super::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    ability_ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let [entry, death] = ability_ids else {
        return Ok(None);
    };
    let entry = catalog
        .ability(*entry)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let death = catalog
        .ability(*death)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    if entry.owner != death.owner
        || controller_shuffle_event(catalog, entry) != Some(" enters")
        || controller_shuffle_event(catalog, death) != Some(" dies")
    {
        return Ok(None);
    }
    let face = renderer
        .ability_source(entry.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(source_subject(catalog, face, entry, false));
    output.text(" enters or dies, ");
    output.text(CONTROLLER_SHUFFLE);
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ability_ids.to_vec()),
        tokens: output.finish(),
    }))
}

fn controller_shuffle_event(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<&'static str> {
    let program = resolution_program(catalog, ability).ok()?;
    if program.kind != ProgramKind::TriggerResolution
        || hand_shuffle_players(program) != Some(HandShufflePlayers::AbilityController)
    {
        return None;
    }
    let trigger = ability.trigger.as_ref()?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.object_filter.is_some()
        || !trigger.additional_events.is_empty()
    {
        return None;
    }
    match (trigger.from_zone, trigger.to_zone) {
        (None, Some(AbilityZone::Battlefield)) => Some(" enters"),
        (Some(AbilityZone::Battlefield), Some(AbilityZone::Graveyard)) => Some(" dies"),
        _ => None,
    }
}

pub(super) fn render_upkeep_basic_land_search(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let choice = ability.resolution_object_choice.as_ref().ok_or(
        RulesTextErrorKind::InvalidProgramShape("basic land search choice"),
    )?;
    if choice.minimum != 0
        || choice.maximum == 0
        || !choice.reveal
        || !ability.traits.contains(&AbilityTrait::OptionalResolution)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional bounded basic land search",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    if !matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) || !operations_contain_action(&program.operations, ActionKind::SearchRegion)
        || !operations_contain_action(&program.operations, ActionKind::ShuffleLibrary)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "basic land trigger resolution program",
        ));
    }
    let condition = ability
        .programs
        .condition
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "opponent-land intervening condition",
        ))?;
    if condition.kind != ProgramKind::TriggerCondition {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "opponent-land trigger condition program",
        ));
    }
    let selection = if choice.maximum == 1 {
        " basic land card, reveal it, put it into your hand, then shuffle."
    } else {
        " basic land cards, reveal them, put them into your hand, then shuffle."
    };
    Ok(vec![
        RulesTextToken::Text("At the beginning of your upkeep, if an opponent controls more lands than you, you may search your library for up to ".to_owned()),
        RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(i64::from(choice.maximum)),
            style: NumberStyle::Word,
        }),
        RulesTextToken::Text(selection.to_owned()),
    ])
}

pub(super) fn render_tap_target_for_mana_value(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one untapped creature target",
        ));
    };
    if target.predicate
        != TargetPredicate::UntappedCreatureControlledBy(
            crate::TargetControllerRelation::SourceController,
        )
        || target.minimum != 1
        || target.maximum != 1
        || !target.distinct
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "untapped creature target",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    if !operations_contain_action(&program.operations, ActionKind::TapTargetForManaValue) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "tap-for-mana-value action",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Tap target untapped creature you control. If you do, add an amount of ");
    output.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(
        ManaKind::Colorless,
    )));
    output.text(" equal to that creature's mana value.");
    Ok(output.finish())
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
            "resolution program",
        ))
}
