//! Mana provenance at an activation's cost boundary. The existing source-cost
//! owner assigns last-known identities for the ordered cost moves.

use super::{ActivationSourceCostError, EngineFault, source_cost_reference};
use crate::state::{ManaUnit, ObjectReference, ZoneChangeRequest};

pub(super) fn rebind<'a>(
    units: impl Iterator<Item = &'a mut ManaUnit>,
    last_known_count: usize,
    batches: &[Vec<ZoneChangeRequest>],
) -> Result<(), EngineFault> {
    for unit in units {
        let spell = unit
            .cast_only
            .as_mut()
            .and_then(|restriction| restriction.spell.as_mut());
        for reference in std::iter::once(&mut unit.source).chain(spell) {
            if let ObjectReference::Live(object) = *reference
                && let Some(survivor) = source_cost_reference(object, last_known_count, batches)
                    .map_err(|error| match error {
                        ActivationSourceCostError::CannotPay => EngineFault::ZoneChange,
                        ActivationSourceCostError::Fault(error) => error,
                    })?
            {
                *reference = survivor;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::state::{
        GameInt, LastKnownId, ManaExpiry, ManaKind, ManaRestrictionId, ManaRiderId,
    };
    use vizier_core::{EventSeq, ObjectId};

    pub(in crate::game::activation) fn cost_moves_preserve_mana_properties_and_distinct_source_incarnations()
     {
        let first = ObjectId::from_parts(1, 1);
        let second = ObjectId::from_parts(2, 1);
        let untouched = ObjectId::from_parts(1, 2);
        let mut units = [
            ObjectReference::Live(first),
            ObjectReference::Live(second),
            ObjectReference::Live(untouched),
            ObjectReference::LastKnown(LastKnownId::from_index(0)),
        ]
        .map(|source| ManaUnit {
            kind: ManaKind::Green,
            amount: GameInt::new(2),
            source,
            produced_by: EventSeq(7),
            restrictions: vec![ManaRestrictionId(1)],
            riders: vec![ManaRiderId(1)],
            snow: true,
            cast_only: None,
            expires: ManaExpiry::Step,
        });
        let mut expected = units.clone();
        expected[0].source = ObjectReference::LastKnown(LastKnownId::from_index(3));
        expected[1].source = ObjectReference::LastKnown(LastKnownId::from_index(4));
        let batches = vec![vec![
            ZoneChangeRequest::retire(first),
            ZoneChangeRequest::retire(second),
        ]];
        rebind(units.iter_mut(), 3, &batches).unwrap();
        assert_eq!(units, expected);
    }
}
