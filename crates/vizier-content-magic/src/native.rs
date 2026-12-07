//! Stable native-operation ownership and lookup by rules domain.

use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, NativeSignature, NativeSuspension, NativeVisibility,
    ProgramKind, ProposalKind, QueryKind, ValueType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NativeDomain {
    Combat,
    Continuous,
    Damage,
    Mana,
    Objects,
    Players,
    Procedures,
    Text,
    Turns,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeDescriptor {
    pub operation_id: u32,
    pub external_id: &'static str,
    pub domain: NativeDomain,
    pub evaluator_operation: bool,
    pub contract: NativeContract,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeContract {
    pub inputs: &'static [ValueType],
    pub output: Option<ValueType>,
    pub required_capabilities: &'static [Capability],
    pub allowed_program_kinds: &'static [ProgramKind],
    pub allowed_queries: &'static [QueryKind],
    pub allowed_proposals: &'static [ProposalKind],
    pub visibility: NativeVisibility,
    pub suspension: NativeSuspension,
    pub semantic_version: u32,
    pub base_work: u64,
    pub per_item_work: u64,
    pub codec_version: u16,
}

impl NativeContract {
    #[must_use]
    pub const fn new(inputs: &'static [ValueType], program_kinds: &'static [ProgramKind]) -> Self {
        Self {
            inputs,
            output: None,
            required_capabilities: &[],
            allowed_program_kinds: program_kinds,
            allowed_queries: &[],
            allowed_proposals: &[],
            visibility: NativeVisibility::RulesAuthority,
            suspension: NativeSuspension::Never,
            semantic_version: 1,
            base_work: 3,
            per_item_work: 1,
            codec_version: CONTINUATION_VERSION,
        }
    }

    #[must_use]
    pub const fn resumable(mut self) -> Self {
        self.required_capabilities = &[Capability::CandidateSelection, Capability::PlayerDecision];
        self.suspension = NativeSuspension::TypedContinuation;
        self
    }

    #[must_use]
    pub const fn requires(mut self, capabilities: &'static [Capability]) -> Self {
        self.required_capabilities = capabilities;
        self
    }

    #[must_use]
    pub const fn semantic_version(mut self, version: u32) -> Self {
        self.semantic_version = version;
        self
    }
}

impl NativeDescriptor {
    #[must_use]
    pub fn signature(&self) -> NativeSignature {
        NativeSignature {
            inputs: self.contract.inputs.to_vec(),
            output: self.contract.output,
            capability: Capability::NativeMechanic(self.operation_id),
            required_capabilities: self
                .contract
                .required_capabilities
                .iter()
                .copied()
                .collect::<BTreeSet<_>>(),
            semantic_version: self.contract.semantic_version,
            provenance: "vizier.mtg.core".to_owned(),
            allowed_program_kinds: self
                .contract
                .allowed_program_kinds
                .iter()
                .copied()
                .collect(),
            allowed_queries: self.contract.allowed_queries.iter().copied().collect(),
            allowed_proposals: self.contract.allowed_proposals.iter().copied().collect(),
            visibility: self.contract.visibility,
            suspension: self.contract.suspension,
            base_work: self.contract.base_work,
            per_item_work: self.contract.per_item_work,
            codec_version: self.contract.codec_version,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct NativeDomainRegistry {
    pub domain: NativeDomain,
    pub descriptors: &'static [NativeDescriptor],
}

const REGISTRIES: &[NativeDomainRegistry] = &[];

#[must_use]
pub fn registries() -> &'static [NativeDomainRegistry] {
    REGISTRIES
}

pub fn descriptors() -> impl Iterator<Item = &'static NativeDescriptor> {
    REGISTRIES
        .iter()
        .flat_map(|registry| registry.descriptors.iter())
}

#[must_use]
pub fn descriptor(operation_id: u32) -> Option<&'static NativeDescriptor> {
    descriptors().find(|descriptor| descriptor.operation_id == operation_id)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn domain_descriptors_have_unique_ids_and_external_names() {
        let descriptors: Vec<_> = descriptors().collect();
        let ids: BTreeSet<_> = descriptors.iter().map(|value| value.operation_id).collect();
        let names: BTreeSet<_> = descriptors.iter().map(|value| value.external_id).collect();

        assert_eq!(ids.len(), descriptors.len());
        assert_eq!(names.len(), descriptors.len());
        assert!(
            REGISTRIES
                .iter()
                .all(|registry| !registry.descriptors.is_empty())
        );
        assert!(REGISTRIES.iter().all(|registry| {
            registry
                .descriptors
                .iter()
                .all(|descriptor| descriptor.domain == registry.domain)
        }));
        assert!(
            descriptors
                .iter()
                .all(|value| descriptor(value.operation_id) == Some(value))
        );
    }
}
