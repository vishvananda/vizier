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
    /// The input after the subtype words is the permanent that granted the cast.
    pub binds_source: bool,
}

/// One permission to encode: the predicate reads `words` by position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayPermissionSpec {
    pub permission: PlayPermission,
    pub predicate: Option<ObjectPredicate>,
    pub words: Vec<String>,
    pub binds_source: bool,
}

/// The canonical continuous program of the permissions that one printed
/// ability gives. `None` for an empty list or too many words.
#[must_use]
pub fn play_permission_program(specs: &[PlayPermissionSpec]) -> Option<Program> {
    if specs.is_empty() {
        return None;
    }
    let mut operations = Vec::new();
    let source = specs
        .iter()
        .any(|spec| spec.binds_source)
        .then(|| Register::new(0, ValueType::Object));
    let mut next = u16::from(source.is_some());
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
        if spec.binds_source {
            if !spec
                .permission
                .binds_creature_choice(spec.predicate.as_ref()?, inputs.len())
            {
                return None;
            }
            inputs.push(source?);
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
        parameters: source.into_iter().collect(),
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
        || !matches!(
            program.parameters.as_slice(),
            [] | [Register {
                value_type: ValueType::Object,
                ..
            }]
        )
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
    decode_rows(priced.map_or(rows, |(rows, _)| rows), &program.parameters)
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
            !row.binds_source
                && cards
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
    decode_rows(body, &[]).filter(|rows| lasts_without_a_source(rows))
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
                | ObjectStateFact::MilledThisTurn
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

fn decode_rows<'a>(
    body: &'a [Operation],
    parameters: &[Register],
) -> Option<Vec<StaticPlayPermission<'a>>> {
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
            let bound = inputs.get(words.len()..)?;
            let binds_source = !bound.is_empty();
            if (binds_source
                && (bound != parameters
                    || !permission.binds_creature_choice(predicate.as_ref()?, words.len())))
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
                binds_source,
            });
            first_word = index + 1;
        } else {
            return None;
        }
    }
    (first_word == body.len()
        && (parameters.is_empty() || permissions.iter().any(|row| row.binds_source)))
    .then_some(permissions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_rules::{EntryValueKind, NativeRegistry, PlayActions, PlayWindow, verify};

    fn chosen() -> PlayPermissionSpec {
        PlayPermissionSpec {
            permission: PlayPermission {
                zone: PlayZone::LibraryTop,
                cards: PlayPermissionCards::ZoneCards,
                actions: PlayActions::Spells,
                frequency: PlayFrequency::Unlimited,
                window: PlayWindow::AnyTurn,
                terms: PlayTerms::NORMAL,
            },
            predicate: Some(ObjectPredicate::All(vec![
                ObjectPredicate::Subtype(0),
                ObjectPredicate::ChosenBySource {
                    kind: EntryValueKind::CreatureType,
                    source: 1,
                },
            ])),
            words: vec!["Warrior".to_owned()],
            binds_source: true,
        }
    }

    #[test]
    fn library_cast_choice_binds_the_source_after_literal_words() {
        let mut plain = chosen();
        plain.binds_source = false;
        plain.predicate = Some(ObjectPredicate::Subtype(0));
        let program = play_permission_program(&[plain, chosen()]).unwrap();
        verify(&program, &NativeRegistry::default()).unwrap();
        assert_eq!(program.parameters, [Register::new(0, ValueType::Object)]);
        let rows = decode_static_play_permissions(&program).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(!rows[0].binds_source);
        assert!(rows[1].binds_source);
        assert_eq!(rows[1].words.iter().collect::<Vec<_>>(), ["Warrior"]);
        assert!(!lasts_without_a_source(&rows));
    }

    #[test]
    fn library_cast_choice_rejects_wrong_source_or_predicate() {
        let program = play_permission_program(&[chosen()]).unwrap();
        let registry = NativeRegistry::default();
        let refused = |candidate: &Program| {
            assert!(verify(candidate, &registry).is_err());
            assert!(decode_static_play_permissions(candidate).is_none());
        };
        let mut missing = program.clone();
        missing.parameters.clear();
        refused(&missing);
        let mut unbound = program.clone();
        let Operation::EmitPlayPermission { inputs, .. } = &mut unbound.operations[1] else {
            panic!("permission after word")
        };
        inputs.pop();
        refused(&unbound);
        let mut wrong = program;
        let Operation::EmitPlayPermission { predicate, .. } = &mut wrong.operations[1] else {
            panic!("permission after word")
        };
        *predicate = Some(ObjectPredicate::All(vec![
            ObjectPredicate::Subtype(0),
            ObjectPredicate::ChosenBySource {
                kind: EntryValueKind::Color,
                source: 1,
            },
        ]));
        refused(&wrong);
        let mut outside = chosen();
        outside.permission.zone = PlayZone::Graveyard;
        assert!(play_permission_program(&[outside]).is_none());
    }
}
