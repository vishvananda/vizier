//! Jointly allocate spell payments through the production mana-spending owner.
//! Fixed, unrestricted one-unit basics make the typed payment record sufficient
//! to partition a simultaneous funding witness into the actual cast sequence.
use super::{SimulationError, SimulationObservation};
use crate::state::{ObjectReference, RulesSource, StackChoices};
use crate::{AnalysisHandle, AnalysisIdentity, MagicEngine, ManaAbilityActivation};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn plans(
    engine: &MagicEngine,
    target: &SimulationObservation,
    spells: &[(AnalysisHandle, PlayerId, ObjectId)],
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    reserved: &BTreeSet<ObjectId>,
) -> Result<BTreeMap<AnalysisHandle, Vec<ManaAbilityActivation>>, SimulationError> {
    let mut result = BTreeMap::new();
    for player in &target.players {
        let mut requirements = Vec::new();
        let mut owners = Vec::new();
        for (handle, owner, object) in spells.iter().filter(|(_, owner, _)| *owner == player.id) {
            let cost = engine
                .requirements_for_subject(
                    crate::game::in_flight::InFlightSubject::Cast(*object),
                    &StackChoices::default(),
                )
                .ok_or(SimulationError::Construction)?;
            owners.extend(std::iter::repeat_n(*handle, cost.len()));
            requirements.extend(cost);
            result.insert(*handle, Vec::new());
            debug_assert_eq!(*owner, player.id);
        }
        if requirements.is_empty() {
            continue;
        }
        let mut activations = BTreeMap::new();
        let mut pool = Vec::new();
        for card in &target.battlefield {
            if card.facts.controller != player.id
                || !card.facts.tapped
                || !matches!(card.facts.identity,AnalysisIdentity::Card(id) if engine.pack.is_land(id))
                || target.payment.as_ref().is_some_and(|payment| {
                    payment
                        .selected
                        .iter()
                        .any(|selected| selected.source == card.handle)
                })
            {
                continue;
            }
            let object = *bindings
                .get(&card.handle)
                .ok_or(SimulationError::InvalidObservation)?;
            if reserved.contains(&object) {
                continue;
            }
            let activation = ManaAbilityActivation {
                source: object,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            };
            let unit = engine
                .mana_unit(activation)
                .ok_or(SimulationError::Construction)?;
            if unit.amount.get() != 1
                || !unit.restrictions.is_empty()
                || unit.cast_only.is_some()
                || !unit.riders.is_empty()
                || unit.snow
            {
                return Err(SimulationError::UnsupportedProfile);
            }
            activations.insert(object, activation);
            pool.push(unit);
        }
        let payment = crate::game::mana::spend_mana(
            &pool,
            &requirements,
            &crate::game::mana::ManaSpendKind::Other,
            &crate::game::mana::ManaSpendPermissions::default(),
            crate::game::mana::UnlimitedMana::default(),
        )
        .ok_or(SimulationError::Construction)?;
        for paid in payment.record.payments {
            let RulesSource::Object(ObjectReference::Live(source)) = paid.source else {
                return Err(SimulationError::Construction);
            };
            if paid.amount.get() != 1 {
                return Err(SimulationError::Construction);
            }
            let handle = *owners
                .get(
                    usize::try_from(paid.requirement.0)
                        .map_err(|_| SimulationError::Construction)?,
                )
                .ok_or(SimulationError::Construction)?;
            result
                .get_mut(&handle)
                .ok_or(SimulationError::Construction)?
                .push(
                    *activations
                        .get(&source)
                        .ok_or(SimulationError::Construction)?,
                );
        }
    }
    Ok(result)
}
