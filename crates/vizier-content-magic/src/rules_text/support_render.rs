//! Decode Support from its complete target contract and counter program.
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject,
};
use super::misc_render::{number, resolution_program};
use super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog, NumberExpr,
    TargetPredicate, TriggerEventKind, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("support target/counter contract");
    let program = resolution_program(catalog, ability)?;
    let triggered = ability.kind == AbilityKind::Triggered;
    let kind = match ability.kind {
        AbilityKind::Spell | AbilityKind::Activated => vizier_rules::ProgramKind::Resolution,
        AbilityKind::Triggered => vizier_rules::ProgramKind::TriggerResolution,
        AbilityKind::Static => return Err(invalid()),
    };
    if program.kind != kind || !program.captures.is_empty() {
        return Err(invalid());
    }
    let (maximum, draw) = match ability.targets.as_slice() {
        [] if program.parameters.is_empty()
            && program.operations == [vizier_rules::Operation::Return] =>
        {
            (0, None)
        }
        [target] => {
            let creature = catalog
                .registries
                .card_types
                .id_for("Creature")
                .ok_or_else(invalid)?;
            let source_excluded = ability.kind != AbilityKind::Spell;
            let predicate_ok = if source_excluded {
                matches!(&target.predicate, TargetPredicate::PermanentCharacteristics {
            required_types, required_supertypes, required_subtypes, required_keywords, required_colors,
            excluded_types, excluded_colors, excluded_supertypes, excluded_subtypes, excluded_keywords,
            controller: crate::TargetControllerRelation::Any, owner: crate::TargetOwnerRelation::Any,
            nontoken: false, attacking: None, exclude_source: true, comparisons,
        } if required_types == &vec![creature] && required_supertypes.is_empty()
            && required_subtypes.is_empty() && required_keywords.is_empty() && required_colors.is_empty()
            && excluded_types.is_empty() && excluded_colors.is_empty() && excluded_supertypes.is_empty()
            && excluded_subtypes.is_empty() && excluded_keywords.is_empty() && comparisons.is_empty())
            } else {
                target.predicate == TargetPredicate::PermanentTypes(vec![creature])
            };
            if target.minimum != 0 || target.maximum == 0 || !predicate_ok {
                return Err(invalid());
            }
            let draw =
                super::ordered_object_effects_render::decode_support_counters(program, target)?;
            if draw.is_some() && ability.kind != AbilityKind::Spell {
                return Err(invalid());
            }
            (target.maximum, draw)
        }
        _ => return Err(invalid()),
    };
    let mut output = TokenBuilder::default();
    if triggered {
        let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
        if trigger.event != TriggerEventKind::ZoneChange
            || trigger.subject != TriggerSubject::Source
            || trigger.to_zone != Some(AbilityZone::Battlefield)
        {
            return Err(invalid());
        }
        output.text("When ");
        output.extend(object_subject(catalog, face, false));
        output.text(" enters, support ");
    } else {
        if ability.kind == AbilityKind::Activated {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
        }
        output.text("Support ");
    }
    output.token(number(
        NumberExpr::Constant(i64::from(maximum)),
        NumberStyle::Digits,
    ));
    output.text(".");
    if let Some(count) = draw {
        output.text("\nDraw ");
        if count == 1 {
            output.text("a card.");
        } else {
            output.token(number(NumberExpr::Constant(count), NumberStyle::Word));
            output.text(" cards.");
        }
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
