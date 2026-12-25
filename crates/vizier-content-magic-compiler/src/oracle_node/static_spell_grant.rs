//! Spell-grant filter and conspire-from-exile helpers for static abilities.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::mtg_types::CardType;
use vizier_content_magic::SpellGrantFilter;

use super::{attachment, ir, rule_change};

/// Whether a static player rule grants conspire to noncreature spells the
/// controller casts from exile (rules 601.2, 611.3, 702.78a).
pub(super) fn is_conspire_from_exile(players: &ir::PlayerSet, changes: &[ir::Change]) -> bool {
    let [
        ir::Change::PlayerRule(ir::PlayerRule::SpellsHaveAbilities {
            spells,
            from,
            nth_each_turn: None,
            abilities,
        }),
    ] = changes
    else {
        return false;
    };
    if !matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        return false;
    }
    let ir::Operand::List(items) = abilities.as_ref() else {
        return false;
    };
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = items.as_slice()
    else {
        return false;
    };
    if family != "SpellEffect" || form != "Conspire" || !operands.is_empty() {
        return false;
    }
    let Some((rest, Some(vizier_rules::CastOrigin::Exile))) =
        rule_change::split_origin(players, spells, from.as_ref())
    else {
        return false;
    };
    matches!(
        rest,
        ir::ObjectFilter::Not(inner)
            if matches!(inner.as_ref(), ir::ObjectFilter::CardType(CardType::Creature))
    )
}

/// The cast election requires the companion that reads conspire payments.
pub(super) fn conspire_companion(granted: &attachment::GrantedAbility) -> bool {
    let super::NodeAbility::Group(group) = &granted.ability else {
        return false;
    };
    let [part] = group.parts.as_slice() else {
        return false;
    };
    let super::NodeAbility::Triggered(trigger) = &part.ability else {
        return false;
    };
    trigger.trigger.captures.as_deref() == Some(&[crate::TriggerCapture::ConspirePaid])
}

/// A cast-election selector is evaluated for the player casting the spell.
pub(super) fn cast_spell_filter(filter: &ir::ObjectFilter) -> Option<SpellGrantFilter> {
    use ir::ObjectFilter as F;
    let is_cast = |part: &F| {
        matches!(
            part,
            F::Cast {
                by: Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
                from: None
            }
        )
    };
    let is_instant_or_sorcery = |part: &F| {
        matches!(
            part,
            F::AnyOf(types) if matches!(
                types.as_slice(),
                [
                    F::CardType(CardType::Instant),
                    F::CardType(CardType::Sorcery)
                ] | [
                    F::CardType(CardType::Sorcery),
                    F::CardType(CardType::Instant)
                ]
            )
        )
    };
    if is_cast(filter) {
        return Some(SpellGrantFilter::All);
    }
    let mut parts = Vec::new();
    let mut stack = vec![filter];
    while let Some(next) = stack.pop() {
        if let F::AllOf(members) = next {
            stack.extend(members.iter().rev());
        } else {
            parts.push(next);
        }
    }
    let mut saw_cast = false;
    let mut noncreature = false;
    let mut instant_or_sorcery = false;
    let mut colors = 0_u8;
    for part in parts {
        if is_cast(part) && !saw_cast {
            saw_cast = true;
        } else if let F::Not(inner) = part
            && matches!(inner.as_ref(), F::CardType(CardType::Creature))
            && !noncreature
        {
            noncreature = true;
        } else if is_instant_or_sorcery(part) && !instant_or_sorcery {
            instant_or_sorcery = true;
        } else if let F::Color(_) | F::AnyOf(_) = part
            && colors == 0
        {
            let alternatives = if let F::AnyOf(members) = part {
                members.as_slice()
            } else {
                std::slice::from_ref(part)
            };
            let list = super::vocabulary::color_alternatives(alternatives)?;
            for color in list {
                colors |= color.runtime_bit();
            }
        } else {
            return None;
        }
    }
    if !saw_cast {
        return None;
    }
    match (noncreature, instant_or_sorcery, colors) {
        (true, false, 0) => Some(SpellGrantFilter::Noncreature),
        (false, true, 0) => Some(SpellGrantFilter::InstantOrSorcery),
        (false, true, mask) if mask != 0 && (mask & !0b1_1111) == 0 => {
            Some(SpellGrantFilter::InstantOrSorceryOfColors(mask))
        }
        _ => None,
    }
}
