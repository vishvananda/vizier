//! The grammar gathers the player rules of adjacent printed lines into one
//! group. A sentence about "lands and spells" holds two of its rules, so the
//! group can hold more rules than it has lines.
//!
//! Work: one pass over the rules of the group.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{StaticLibraryTopPermission, decode_static_library_top_permission};
use vizier_rules::{
    Operation, PlayActions, PlayPermissionCards, PlayZone, ProhibitedAct, RestrictionKind,
};

use super::group::{self, NodeGroup, NodePart, PartRole};
use super::library_access::one_ability;
use super::{NodeAbility, NodeStatic};
use crate::PermanentType;

impl NodeGroup {
    /// Make one rule of the rules that one sentence states, so that the group
    /// has one rule for each of its `lines` printed lines.
    pub(crate) fn join_rules_by_sentence(&mut self, lines: usize) -> Option<()> {
        let mut sentences: Vec<Vec<NodePart>> = Vec::with_capacity(self.parts.len());
        for part in std::mem::take(&mut self.parts) {
            match sentences.last_mut() {
                Some(rules)
                    if rules.len() == 1
                        && (lands_and_spells(&rules[0], &part)
                            || timing_and_count(&rules[0], &part)) =>
                {
                    rules.push(part);
                }
                Some(_) | None => sentences.push(vec![part]),
            }
        }
        // "You may look at the cards exiled with this, and you may play ..."
        // is one sentence, which leaves one rule more than there are lines.
        if sentences.len() == lines + 1
            && let Some(look) = sentences.windows(2).position(|pair| {
                looks_at_exiled(&pair[0]) && pair[1].first().is_some_and(plays_exiled)
            })
        {
            let play = sentences.remove(look + 1);
            sentences[look].extend(play);
        }
        for mut rules in sentences {
            if rules.len() == 1 {
                self.parts.append(&mut rules);
            } else {
                let joined = one_ability(rules)?;
                self.parts.push(group::part(joined, PartRole::Printed));
            }
        }
        (self.parts.len() == lines).then_some(())
    }
}

fn program(part: &NodePart) -> Option<&NodeStatic> {
    if let NodeAbility::Static(node) = &part.ability {
        Some(node)
    } else {
        None
    }
}

/// The one instruction that emits the rule of a constant program.
fn emitted(part: &NodePart) -> Option<&Operation> {
    let [.., emit, Operation::Return] = program(part)?.program.operations.as_slice() else {
        return None;
    };
    Some(emit)
}

/// "Play lands and cast spells", or "can't play lands or cast spells", of the
/// same cards.
fn lands_and_spells(lands: &NodePart, spells: &NodePart) -> bool {
    let Some(second) = emitted(spells) else {
        return false;
    };
    let top_lands = program(lands).is_some_and(|node| {
        decode_static_library_top_permission(&node.program).is_ok_and(|rule| {
            rule == StaticLibraryTopPermission::PlayTypes {
                look: false,
                types: u32::from(PermanentType::Land.runtime_bit()),
            }
        })
    });
    if top_lands {
        return matches!(second, Operation::EmitPlayPermission { permission, .. }
            if permission.zone == PlayZone::LibraryTop
                && permission.actions == PlayActions::Spells);
    }
    let Some(first) = emitted(lands) else {
        return false;
    };
    if let (
        Operation::EmitPlayPermission { permission: a, .. },
        Operation::EmitPlayPermission { permission: b, .. },
    ) = (first, second)
    {
        a.actions == PlayActions::Lands
            && b.actions == PlayActions::Spells
            && a.zone == b.zone
            && a.cards == b.cards
    } else if let (
        Operation::EmitProhibition {
            act: ProhibitedAct::PlayLand(a),
            predicate: of_lands,
            ..
        },
        Operation::EmitProhibition {
            act: ProhibitedAct::CastSpell(b),
            predicate: of_spells,
            ..
        },
    ) = (first, second)
    {
        a == b && of_lands == of_spells
    } else {
        false
    }
}

/// "You can cast spells only during your turn and you can cast no more than
/// two spells each turn": a time of casts and a count of them.
fn timing_and_count(timing: &NodePart, count: &NodePart) -> bool {
    matches!(
        emitted(timing),
        Some(Operation::EmitProhibition {
            act: ProhibitedAct::CastSpellOutsideOwnTurn(_),
            ..
        })
    ) && matches!(
        emitted(count),
        Some(Operation::EmitRestriction {
            kind: RestrictionKind::SpellLimitPerTurn,
            ..
        })
    )
}

fn looks_at_exiled(rules: &[NodePart]) -> bool {
    matches!(rules, [rule] if matches!(
        emitted(rule),
        Some(Operation::EmitRestriction {
            kind: RestrictionKind::LookAtExiledWithSource,
            ..
        })
    ))
}

fn plays_exiled(rule: &NodePart) -> bool {
    matches!(emitted(rule), Some(Operation::EmitPlayPermission { permission, .. })
        if matches!(permission.cards, PlayPermissionCards::ExiledWith(_)))
}
