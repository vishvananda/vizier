use super::*;
use crate::{Capability, Ruleset, RulesetBuilder, RulesetError, SemanticDescriptor};
use std::collections::BTreeSet;
use vizier_core::Hash256;

fn descriptor(namespace: SemanticNamespace, name: &str) -> SemanticDescriptor {
    SemanticDescriptor {
        namespace,
        external_id: name.to_owned(),
        schema_version: 1,
        content_hash: Hash256([17; 32]),
        required_capabilities: BTreeSet::new(),
    }
}

fn base() -> Ruleset {
    let mut builder = RulesetBuilder::default();
    for namespace in [SemanticNamespace::CardName, SemanticNamespace::Mechanic] {
        for name in ["b", "d", "f"] {
            builder
                .register_semantic(descriptor(namespace, name))
                .unwrap();
        }
    }
    builder.freeze().unwrap()
}

#[test]
fn extending_semantics_matches_full_rebuild_and_hash() {
    let base = base();
    let mut extended = base.to_builder();
    let mut expected: BTreeMap<_, _> = base
        .semantics()
        .iter()
        .cloned()
        .map(|entry| ((entry.namespace, entry.external_id.clone()), entry))
        .collect();
    for namespace in [SemanticNamespace::CardName, SemanticNamespace::Mechanic] {
        for name in ["g", "a", "e", "c"] {
            let entry = descriptor(namespace, name);
            extended.register_semantic(entry.clone()).unwrap();
            expected.insert((namespace, name.to_owned()), entry);
        }
    }
    let mut widening = descriptor(SemanticNamespace::Mechanic, "d");
    widening
        .required_capabilities
        .insert(Capability::ControllerQuery);
    extended.provide_capability(Capability::ControllerQuery);
    extended.extend_semantic(widening.clone()).unwrap();
    widening
        .required_capabilities
        .insert(Capability::StateQuery);
    extended.provide_capability(Capability::StateQuery);
    extended.extend_semantic(widening.clone()).unwrap();
    expected.insert((widening.namespace, widening.external_id.clone()), widening);
    let mut rebuilt = RulesetBuilder::default();
    rebuilt.provide_capability(Capability::ControllerQuery);
    rebuilt.provide_capability(Capability::StateQuery);
    for entry in expected.into_values() {
        rebuilt.register_semantic(entry).unwrap();
    }
    // Builder equality describes meanings, not whether they came from a base.
    assert_eq!(extended, rebuilt);
    let actual = extended.freeze().unwrap();
    assert_eq!(actual, rebuilt.freeze().unwrap());
    assert_eq!(base.semantics().len(), 6);
    assert!(
        base.semantic(SemanticNamespace::Mechanic, "d")
            .unwrap()
            .required_capabilities
            .is_empty()
    );
    assert_eq!(actual.to_builder().freeze().unwrap(), actual);
}

#[test]
fn semantic_overlay_refusals_preserve_builder_and_dependencies() {
    let base = base();
    let mut builder = base.to_builder();
    for name in ["b", "new"] {
        let original = descriptor(SemanticNamespace::CardName, name);
        if name == "new" {
            builder.register_semantic(original.clone()).unwrap();
        }
        let before = builder.clone();
        assert_eq!(
            builder.register_semantic(original.clone()),
            Err(RulesetError::DuplicateSemantic {
                namespace: original.namespace,
                external_id: name.to_owned(),
            })
        );
        let mut conflict = original.clone();
        conflict.content_hash = Hash256::ZERO;
        assert!(matches!(
            builder.extend_semantic(conflict),
            Err(RulesetError::ConflictingSemantic { .. })
        ));
        let mut invalid = original;
        invalid.schema_version = 0;
        assert_eq!(
            builder.extend_semantic(invalid),
            Err(RulesetError::InvalidSemantic)
        );
        assert_eq!(builder, before);
    }
    let mut needed = descriptor(SemanticNamespace::Mechanic, "b");
    needed
        .required_capabilities
        .insert(Capability::ControllerQuery);
    builder.extend_semantic(needed).unwrap();
    assert_eq!(
        builder.freeze(),
        Err(RulesetError::MissingCapability(Capability::ControllerQuery))
    );
    assert_eq!(base.to_builder().freeze().unwrap(), base);
}

#[test]
fn semantic_builder_retains_base_and_only_stores_changed_entries() {
    let mut original = RulesetBuilder::default();
    for index in 0..4096 {
        original
            .register_semantic(descriptor(
                SemanticNamespace::CardName,
                &format!("card-{index:04}"),
            ))
            .unwrap();
    }
    let frozen = original.freeze().unwrap();
    let mut builder = frozen.to_builder();
    assert!(Arc::ptr_eq(&builder.semantics.base, &frozen.semantics));
    assert!(builder.semantics.changes.is_empty());
    let unchanged = builder.clone().freeze().unwrap();
    assert!(Arc::ptr_eq(&unchanged.semantics, &frozen.semantics));
    builder
        .register_semantic(descriptor(SemanticNamespace::CardName, "another"))
        .unwrap();
    assert_eq!(
        builder
            .semantics
            .changes
            .values()
            .map(BTreeMap::len)
            .sum::<usize>(),
        1
    );
    assert!(Arc::ptr_eq(&builder.semantics.base, &frozen.semantics));
    let extended = builder.freeze().unwrap();
    assert_eq!(&extended.semantics()[1..], frozen.semantics());
}
