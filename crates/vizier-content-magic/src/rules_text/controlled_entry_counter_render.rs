//! Render a fixed counter proposal after a typed controlled battlefield entry.

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, CounterKind, DefinitionCatalog,
    SourceTapCondition, TargetPredicate, TermCase, TriggerControllerScope, TriggerDefinition,
    TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};

use super::fragments::{
    TokenBuilder, append_card_type_list, counter_indefinite_article, indefinite_article_for_text,
    number, source_subject,
};
use super::misc_render::resolution_program;
use super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    ability_word: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !crate::ability_contract::unstaged_metadata(ability) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "fixed controlled entry counters",
        ));
    }
    let mut output = TokenBuilder::default();
    append_prefix(&mut output, catalog, ability, ability_word)?;
    output.text(", ");
    let invalid = || RulesTextErrorKind::InvalidProgramShape("fixed controlled entry counters");
    if ability.targets.is_empty() {
        append_source_placement(&mut output, catalog, face, ability).ok_or_else(invalid)?;
    } else {
        output.extend(super::entry_target_counter_render::render_effect(
            catalog, face, ability,
        )?);
    }
    Ok(output.finish())
}

pub(super) fn append_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    ability_word: &str,
) -> Result<(), RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("controlled permanent entry");
    let trigger = plain_zone_trigger(ability).ok_or_else(invalid)?;
    if trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
    {
        return Err(invalid());
    }
    output.text(ability_word);
    output.text("Whenever ");
    append_observed_permanent(
        output,
        catalog,
        trigger.object_filter.as_ref().ok_or_else(invalid)?,
        trigger.exclude_source,
    )
    .ok_or_else(invalid)?;
    output.text(" you control enters");
    Ok(())
}

pub(super) fn append_draw_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    group: bool,
) -> Result<(), RulesTextErrorKind> {
    use crate::{TargetComparison, TargetNumericValue, TargetObjectRole};

    let invalid = || RulesTextErrorKind::InvalidProgramShape("controlled permanent entry group");
    let trigger = plain_zone_trigger(ability).ok_or_else(invalid)?;
    if trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
    {
        return Err(invalid());
    }
    let filter = trigger.object_filter.as_ref().ok_or_else(invalid)?;
    let (subject, comparison) = match filter {
        TargetPredicate::ObjectNumericComparison(comparison)
            if comparison.role == TargetObjectRole::Permanent
                && comparison.required_types.len() == 1 =>
        {
            let subject = catalog
                .registries
                .card_types
                .get(comparison.required_types[0])
                .ok_or_else(invalid)?
                .external_id
                .to_ascii_lowercase();
            (subject, Some(comparison))
        }
        TargetPredicate::PermanentTypes(types) if group => {
            let [kind] = types.as_slice() else {
                return Err(invalid());
            };
            let subject = catalog
                .registries
                .card_types
                .get(*kind)
                .ok_or_else(invalid)?
                .external_id
                .to_ascii_lowercase();
            (subject, None)
        }
        TargetPredicate::PermanentSubtypes(subtypes) if group => {
            let [subtype] = subtypes.as_slice() else {
                return Err(invalid());
            };
            let term = catalog
                .registries
                .subtypes
                .get(*subtype)
                .ok_or_else(invalid)?;
            (term.external_id.clone(), None)
        }
        _ if !group => return append_prefix(output, catalog, ability, ""),
        _ => return Err(invalid()),
    };
    output.text("Whenever ");
    output.text(match (group, trigger.exclude_source) {
        (true, true) => "one or more other ",
        (true, false) => "one or more ",
        (false, true) => "another ",
        (false, false) => indefinite_article_for_text(&subject),
    });
    output.text(if group {
        super::subtype_plural::plural(&subject)
    } else {
        subject
    });
    output.text(" you control");
    if let Some(comparison) = comparison {
        output.text(match comparison.value {
            TargetNumericValue::ManaValue => " with mana value ",
            TargetNumericValue::Power => " with power ",
            TargetNumericValue::Toughness => " with toughness ",
            TargetNumericValue::Counter(_) => return Err(invalid()),
        });
        if comparison.comparison == TargetComparison::LessThan {
            output.text("less than ");
        }
        let crate::NumberExpr::Constant(amount) = comparison.operand else {
            return Err(invalid());
        };
        output.token(number(amount, NumberStyle::Digits));
        output.text(match comparison.comparison {
            TargetComparison::LessThanOrEqual => " or less",
            TargetComparison::GreaterThanOrEqual => " or greater",
            TargetComparison::Equal | TargetComparison::LessThan => "",
        });
    }
    output.text(if group { " enter" } else { " enters" });
    Ok(())
}

