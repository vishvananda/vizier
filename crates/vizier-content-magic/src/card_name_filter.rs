//! Portable card-name operands for bounded object selection.
use crate::DefinitionCatalog;
use vizier_rules::{
    CARD_NAME_HASH_WORDS, MAXIMUM_BOUNDED_ITEMS, MAXIMUM_NAME_ALTERNATIVES, Operation, Register,
    SelectorKind, SemanticNamespace, ValueType,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameFilter {
    pub exclude: bool,
    pub names: Vec<String>,
}

impl NameFilter {
    /// Emit a bounded name selector and return its result register.
    #[must_use]
    pub fn select(
        &self,
        first: u16,
        candidates: Register,
        operations: &mut Vec<Operation>,
    ) -> Option<Register> {
        if !(1..=MAXIMUM_NAME_ALTERNATIVES).contains(&self.names.len()) {
            return None;
        }
        let end =
            first.checked_add(u16::try_from(1 + CARD_NAME_HASH_WORDS * self.names.len()).ok()?)?;
        let exclude = Register::new(first, ValueType::Bool);
        let mut inputs = vec![candidates, exclude];
        operations.push(Operation::ConstBool {
            out: exclude,
            value: self.exclude,
        });
        let mut index = first + 1;
        for name in &self.names {
            let hash = crate::semantic_descriptor_hash(SemanticNamespace::CardName, name);
            for word in hash.0.as_chunks::<8>().0 {
                let out = Register::new(index, ValueType::Int);
                operations.push(Operation::ConstInt {
                    out,
                    value: i64::from_le_bytes(*word),
                });
                inputs.push(out);
                index += 1;
            }
        }
        let out = Register::new(end, ValueType::ObjectSet);
        operations.push(Operation::Select {
            out,
            selector: SelectorKind::ObjectsInSetByCardNames,
            inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        Some(out)
    }
}

pub(crate) type Decoded = (NameFilter, Register, Register);

pub(crate) fn decode<'a>(
    catalog: &DefinitionCatalog,
    operations: &'a [Operation],
) -> Option<(Option<Decoded>, &'a [Operation])> {
    let [
        Operation::ConstBool {
            out: exclude,
            value,
        },
        tail @ ..,
    ] = operations
    else {
        return Some((None, operations));
    };
    let words = tail
        .iter()
        .take_while(|operation| matches!(operation, Operation::ConstInt { .. }))
        .count();
    let (words, tail) = tail.split_at(words);
    let [
        Operation::Select {
            out,
            selector: SelectorKind::ObjectsInSetByCardNames,
            inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        rest @ ..,
    ] = tail
    else {
        return Some((None, operations));
    };
    let [candidates, excluded, operands @ ..] = inputs.as_slice() else {
        return None;
    };
    if candidates.value_type != ValueType::ObjectSet
        || out.value_type != ValueType::ObjectSet
        || exclude.value_type != ValueType::Bool
        || excluded != exclude
        || operands.len() != words.len()
    {
        return None;
    }
    let (hashes, trailing) = words.as_chunks::<CARD_NAME_HASH_WORDS>();
    if !trailing.is_empty() || !(1..=MAXIMUM_NAME_ALTERNATIVES).contains(&hashes.len()) {
        return None;
    }
    let (operand_groups, _) = operands.as_chunks::<CARD_NAME_HASH_WORDS>();
    let mut names = Vec::with_capacity(hashes.len());
    for (hash, operands) in hashes.iter().zip(operand_groups) {
        let mut words = [0; CARD_NAME_HASH_WORDS];
        for ((operation, operand), word) in hash.iter().zip(operands).zip(&mut words) {
            let Operation::ConstInt { out, value } = operation else {
                return None;
            };
            if out != operand || out.value_type != ValueType::Int {
                return None;
            }
            *word = *value;
        }
        let (_, name) =
            crate::card_name_by_semantic_hash(catalog, crate::card_name_hash_from_words(words))?;
        names.push(name.to_owned());
    }
    Some((
        Some((
            NameFilter {
                exclude: *value,
                names,
            },
            *candidates,
            *out,
        )),
        rest,
    ))
}
