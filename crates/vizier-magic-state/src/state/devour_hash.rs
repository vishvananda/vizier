//! Canonical encoding of devour's frozen public entry and optional sacrifices.
use super::{DevourEntry, EntryDevourInstruction};
use vizier_core::{CanonicalEncode, CanonicalHasher};
impl CanonicalEncode for EntryDevourInstruction {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        match &self.entry {
            DevourEntry::Spell {
                object,
                controller,
                copy,
                designations,
            } => {
                hash.tag(0);
                hash.value(object);
                hash.u32(controller.0);
                match copy {
                    Some(copy) => {
                        hash.tag(1);
                        hash.value(copy.as_ref());
                    }
                    None => hash.tag(0),
                }
                super::hash_entity::hash_designations(hash, designations);
            }
            DevourEntry::Effects {
                complete,
                match_id,
                mutations,
            } => {
                hash.tag(1);
                hash.bool(*complete);
                hash.value(match_id);
                super::hash::hash_len(hash, mutations.len());
                for mutation in mutations {
                    hash.value(mutation);
                }
            }
        }
        super::hash::hash_len(hash, self.answers.len());
        for answer in &self.answers {
            super::hash::hash_len(hash, answer.len());
            for object in answer {
                hash.value(object);
            }
        }
    }
}
