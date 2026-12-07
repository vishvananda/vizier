//! Untargeted mode effects with a typed selection and a fixed landing state.

use oracle_ir_grammar::model::ir::{self, Operation};

use super::super::super::counters::counter_colorless_creatures;
use crate::{EffectSpec, ModeSpec};

pub(super) fn untargeted(body: &ir::Program) -> Option<ModeSpec> {
    let effect = super::super::super::spell_program::cloak_disguise_subset(&body.instructions)
        .map(|()| crate::compiler_cloak::disguise_subset_effect())
        .or_else(|| {
            let operation = super::single_operation(body)?;
            cloak_own_hand(operation).or_else(|| counter_colorless_creatures(operation))
        })?;
    Some(ModeSpec {
        targets: Vec::new(),
        effects: vec![effect],
        duration: None,
    })
}

fn cloak_own_hand(operation: &Operation) -> Option<EffectSpec> {
    super::super::super::actions::face_down_from_hand(operation, true)?;
    Some(EffectSpec::Cloak(crate::ability_spec::CloakSpec::Cards {
        source: crate::ability_spec::ManifestSource::Hand,
        count: 1,
    }))
}
