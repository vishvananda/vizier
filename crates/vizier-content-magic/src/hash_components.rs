//! Canonical physical component relation commitments.
use super::{
    CanonicalHasher, DefinitionCatalog, component_kind_tag, hash_len, hash_option_string,
    hash_strings,
};
pub(super) fn hash_components(hash: &mut CanonicalHasher, catalog: &DefinitionCatalog) {
    hash_len(hash, catalog.components.len());
    for component in &catalog.components {
        hash.u32(component.id.index());
        hash.u32(component.card.index());
        hash.bytes(component.external_id.as_bytes());
        hash.tag(component_kind_tag(component.kind));
        hash.u32(component.name.index());
        hash.bytes(component.type_line.as_bytes());
        hash_option_string(hash, component.source_uri.as_deref());
    }
}

pub(super) fn hash_printings(hash: &mut CanonicalHasher, catalog: &DefinitionCatalog) {
    hash_len(hash, catalog.printings.len());
    for printing in &catalog.printings {
        hash.u32(printing.id.index());
        hash.u32(printing.card.index());
        hash.u32(printing.source_schema_version);
        hash_option_string(hash, printing.printing_id.as_deref());
        hash_option_string(hash, printing.set_code.as_deref());
        hash_option_string(hash, printing.collector_number.as_deref());
        hash_strings(hash, &printing.games);
        hash_option_string(hash, printing.source_uri.as_deref());
    }
}
