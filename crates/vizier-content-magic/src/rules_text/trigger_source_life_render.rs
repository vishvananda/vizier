use vizier_rules::{ProposalKind, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, NumberExpr,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{TokenBuilder, object_subject};
use super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

pub(crate) fn render_source_life_change_trigger(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source life trigger",
        ))?;
    let entering = matches!(trigger.from_zone, None | Some(AbilityZone::Graveyard))
        && trigger.to_zone == Some(AbilityZone::Battlefield)
        && trigger.object_filter.is_none();
    let leaving = trigger.from_zone == Some(AbilityZone::Battlefield)
        && trigger.to_zone.is_none()
        && trigger.object_filter.is_none();
    if trigger.event != TriggerEventKind::ZoneChange
        || (!entering && !leaving)
        || trigger.source_tap_condition != SourceTapCondition::Any
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::Source
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source life trigger axes",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source life trigger resolution",
        ))?;
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(
        if entering && trigger.from_zone == Some(AbilityZone::Graveyard) {
            " enters from a graveyard, you "
        } else if entering {
            " enters, you "
        } else {
            " leaves the battlefield, you "
        },
    );
    if entering
        && let Some(amount) = super::super::object_count_render::life_gain(catalog, program, false)
    {
        output.text("gain ");
        amount.append_life(&mut output, catalog);
        return Ok(output.finish());
    }
    let decoder = ProgramDecoder::new(program)?;
    let [player, amount] = decoder.proposal(ProposalKind::LifeChange)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source life trigger proposal",
        ));
    };
    let [parameter] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source life trigger parameter",
        ));
    };
    if *player != *parameter || parameter.value_type != ValueType::Player {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source life trigger recipient",
        ));
    }
    let NumberExpr::Constant(value) = decoder.number(*amount)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source life trigger amount",
        ));
    };
    let (verb, value) = if entering && value > 0 {
        ("gain", value)
    } else if value < 0 {
        (
            "lose",
            value
                .checked_neg()
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "source life trigger amount",
                ))?,
        )
    } else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source life trigger direction",
        ));
    };
    output.text(verb);
    output.text(" ");
    output.token(number(NumberExpr::Constant(value)));
    output.text(" life.");
    Ok(output.finish())
}

fn number(expression: NumberExpr) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression,
        style: NumberStyle::Digits,
    })
}
