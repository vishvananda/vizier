use vizier_content_magic::card_name_hash_from_words;
use vizier_rules::{CARD_NAME_HASH_WORDS, MAXIMUM_NAME_ALTERNATIVES, Register, SelectorKind};

use super::super::{
    EvaluationError, RegisterFile, RuntimeQueries, RuntimeValue, bool_value, int_value,
    object_set_value,
};

pub(super) fn select(
    queries: &dyn RuntimeQueries,
    objects: Register,
    exclude: Register,
    words: &[Register],
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let missing = || EvaluationError::MissingSelectorQuery(SelectorKind::ObjectsInSetByCardNames);
    let (hashes, remainder) = words.as_chunks::<CARD_NAME_HASH_WORDS>();
    if !remainder.is_empty() || !(1..=MAXIMUM_NAME_ALTERNATIVES).contains(&hashes.len()) {
        return Err(missing());
    }
    let objects = object_set_value(registers, objects.index)?;
    if objects.len() > usize::from(maximum) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: objects.len(),
            maximum,
        });
    }
    let exclude = bool_value(registers, exclude.index)?;
    let mut names = Vec::with_capacity(hashes.len());
    for hash in hashes {
        let mut words = [0; CARD_NAME_HASH_WORDS];
        for (word, register) in words.iter_mut().zip(hash) {
            *word = int_value(registers, register.index)?;
        }
        let name = queries
            .resolve_card_name(card_name_hash_from_words(words))
            .ok_or_else(missing)?;
        names.push(name);
    }
    let mut selected = Vec::new();
    for object in objects {
        if queries
            .object_has_any_card_name(object, &names)
            .ok_or_else(missing)?
            != exclude
        {
            selected.push(object.clone());
        }
    }
    Ok(RuntimeValue::ObjectSet(selected))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::test_support::{
        engine_with_cardpack_and_opening, object_in, supported_playtest_pack,
    };
    use crate::state::{ObjectReference, ZoneKind};
    use vizier_core::{MatchId, PlayerId};
    use vizier_rules::{SemanticNamespace, ValueType};

    #[test]
    fn selection_accepts_either_split_name_and_applies_exclusion() {
        let split = "433fcba3-06b8-4f1a-a709-300838251439";
        let deck = [split];
        let engine = engine_with_cardpack_and_opening(
            MatchId([119; 16]),
            supported_playtest_pack(),
            &deck,
            &deck,
            1,
        );
        let object =
            ObjectReference::Live(object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, split));
        let objects = Register::new(0, ValueType::ObjectSet);
        let exclude = Register::new(1, ValueType::Bool);
        let words = [2, 3, 4, 5].map(|index| Register::new(index, ValueType::Int));
        let mut registers = RegisterFile::new(6);
        registers.insert(objects.index, RuntimeValue::ObjectSet(vec![object.clone()]));
        let queries = engine.rules_query();
        for name in ["Pain", "Suffering", "Pain // Suffering"] {
            let matches_half_name = matches!(name, "Pain" | "Suffering");
            let name_id = engine
                .pack
                .catalog()
                .registries
                .card_names
                .id_for(name)
                .unwrap();
            assert_eq!(
                queries.object_has_card_name(&object, name_id),
                Some(matches_half_name)
            );
            let hash =
                vizier_content_magic::semantic_descriptor_hash(SemanticNamespace::CardName, name);
            for (register, word) in words.iter().zip(hash.0.as_chunks::<8>().0) {
                registers.insert(register.index, RuntimeValue::Int(i64::from_le_bytes(*word)));
            }
            for excluded in [false, true] {
                registers.insert(exclude.index, RuntimeValue::Bool(excluded));
                let expected = if matches_half_name == excluded {
                    Vec::new()
                } else {
                    vec![object.clone()]
                };
                let mut predicate = vizier_rules::ObjectPredicate::CardName(Box::new(hash));
                if excluded {
                    predicate = vizier_rules::ObjectPredicate::Not(Box::new(predicate));
                }
                assert_eq!(
                    super::super::super::predicate::select(
                        &queries,
                        objects,
                        &predicate,
                        &[],
                        1,
                        &registers
                    ),
                    Ok(RuntimeValue::ObjectSet(expected.clone())),
                    "{name}, excluded={excluded}",
                );
                assert_eq!(
                    select(
                        &engine.rules_query(),
                        objects,
                        exclude,
                        &words,
                        1,
                        &registers
                    ),
                    Ok(RuntimeValue::ObjectSet(expected)),
                    "{name}, excluded={excluded}",
                );
            }
        }
    }
}
