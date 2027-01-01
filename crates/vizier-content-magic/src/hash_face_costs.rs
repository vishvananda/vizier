//! Optional face costs retain their established catalog hash tags and order.
use crate::FaceDefinition;
use vizier_core::CanonicalHasher;

pub(super) fn hash(hash: &mut CanonicalHasher, face: &FaceDefinition) {
    if let Some(cost) = face.bestow_cost {
        hash.tag(0xFD);
        hash.u32(cost.index());
    }
    if let Some(cost) = face.evoke_cost {
        hash.tag(0xF9);
        hash.u32(cost.index());
        super::additional_costs::hash(hash, &face.evoke_additional_costs);
    }
    if let Some(escape) = &face.escape {
        hash.tag(0xF8);
        hash.u32(escape.cost.index());
        hash.u32(u32::from(escape.exile_count));
    }
    if let Some(cost) = face.sneak_cost {
        hash.tag(0xF7);
        hash.u32(cost.index());
    }
    if let Some(cost) = face.converted_cast_cost {
        hash.tag(0xF3);
        hash.u32(cost.index());
        if let Some(ordinal) = face.converted_cast_ordinal {
            hash.tag(0xF4);
            hash.u32(ordinal);
        }
    }
    if let Some(cost) = face.disturb_cost {
        hash.tag(0xF6);
        hash.u32(cost.index());
    }
    if let Some(cost) = face.freerunning_cost {
        hash.tag(0xE1);
        hash.u32(cost.index());
        hash.bool(face.freerunning_ordinal.is_some());
        if let Some(ordinal) = face.freerunning_ordinal {
            hash.u32(ordinal);
        }
    }
    if !face.freerunning_additional_costs.is_empty() {
        hash.tag(0xE5);
        super::additional_costs::hash(hash, &face.freerunning_additional_costs);
    }
    if let Some(cost) = face.prowl_cost {
        hash.tag(0xE0);
        hash.u32(cost.index());
        hash.bool(face.prowl_ordinal.is_some());
        if let Some(ordinal) = face.prowl_ordinal {
            hash.u32(ordinal);
        }
    }
    if let Some(cost) = face.spectacle_cost {
        hash.tag(0xE2);
        hash.u32(cost.index());
        hash.bool(face.spectacle_ordinal.is_some());
        if let Some(ordinal) = face.spectacle_ordinal {
            hash.u32(ordinal);
        }
    }
    if let Some(mayhem) = &face.mayhem {
        hash.tag(0xF1);
        hash.bool(mayhem.cost.is_some());
        if let Some(cost) = mayhem.cost {
            hash.u32(cost.index());
        }
    }
    if let Some(cost) = face.flashback_cost {
        hash.tag(0xFB);
        hash.u32(cost.index());
    }
    if !face.flashback_additional_costs.is_empty() {
        hash.tag(0xE4);
        super::additional_costs::hash(hash, &face.flashback_additional_costs);
    }
    if let Some(count) = face.graveyard_discard_permission {
        hash.tag(0xE3);
        hash.tag(count as u8);
    }
    if let Some(suspend) = face.suspend {
        hash.tag(0xFC);
        hash.u32(suspend.time_counters);
        hash.u32(suspend.cost.index());
    }
    if let Some(cost) = face.harmonize_cost {
        hash.tag(0xE2);
        hash.u32(cost.index());
    }
    super::splice::hash(hash, &face.splice);
    if let Some(mutate) = face.mutate {
        hash.tag(0xF9);
        hash.u32(mutate.cost.index());
        hash.bool(mutate.from_graveyard);
    }
    super::keyword_alternatives::hash(hash, face);
}