pub(super) fn plain_zone_counter_trigger(
    ability: &AbilityDefinition,
) -> Option<&TriggerDefinition> {
    crate::ability_contract::unstaged_metadata(ability)
        .then(|| plain_zone_trigger(ability))
        .flatten()
}

fn plain_zone_trigger(ability: &AbilityDefinition) -> Option<&TriggerDefinition> {
    let trigger = ability.trigger.as_deref()?;
    (ability.kind == AbilityKind::Triggered
        && ability.programs.continuous.is_empty()
        && trigger.event == TriggerEventKind::ZoneChange
        && trigger.subject == TriggerSubject::Any
        && trigger.source_tap_condition == SourceTapCondition::Any
        && trigger.step.is_none()
        && trigger.condition_program.is_none()
        && trigger.observation_condition.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.additional_events.is_empty()
        && trigger.captures.is_empty())
    .then_some(trigger)
}

pub(super) fn append_observed_permanent(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    filter: &TargetPredicate,
    another: bool,
) -> Option<()> {
    let article = |name| {
        if another {
            "another "
        } else {
            indefinite_article_for_text(name)
        }
    };
    match filter {
        TargetPredicate::Permanent => {
            output.text(article("permanent"));
            output.text("permanent");
        }
        TargetPredicate::PermanentTypes(types) => {
            output.text(article(
                &catalog
                    .registries
                    .card_types
                    .get(*types.first()?)?
                    .external_id,
            ));
            append_card_type_list(output, types, "or");
        }
        TargetPredicate::PermanentTypeColors { card_types, colors } => {
            let ([kind], [color]) = (card_types.as_slice(), colors.as_slice()) else {
                return None;
            };
            let name = super::vocabulary::color_name(*color);
            output.text(article(name));
            output.text(name);
            output.text(" ");
            output.token(RulesTextToken::CardType(*kind, TermCase::Lowercase));
        }
        TargetPredicate::PermanentSubtypes(subtypes) => {
            output.text(article(
                &catalog
                    .registries
                    .subtypes
                    .get(*subtypes.first()?)?
                    .external_id,
            ));
            for (index, subtype) in subtypes.iter().enumerate() {
                if index != 0 {
                    output.text(if index + 1 == subtypes.len() {
                        if subtypes.len() == 2 { " or " } else { ", or " }
                    } else {
                        ", "
                    });
                }
                output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
            }
        }
        _ => return None,
    }
    Some(())
}

pub(super) fn append_source_placement(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Option<()> {
    let program = resolution_program(catalog, ability).ok()?;
    let [source] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstInt {
            out: count,
            value: amount,
        },
        Operation::ConstInt {
            out: kind,
            value: tag,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if *amount <= 0
        || program.kind != ProgramKind::TriggerResolution
        || source.value_type != ValueType::Target
        || !program.captures.is_empty()
        || inputs.as_slice() != [*source, *kind, *count]
    {
        return None;
    }
    let counter = CounterKind::from_runtime_tag(*tag)?;
    output.text("put ");
    if *amount == 1 {
        output.text(counter_indefinite_article(counter));
    } else {
        output.token(number(*amount, NumberStyle::Word));
        output.text(" ");
    }
    output.token(RulesTextToken::Counter(counter));
    output.text(if *amount == 1 { " on " } else { "s on " });
    output.extend(source_subject(catalog, face, ability, false));
    output.text(".");
    Some(())
}
