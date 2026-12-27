//! Static permissions to play cards from a zone, with the shared object
//! predicate (rules 116.2a, 305.1 and 601.3).

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{
    CONTINUATION_VERSION, CounterKind, GrantMana, IR_VERSION, IntegerComparison, ObjectPredicate,
    ObjectStateFact, Operation, PlayFrequency, PlayPermission, PlayPermissionCards, PlayTerms,
    PlayZone, Program, ProgramKind, Register, ValueType,
};

use crate::{SpellFilterWords, spell_cost_predicate_is_supported};

/// One permission of a program and the subtype words its predicate reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticPlayPermission<'a> {
    pub permission: PlayPermission,
    pub predicate: Option<&'a ObjectPredicate>,
    pub words: SpellFilterWords<'a>,
}

/// One permission to encode: the predicate reads `words` by position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayPermissionSpec {
    pub permission: PlayPermission,
    pub predicate: Option<ObjectPredicate>,
    pub words: Vec<String>,
}

/// The canonical continuous program of the permissions that one printed
/// ability gives. `None` for an empty list or too many words.
#[must_use]
pub fn play_permission_program(specs: &[PlayPermissionSpec]) -> Option<Program> {
    if specs.is_empty() {
        return None;
    }
    let mut operations = Vec::new();
    let mut next = 0_u16;
    for spec in specs {
        let mut inputs = Vec::with_capacity(spec.words.len());
        for word in &spec.words {
            let out = Register::new(next, ValueType::Subtype);
            next = next.checked_add(1)?;
            operations.push(Operation::ConstSubtype {
                out,
                value: word.clone(),
            });
            inputs.push(out);
        }
        operations.push(Operation::EmitPlayPermission {
            permission: spec.permission,
            predicate: spec.predicate.clone(),
            inputs,
        });
    }
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::new(),
        operations,
    })
}

/// Whether the program states at least one permission. A cheap test before
/// the decoder, for scans.
#[must_use]
pub fn has_static_play_permission(program: &Program) -> bool {
    program
        .operations
        .iter()
        .any(|operation| matches!(operation, Operation::EmitPlayPermission { .. }))
}

/// Decode the whole program, refusing every other shape. The work is linear
/// in the program.
#[must_use]
pub fn decode_static_play_permissions(program: &Program) -> Option<Vec<StaticPlayPermission<'_>>> {
    if !has_static_play_permission(program)
        || program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
    {
        return None;
    }
    let [body @ .., Operation::Return] = program.operations.as_slice() else {
        return None;
    };
    // A price after the rows is what asks a capability.
    let gift = crate::static_play_rider::split_rider_body(body);
    let priced = crate::static_cost_offer::split_permission_price(body);
    if program.required_capabilities.is_empty() == priced.is_some() {
        return None;
    }
    let rows = gift.map_or(body, |(rows, _)| rows);
    decode_rows(priced.map_or(rows, |(rows, _)| rows))
}

/// Whether a resolution can give this permission to a player for a time: every
/// card of their graveyard, each top card of their library, or each card of
/// the exile record of the source, that the filter accepts, with at most one
/// use. The cost terms are a free cast from an exile record and a price in
/// life from the library top (rules 601.3, 118.9 and 611.2c).
pub(crate) fn lasts_without_a_source(rows: &[StaticPlayPermission<'_>]) -> bool {
    !rows.is_empty()
        && rows.iter().all(|row| {
            let permission = row.permission;
            // The cast reads the mana term of a record's permission.
            let cards = match (permission.cards, permission.zone) {
                (PlayPermissionCards::ZoneCards, PlayZone::Graveyard) => {
                    permission.terms == PlayTerms::NORMAL
                }
                // A spell from the library top can be priced in life.
                (PlayPermissionCards::ZoneCards, PlayZone::LibraryTop) => {
                    PlayTerms {
                        life: false,
                        ..permission.terms
                    } == PlayTerms::NORMAL
                }
                (
                    PlayPermissionCards::ExiledWith(_) | PlayPermissionCards::Marked(_),
                    PlayZone::Exile,
                ) => {
                    PlayTerms {
                        free: false,
                        mana: GrantMana::Normal,
                        ..permission.terms
                    } == PlayTerms::NORMAL
                }
                (
                    PlayPermissionCards::ZoneCards
                    | PlayPermissionCards::ExiledWith(_)
                    | PlayPermissionCards::OwnCard
                    | PlayPermissionCards::Granted
                    | PlayPermissionCards::Marked(_),
                    PlayZone::Graveyard
                    | PlayZone::Exile
                    | PlayZone::LibraryTop
                    | PlayZone::GraveyardOrExile,
                ) => false,
            };
            cards
                && matches!(
                    permission.frequency,
                    PlayFrequency::Unlimited | PlayFrequency::Total(1)
                )
        })
}

/// The rows of a permission that a resolution gives for a time. The program
/// is a player rule contribution: the rows, then the load of the player.
#[must_use]
pub fn contributed_play_permissions(program: &Program) -> Option<Vec<StaticPlayPermission<'_>>> {
    if program.kind != ProgramKind::ContinuousContribution {
        return None;
    }
    let [body @ .., Operation::LoadCapture { .. }, Operation::Return] =
        program.operations.as_slice()
    else {
        return None;
    };
    decode_rows(body).filter(|rows| lasts_without_a_source(rows))
}

