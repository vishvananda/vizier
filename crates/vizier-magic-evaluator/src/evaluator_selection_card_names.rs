use vizier_content_magic::card_name_hash_from_words;
use vizier_rules::{CARD_NAME_HASH_WORDS, MAXIMUM_NAME_ALTERNATIVES, Register, SelectorKind};

use super::super::{
    EvaluationError, RegisterFile, RuntimeQueries, RuntimeValue, bool_value, int_value,
    object_set_value,
};

pub fn select(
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
