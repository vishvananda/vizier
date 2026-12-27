//! Intern repeatable costs only once the catalog has assigned its local IDs.
use crate::{CatalogError, CostExprId, ManaCostExpr, TriggerCapture};
use vizier_content_magic::{CatalogAssembler, ReplicateCost, SquadCost, TriggerDefinition};

/// Repeated payments are scoped to one printed trigger, even when two
/// instances have the same cost. The action consumes the captured count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PaymentCapture {
    Replicate(ReplicateCost<ManaCostExpr>),
    Squad(SquadCost<ManaCostExpr>),
}

impl PaymentCapture {
    pub(crate) fn hash_operand(&self, hash: &mut vizier_core::CanonicalHasher) {
        match self {
            Self::Replicate(ReplicateCost::Mana(cost)) => {
                hash.bytes(b"replicate-mana");
                crate::hash::hash_mana_cost(hash, cost);
            }
            Self::Replicate(ReplicateCost::Energy(count)) => {
                hash.bytes(b"replicate-energy");
                hash.u32(u32::from(*count));
            }
            Self::Replicate(ReplicateCost::SpellMana) => {
                hash.bytes(b"replicate-spell-mana");
            }
            Self::Replicate(ReplicateCost::Casualty(power)) => {
                hash.bytes(b"replicate-casualty");
                hash.u32(u32::from(*power));
            }
            Self::Squad(SquadCost::Mana(cost)) => {
                hash.bytes(b"squad-mana");
                crate::hash::hash_mana_cost(hash, cost);
            }
            Self::Squad(SquadCost::ExileGraveyard(count)) => {
                hash.bytes(b"squad-exile");
                hash.u32(u32::from(*count));
            }
        }
    }

    fn link(&self, catalog: &mut CatalogAssembler) -> Result<TriggerCapture, CatalogError> {
        let mut intern = |cost: &ManaCostExpr| {
            let id: CostExprId = catalog.next_cost_id()?;
            catalog.push_cost(cost.clone());
            Ok::<_, CatalogError>(id)
        };
        Ok(match self {
            Self::Replicate(cost) => TriggerCapture::ReplicatePayments(match cost {
                ReplicateCost::Mana(cost) => ReplicateCost::Mana(intern(cost)?),
                ReplicateCost::Energy(n) => ReplicateCost::Energy(*n),
                ReplicateCost::SpellMana => ReplicateCost::SpellMana,
                ReplicateCost::Casualty(power) => ReplicateCost::Casualty(*power),
            }),
            Self::Squad(cost) => TriggerCapture::SquadPayments(match cost {
                SquadCost::Mana(cost) => SquadCost::Mana(intern(cost)?),
                SquadCost::ExileGraveyard(n) => SquadCost::ExileGraveyard(*n),
            }),
        })
    }
}

pub(crate) fn register_capture(
    catalog: &mut CatalogAssembler,
    ability: &crate::CompiledAbility,
    trigger: &mut Option<TriggerDefinition>,
) -> Result<(), CatalogError> {
    let spec = &ability.spec;
    crate::compiler_conspire::register_capture(spec, trigger)?;
    let payment = ability
        .payment_capture
        .clone()
        .or_else(|| {
            crate::compiler_replicate::payment(spec)
                .cloned()
                .map(PaymentCapture::Replicate)
        })
        .or_else(|| {
            crate::compiler_squad::payment(spec)
                .cloned()
                .map(PaymentCapture::Squad)
        });
    if let Some(payment) = payment {
        let trigger = trigger.as_mut().ok_or(CatalogError::InvalidReference)?;
        if !trigger.captures.is_empty() {
            return Err(CatalogError::InvalidReference);
        }
        trigger.captures.push(payment.link(catalog)?);
    }
    Ok(())
}

/// Check source validation and build a catalog for mutation tests.
#[cfg(test)]
pub(crate) fn mutation_catalog(
    _source: &str,
    card: &crate::CompiledCard,
) -> crate::DefinitionCatalog {
    let mut stale = card.clone();
    stale.abilities[0].program.operations.clear();
    assert!(stale.validate_sources().is_err());
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(card)).unwrap();
    crate::build_catalog(vec![card.clone()], &linked).unwrap()
}
