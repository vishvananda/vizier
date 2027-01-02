use vizier_content_magic::{AbilityDefId, AbilityKind};

use crate::game::EngineFault;
use crate::game::query::RulesQuery;
use crate::state::{EffectKind, LayerPart, MagicEventKind, TypedValue};

/// The captured values one granted-ability marker carries: its recipient, the
/// inert zero power and toughness the characteristic layer applies, and the
/// granted ability itself.
pub(super) const GRANTED_ABILITY_CAPTURES: u16 = 2;

/// Grant the abilities for the other events of a trigger together with the
/// first one. A printed trigger that names several events is one definition
/// for each of them, and all have its ordinal (rules 603.2 and 702.165a).
/// The work is linear in the abilities of the card that prints it.
pub(super) fn with_other_events(
    query: RulesQuery<'_>,
    granted: AbilityDefId,
    granting: Option<MagicEventKind>,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let catalog = query.pack.catalog();
    let first = catalog
        .ability(granted)
        .ok_or(EngineFault::Characteristics)?;
    if granting.is_none() || first.kind != AbilityKind::Triggered || first.link.is_some() {
        return Ok(granting);
    }
    let printed = catalog
        .intrinsic_abilities(first.owner)
        .ok_or(EngineFault::Characteristics)?;
    let mut others = Vec::new();
    for id in printed.iter().filter(|id| **id != granted) {
        let other = catalog.ability(*id).ok_or(EngineFault::Characteristics)?;
        if other.ordinal == first.ordinal
            && other.kind == AbilityKind::Triggered
            && other.link.is_none()
        {
            others.push(*id);
        }
    }
    if others.is_empty() {
        return Ok(granting);
    }
    // Only a grant of one ability to one recipient has room for the others.
    // Another form must not lose them in silence.
    let Some(MagicEventKind::EffectCreated(mut effect)) = granting else {
        return Err(EngineFault::Characteristics);
    };
    let EffectKind::Continuous(continuous) = &mut effect.kind else {
        return Err(EngineFault::Characteristics);
    };
    let ([part], [recipient, _]) = (continuous.parts.as_slice(), effect.captured.as_slice()) else {
        return Err(EngineFault::Characteristics);
    };
    let (part, recipient) = (part.clone(), recipient.clone());
    for id in others {
        let start =
            u16::try_from(effect.captured.len()).map_err(|_| EngineFault::Characteristics)?;
        effect.captured.push(recipient.clone());
        effect.captured.push(TypedValue::AbilityDefinition(id));
        continuous.parts.push(LayerPart {
            capture_range: start..start + GRANTED_ABILITY_CAPTURES,
            ..part.clone()
        });
    }
    Ok(Some(MagicEventKind::EffectCreated(effect)))
}

pub(super) fn targeted_grant_ability_program(program: &vizier_rules::Program) -> bool {
    matches!(
        program.captures.as_slice(),
        [capture] if vizier_content_magic::continuous_group::grant_recipient(*capture)
    )
}
