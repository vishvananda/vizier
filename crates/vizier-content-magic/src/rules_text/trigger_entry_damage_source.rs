//! Source nouns depend only on the type actually present in the trigger filter.
use crate::TargetPredicate;
use crate::model::{CardTypeKey, SemanticRegistry};

pub(super) fn source_name(
    registry: &SemanticRegistry<CardTypeKey>,
    filter: Option<&TargetPredicate>,
) -> Option<&'static str> {
    let Some(TargetPredicate::PermanentTypes(types)) = filter else {
        return None;
    };
    let [kind] = types.as_slice() else {
        return None;
    };
    for (external_id, noun) in [("Creature", "creature"), ("Land", "land")] {
        if registry.id_for(external_id) == Some(*kind) {
            return Some(noun);
        }
    }
    None
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{collections::BTreeMap, marker::PhantomData, sync::Arc};
    use vizier_core::DenseId;

    pub(crate) fn entry_source_requires_only_its_own_registered_type() {
        for (external_id, expected) in [
            ("Land", Some("land")),
            ("Creature", Some("creature")),
            ("Artifact", None),
        ] {
            let id = DenseId::from_index(0);
            let registry = SemanticRegistry {
                storage: Arc::new(crate::registry_storage::RegistryStorage::new(
                    vec![crate::model::RegistryEntry {
                        external_id: external_id.to_owned(),
                        schema_version: 1,
                    }],
                    BTreeMap::from([(external_id.to_owned(), id)]),
                )),
                marker: PhantomData,
            };
            let filter = TargetPredicate::PermanentTypes(vec![id]);
            assert_eq!(source_name(&registry, Some(&filter)), expected);
            assert_eq!(source_name(&registry, None), None);
            assert_eq!(source_name(&registry, Some(&TargetPredicate::Any)), None);
            let repeated = TargetPredicate::PermanentTypes(vec![id, id]);
            assert_eq!(source_name(&registry, Some(&repeated)), None);
        }
    }
}
