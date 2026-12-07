//! Render one-shot, locked characteristic bundles from their typed programs.
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject, target_phrase,
};
use super::token::TermCase;
use super::{RulesTextErrorKind as Error, RulesTextRenderer, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, StaticOperation as Part,
    decode_static_operation,
};
use vizier_rules::{ActionKind, DurationKind, Operation, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, Error> {
    let invalid = || Error::InvalidProgramShape("locked characteristic bundle");
    let program = catalog
        .program(ability.programs.resolution.ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    let (source, condition, duration) = resolution(program).ok_or_else(invalid)?;
    let parts = ability
        .programs
        .continuous
        .iter()
        .map(|id| {
            decode_static_operation(catalog.program(*id).ok_or_else(invalid)?)
                .map_err(|_| invalid())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut out = TokenBuilder::default();
    out.extend(ability_activation_prefix(catalog, face, ability)?);
    if let Some(subtype) = condition {
        out.text("If ");
        out.extend(object_subject(catalog, face, false));
        out.text(format!(" is a {subtype}, it"));
    } else if source {
        out.extend(object_subject(catalog, face, true));
    } else {
        out.text("Target ");
        out.extend(target_phrase(
            catalog,
            ability.targets.first().ok_or_else(invalid)?,
        )?);
    }
    if let [
        Part::GrantSupertype {
            supertype: crate::Supertype::Legendary,
            ..
        },
        extra @ ..,
        Part::SetCardName(hash),
        Part::SetConstantBasePowerToughness { power, toughness },
        Part::GrantAbility {
            ordinal,
            independent: false,
            only_if_no_rampage: false,
        },
    ] = parts.as_slice()
    {
        (source
            && duration == DurationKind::Permanent
            && (extra.is_empty()
                || matches!(
                    extra,
                    [Part::ChangeCapturedCardTypes {
                        target_capture: 0,
                        card_types: [Some(crate::PermanentType::Creature), None, None, None],
                        subtype: None,
                        type_change: crate::CardTypeChangeMode::RetainExisting,
                    }]
                )))
        .then_some(())
        .ok_or_else(invalid)?;
        let (_, name) = crate::card_name_by_semantic_hash(catalog, *hash).ok_or_else(invalid)?;
        let granted = catalog
            .ability(
                catalog
                    .ability_on_owner(ability.owner, *ordinal)
                    .ok_or_else(invalid)?,
            )
            .ok_or_else(invalid)?;
        out.text(format!(" becomes a legendary creature named {name}, it has base power and toughness {power}/{toughness}, and it gains \""));
        out.extend(
            RulesTextRenderer::for_embedded_token(catalog, face)?
                .render_ability(granted)?
                .tokens,
        );
        out.text("\"");
    } else {
        render_creature(&mut out, &parts, source, &duration)?;
    }
    out.extend(activation_suffix(
        catalog,
        face,
        super::complex_render::activation(ability)?,
    ));
    Ok(out.finish())
}

fn render_creature(
    out: &mut TokenBuilder,
    parts: &[Part],
    source: bool,
    duration: &DurationKind,
) -> Result<(), Error> {
    let invalid = || Error::InvalidProgramShape("characteristic creature description");
    let mut subtypes = Vec::new();
    let mut rest = parts;
    while let [
        Part::ChangeCapturedCardTypes {
            subtype: Some(subtype),
            ..
        },
        tail @ ..,
    ] = rest
    {
        subtypes.push(*subtype);
        rest = tail;
    }
    (!subtypes.is_empty()).then_some(()).ok_or_else(invalid)?;
    let color = if let [Part::SetColorSet(mask), tail @ ..] = rest {
        rest = tail;
        Some(crate::ManaColor::from_runtime_bit(*mask).ok_or_else(invalid)?)
    } else {
        None
    };
    let [
        Part::SetConstantBasePowerToughness { power, toughness },
        Part::GrantKeyword { keyword, .. },
    ] = rest
    else {
        return Err(invalid());
    };
    if let Some(color) = color {
        (!source && *duration == DurationKind::WhileSourceRemainsTapped)
            .then_some(())
            .ok_or_else(invalid)?;
        out.text(format!(" becomes a {power}/{toughness} "));
        out.token(RulesTextToken::Color(color, TermCase::Lowercase));
        out.text(format!(
            " {} creature with {} for as long as this creature remains tapped. It's still a land.",
            subtypes.join(" "),
            keyword.oracle_name().to_lowercase()
        ));
    } else {
        (source && *duration == DurationKind::Permanent)
            .then_some(())
            .ok_or_else(invalid)?;
        out.text(format!(
            " becomes a {} with base power and toughness {power}/{toughness} and gains {}.",
            subtypes.join(" "),
            keyword.oracle_name().to_lowercase()
        ));
    }
    Ok(())
}

fn resolution(program: &vizier_rules::Program) -> Option<(bool, Option<&str>, DurationKind)> {
    let [subject, ability] = program.parameters.as_slice() else {
        return None;
    };
    (ability.value_type == ValueType::Ability).then_some(())?;
    let (source, rest) = match program.operations.as_slice() {
        [
            Operation::Capture {
                capture_tag: 0,
                value,
            },
            rest @ ..,
        ] if value == subject && subject.value_type == ValueType::Object => (true, rest),
        [
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Capture {
                capture_tag: 0,
                value,
            },
            rest @ ..,
        ] if target == subject && value == subject => (false, rest),
        _ => return None,
    };
    let (condition, body) = match rest {
        [
            Operation::AsObjectSet { out: set, input },
            Operation::ConstSubtype {
                out: subtype,
                value,
            },
            Operation::Select {
                out: matching,
                selector: vizier_rules::SelectorKind::ObjectsInSetWithSubtype,
                inputs,
                maximum: 1,
            },
            Operation::ForEach {
                collection,
                maximum: 1,
                operations,
                ..
            },
            Operation::Return,
        ] if source
            && input == subject
            && inputs.as_slice() == [*set, *subtype]
            && collection == matching =>
        {
            (Some(value.as_str()), operations.as_slice())
        }
        [body @ .., Operation::Return] => (None, body),
        _ => return None,
    };
    let [
        Operation::ConstDuration {
            out: duration,
            value: deadline,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = body
    else {
        return None;
    };
    (inputs.as_slice() == [*ability, *duration]).then_some((source, condition, deadline.clone()))
}

impl RulesTextRenderer<'_> {
    pub(in crate::rules_text) fn render_bundle_or_rest(
        &self,
        catalog: &DefinitionCatalog,
        canonical: &super::CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Result<super::RulesTextBlock, Error> {
        if mechanic == "continuous.selected_characteristic_change" {
            let face = self
                .ability_source(ability.owner)
                .ok_or(Error::MissingFace)?;
            Ok(super::RulesTextBlock {
                source: super::RulesTextBlockSource::Ability(canonical.id),
                tokens: render(catalog, face, ability)?,
            })
        } else {
            self.render_extended_counter_ability(canonical, ability, mechanic)
        }
    }
}
