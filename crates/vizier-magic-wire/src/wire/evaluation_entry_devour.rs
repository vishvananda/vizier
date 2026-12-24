//! Additive checkpoint representation of the typed devour replacement.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::super::{
    WireError, decode_object_id, decode_player, encode_object_id, encode_player, required,
};
use crate::state::{DevourEntry, EntryDevourInstruction, EntryIntegerInstruction};
use vizier_protocol::vizier::mtg::private::v2 as private;

pub(super) fn encode(value: &EntryDevourInstruction) -> private::EvaluationEntryDevour {
    use private::evaluation_entry_devour::Entry;
    let entry = match &value.entry {
        DevourEntry::Spell {
            object,
            controller,
            copy,
            designations,
        } => Entry::Spell(private::EvaluationDevourSpell {
            object: Some(encode_object_id(*object)),
            controller: Some(encode_player(*controller)),
            copy: copy.as_deref().map(super::super::object::encode_copy_state),
            designations: designations
                .iter()
                .map(super::super::domain_codec::encode_designation)
                .collect(),
        }),
        DevourEntry::Effects {
            complete,
            match_id,
            mutations,
        } => Entry::Effects(super::entry_integer::encode(&EntryIntegerInstruction {
            complete: *complete,
            match_id: *match_id,
            mutations: mutations.clone(),
            answered: Vec::new(),
            defenders: Vec::new(),
            values: Vec::new(),
            recorded: None,
            copies_settled: false,
        })),
    };
    private::EvaluationEntryDevour {
        entry: Some(entry),
        answers: value
            .answers
            .iter()
            .map(|answer| private::EvaluationDevourAnswer {
                objects: answer.iter().copied().map(encode_object_id).collect(),
            })
            .collect(),
    }
}

pub(super) fn decode(
    value: private::EvaluationEntryDevour,
) -> Result<EntryDevourInstruction, WireError> {
    use private::evaluation_entry_devour::Entry;
    let bound = usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS);
    if value.answers.len() > bound
        || value
            .answers
            .iter()
            .any(|answer| answer.objects.len() > bound)
    {
        return Err(super::invalid());
    }
    let entry = match required(value.entry, "devour.entry")? {
        Entry::Spell(spell) => {
            if spell.designations.len() > bound {
                return Err(super::invalid());
            }
            DevourEntry::Spell {
                object: decode_object_id(required(spell.object, "devour.object")?)?,
                controller: decode_player(required(spell.controller, "devour.controller")?),
                copy: spell
                    .copy
                    .map(super::super::object::decode_copy_state)
                    .transpose()?
                    .map(Box::new),
                designations: spell
                    .designations
                    .into_iter()
                    .map(super::super::domain_codec::decode_designation)
                    .collect::<Result<_, _>>()?,
            }
        }
        Entry::Effects(effects) => {
            let effects = super::entry_integer::decode(effects)?;
            if !effects.answered.is_empty() || effects.recorded.is_some() || effects.copies_settled
            {
                return Err(super::invalid());
            }
            DevourEntry::Effects {
                complete: effects.complete,
                match_id: effects.match_id,
                mutations: effects.mutations,
            }
        }
    };
    let answers = value
        .answers
        .into_iter()
        .map(|answer| {
            answer
                .objects
                .into_iter()
                .map(decode_object_id)
                .collect::<Result<Vec<_>, _>>()
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut seen = std::collections::BTreeSet::new();
    if answers.iter().flatten().any(|object| !seen.insert(*object)) {
        return Err(super::invalid());
    }
    Ok(EntryDevourInstruction { entry, answers })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::state::{ResolutionMutation, ZoneChangeRequest};
    use vizier_core::{MatchId, ObjectId, PlayerId};

    pub(crate) fn devour_entries_round_trip_and_refuse_malformed_histories() {
        let object = ObjectId::from_parts(7, 1);
        let food = ObjectId::from_parts(8, 1);
        for entry in [
            DevourEntry::Spell {
                object,
                controller: PlayerId(1),
                copy: None,
                designations: Vec::new(),
            },
            DevourEntry::Effects {
                complete: true,
                match_id: MatchId([9; 16]),
                mutations: vec![ResolutionMutation::ZoneChanges(vec![
                    ZoneChangeRequest::retire(object),
                ])],
            },
        ] {
            let value = EntryDevourInstruction {
                entry,
                answers: vec![vec![], vec![food]],
            };
            assert_eq!(decode(encode(&value)).unwrap(), value);
            let mut duplicate = encode(&value);
            duplicate.answers.push(private::EvaluationDevourAnswer {
                objects: vec![encode_object_id(food)],
            });
            assert!(decode(duplicate).is_err());
            let mut absent = encode(&value);
            absent.entry = None;
            assert!(decode(absent).is_err());
        }
        let mut malformed = encode(&EntryDevourInstruction {
            entry: DevourEntry::Spell {
                object,
                controller: PlayerId(1),
                copy: None,
                designations: Vec::new(),
            },
            answers: Vec::new(),
        });
        if let Some(private::evaluation_entry_devour::Entry::Spell(spell)) = &mut malformed.entry {
            spell.object = None;
        }
        assert!(decode(malformed).is_err());
        let malformed = private::EvaluationEntryDevour {
            entry: Some(private::evaluation_entry_devour::Entry::Effects(
                private::EvaluationEntryInteger::default(),
            )),
            answers: Vec::new(),
        };
        assert!(decode(malformed).is_err());
    }
}
