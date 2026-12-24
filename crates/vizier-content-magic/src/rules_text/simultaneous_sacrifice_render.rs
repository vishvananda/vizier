//! Render the simultaneous sacrifices and any separately staged damage.
use super::{
    RulesTextErrorKind, RulesTextToken,
    fragments::{TokenBuilder, number},
    misc_render::resolution_program,
    token::NumberStyle,
};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, TargetPredicate,
    simultaneous_sacrifice::{SacrificeDomain, SacrificeScope, decode},
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("simultaneous sacrifice domains");
    let program = resolution_program(catalog, ability)?;
    let crafted_attacker = crate::crafted_attacker_program::matches(program);
    let (pair, damage) = decode(program).ok_or_else(invalid)?;
    // The printed templates name one permanent for each domain.
    if pair.count != 1 {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    match ability.kind {
        AbilityKind::Spell if ability.trigger.is_none() => {}
        AbilityKind::Triggered if pair.role_count() == Some(1) && damage.is_none() => {
            let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
            let expected_context = if crafted_attacker {
                super::trigger_render::SimpleTriggerContext::SourceAttacks
            } else {
                super::trigger_render::SimpleTriggerContext::SourceEnters
            };
            if super::trigger_render::append_simple_trigger_prefix(
                &mut output,
                catalog,
                face,
                ability,
                trigger,
            )? != expected_context
            {
                return Err(invalid());
            }
            output.text(", ");
        }
        AbilityKind::Activated
        | AbilityKind::Static
        | AbilityKind::Spell
        | AbilityKind::Triggered => return Err(invalid()),
    }
    match pair.scope {
        SacrificeScope::Player => {
            let [target] = ability.targets.as_slice() else {
                return Err(invalid());
            };
            if target.predicate != TargetPredicate::Player
                || target.minimum != 1
                || target.maximum != 1
                || target.maximum_source_counter.is_some()
                || target.chooser != crate::TargetChooser::AbilityController
            {
                return Err(invalid());
            }
            output.text("Target player sacrifices ");
        }
        SacrificeScope::Players => return Err(invalid()),
        SacrificeScope::Opponents => {
            if !ability.targets.is_empty() {
                return Err(invalid());
            }
            output.text(if ability.kind == AbilityKind::Triggered {
                "each opponent sacrifices "
            } else {
                "Each opponent sacrifices "
            });
        }
    }
    output.text(permanent(pair.domains[0]));
    if pair.role_count() == Some(2) {
        output.text(" and ");
        output.text(permanent(pair.domains[1]));
    }
    output.text(" of their choice.");
    if let Some(damage) = damage {
        output.text(" ");
        output.token(RulesTextToken::CardName(face.card_name));
        output.text(" deals ");
        output.token(number(damage, NumberStyle::Digits));
        output.text(" damage to that player.");
    }
    if crafted_attacker {
        output.text(" Then you may put an exiled creature card used to craft ");
        output.token(RulesTextToken::CardName(face.card_name));
        output.text(" onto the battlefield under your control tapped and attacking.");
    }
    Ok(output.finish())
}

const fn permanent(domain: SacrificeDomain) -> &'static str {
    match domain {
        SacrificeDomain::Absent => "",
        SacrificeDomain::Creature => "a creature",
        SacrificeDomain::Nonland => "a nonland permanent",
        SacrificeDomain::Artifact => "an artifact",
        SacrificeDomain::Land => "a land",
        SacrificeDomain::ArtifactCreature => "an artifact creature",
        SacrificeDomain::NonartifactCreature => "a nonartifact creature",
        SacrificeDomain::Permanent => "a permanent",
    }
}