/// The counter kind of a permission for marked cards, and the rest of its
/// predicate, which reads the card's face. `None` for another predicate.
#[must_use]
pub fn marked_play_predicate(
    predicate: &ObjectPredicate,
) -> Option<(CounterKind, Option<&ObjectPredicate>)> {
    let (mark, face) = if let ObjectPredicate::All(members) = predicate {
        let [mark, face] = members.as_slice() else {
            return None;
        };
        (mark, Some(face))
    } else {
        (predicate, None)
    };
    let ObjectPredicate::CounterCount {
        kind: Some(kind),
        comparison: IntegerComparison::GreaterThan,
        value: 0,
    } = mark
    else {
        return None;
    };
    face.is_none_or(spell_cost_predicate_is_supported)
        .then_some((*kind, face))
}

/// The leading tests of how a graveyard card arrived this turn (rule 400.7),
/// and the rest of the predicate, which reads the card's face. `None` for a
/// predicate without such a test.
#[must_use]
pub fn arrival_play_predicate(
    predicate: &ObjectPredicate,
) -> Option<(&[ObjectPredicate], Option<&ObjectPredicate>)> {
    let members = if let ObjectPredicate::All(members) = predicate {
        members.as_slice()
    } else {
        std::slice::from_ref(predicate)
    };
    let tests = members
        .iter()
        .take_while(|member| is_arrival_test(member))
        .count();
    let (tests, face) = members.split_at(tests);
    match face {
        [] if !tests.is_empty() => Some((tests, None)),
        [face] if !tests.is_empty() => Some((tests, Some(face))),
        [] | [_, ..] => None,
    }
}

fn is_arrival_test(predicate: &ObjectPredicate) -> bool {
    let fact = if let ObjectPredicate::Not(inner) = predicate {
        inner.as_ref()
    } else {
        predicate
    };
    matches!(
        fact,
        ObjectPredicate::State(
            ObjectStateFact::PutIntoGraveyardThisTurn
                | ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn
                | ObjectStateFact::PutIntoGraveyardFromLibraryThisTurn
        )
    )
}

/// Whether a permission for these cards of this zone can read this predicate.
fn predicate_fits(
    cards: PlayPermissionCards,
    zone: PlayZone,
    predicate: Option<&ObjectPredicate>,
    no_words: bool,
) -> bool {
    let arrived = predicate
        .filter(|_| cards == PlayPermissionCards::ZoneCards && zone == PlayZone::Graveyard)
        .and_then(arrival_play_predicate);
    let predicate = match arrived {
        Some((_, face)) => face,
        None => predicate,
    };
    let face = match cards {
        PlayPermissionCards::Marked(_) => match predicate.and_then(marked_play_predicate) {
            Some((_, face)) => face,
            None => return false,
        },
        PlayPermissionCards::OwnCard
        | PlayPermissionCards::ZoneCards
        | PlayPermissionCards::Granted
        | PlayPermissionCards::ExiledWith(_) => predicate,
    };
    face.map_or(no_words, spell_cost_predicate_is_supported)
}

fn decode_rows(body: &[Operation]) -> Option<Vec<StaticPlayPermission<'_>>> {
    let mut permissions = Vec::new();
    let mut first_word = 0;
    for (index, operation) in body.iter().enumerate() {
        if let Operation::ConstSubtype { out, value } = operation {
            if out.value_type != ValueType::Subtype || value.is_empty() {
                return None;
            }
        } else if let Operation::EmitPlayPermission {
            permission,
            predicate,
            inputs,
        } = operation
        {
            let words = &body[first_word..index];
            if words.len() != inputs.len()
                || !words.iter().zip(inputs).all(|(word, input)| {
                    matches!(word, Operation::ConstSubtype { out, .. } if out == input)
                })
                || !permission.is_supported()
                || matches!(permission.cards, PlayPermissionCards::Granted)
                || !predicate_fits(
                    permission.cards,
                    permission.zone,
                    predicate.as_ref(),
                    words.is_empty(),
                )
            {
                return None;
            }
            permissions.push(StaticPlayPermission {
                permission: *permission,
                predicate: predicate.as_ref(),
                words: SpellFilterWords(words),
            });
            first_word = index + 1;
        } else {
            return None;
        }
    }
    (first_word == body.len()).then_some(permissions)
}
