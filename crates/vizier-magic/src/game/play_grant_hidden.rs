//! A permission that names the arrivals of a face-down move and gives its
//! player the right to see them (rules 400.7 and 406.3). The public witness
//! is the printed predicate, never which faces of a private card pass it.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::Requested;
use crate::CardPack;
use crate::game::query::RulesQuery;
use vizier_content_magic::ProgramId;
use vizier_core::ObjectId;
use vizier_rules::{
    DurationKind, ObjectPredicate, Operation, PlayActions, PlayFrequency, PlayPermissionCards,
    PlayTerms, PlayWindow, PlayZone, ProposalKind, Register, ValueType, zone_move_arrivals_capture,
};

/// Codes -1 through -4 name actions. The next 255 negative values name
/// a nonempty union of spell types. Positive values remain face masks.
fn type_code(types: u8) -> i64 {
    -4 - i64::from(types)
}

pub(in crate::game) fn spell_types(code: i64) -> Option<u8> {
    if code >= -4 {
        return None;
    }
    u8::try_from(-4 - code).ok()
}

/// Only the indexed read for this exact card consults private faces. A
/// grant without a matching face supplies no mana or alternative terms.
pub(super) fn eligible(query: RulesQuery<'_>, object: ObjectId, code: i64) -> bool {
    if code >= -4 {
        return true;
    }
    let Some(definition) = query.card_definition(object) else {
        return false;
    };
    query.pack.catalog().card(definition).is_some_and(|card| {
        card.faces
            .iter()
            .any(|face| super::code_permits(query.pack, definition, code, *face))
    })
}

pub(super) fn public_filter(
    pack: &CardPack,
    program: ProgramId,
    requested: &Requested,
) -> Option<i64> {
    let Some(ObjectPredicate::CardTypes(types)) = &requested.predicate else {
        return None;
    };
    if requested.actions != PlayActions::Spells
        || requested.zone != PlayZone::Exile
        || requested.duration != DurationKind::Permanent
        || requested.cost.is_some()
        || requested.used.is_some()
        || requested.uses.is_some()
    {
        return None;
    }
    let expected = type_code(*types);
    let (code, terms) = printed(pack, program)?;
    (code == expected && terms == requested.terms).then_some(code)
}

/// A single lasting grant of the arrival set, with the looker and the
/// permitted player bound to the same register. Instructions naming an
/// unrelated move, a different expiry or a different player do not qualify.
pub(in crate::game) fn printed(pack: &CardPack, program: ProgramId) -> Option<(i64, PlayTerms)> {
    let operations = &pack.catalog().program(program)?.operations;
    let mut grants = operations.iter().filter_map(|op| {
        let Operation::EmitPlayPermission {
            permission,
            predicate,
            inputs,
        } = op
        else {
            return None;
        };
        Some((permission, predicate, inputs))
    });
    let (grant, predicate, inputs) = grants.next()?;
    let [set, player, expiry] = inputs.as_slice() else {
        return None;
    };
    if grants.next().is_some()
        || grant.zone != PlayZone::Exile
        || grant.cards != PlayPermissionCards::Granted
        || grant.frequency != PlayFrequency::Unlimited
        || grant.window != PlayWindow::AnyTurn
        || !grant.is_supported()
        || !operations.iter().any(|op| {
            matches!(op,
            Operation::ConstDuration { out, value: DurationKind::Permanent } if out == expiry)
        })
        || !looked_at(operations, *set, *player)
    {
        return None;
    }
    let code = if let Some(ObjectPredicate::CardTypes(mask)) = predicate
        && *mask != 0
        && grant.actions == PlayActions::Spells
    {
        type_code(*mask)
    } else if predicate.is_none() {
        super::action_code(grant.actions)
    } else {
        return None;
    };
    Some((code, grant.terms))
}

fn looked_at(operations: &[Operation], set: Register, player: Register) -> bool {
    let Some(tag) = operations.iter().find_map(|op| {
        if let Operation::LoadCapture { out, capture_tag } = op
            && *out == set
        {
            return Some(*capture_tag);
        }
        None
    }) else {
        return false;
    };
    operations.iter().any(|op| {
        matches!(op, Operation::ProposeEventWithResult {
            out, kind: ProposalKind::ZoneMove, inputs,
        } if zone_move_arrivals_capture(*out).is_some_and(|capture| capture.tag == tag)
            && player.value_type == ValueType::Player
            && matches!(inputs.as_slice(), [_, _, controller, _, _, viewer]
                if *controller == player && *viewer == player))
    })
}

#[test]
fn public_spell_type_codes_are_disjoint_and_bounded() {
    for mask in 1..=u8::MAX {
        assert_eq!(spell_types(type_code(mask)), Some(mask));
    }
    for invalid in [i64::MIN, -260, -4, -3, -2, -1, 0, 1, i64::MAX] {
        assert_eq!(spell_types(invalid), None);
    }
}
