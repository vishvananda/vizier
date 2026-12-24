//! Compare admitted payment semantics across announcement receipts. This key
//! grants no authority and contains no private allocator, RNG or event IDs.
//! Missing permitted bindings means unknown, never equal by a weaker fallback.

use super::{PaymentPosition, SimulationAction, SimulationActionKind};
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::state::{ManaRequirement, ManaUnit, ObjectReference};
use crate::{AnalysisHandle, MagicView, VisiblePermanentDefinition};
use std::collections::BTreeMap;
use vizier_core::{CanonicalEncode, CanonicalHasher, Hash256, ObjectId};

#[path = "recipient_payment_cost_reason.rs"]
mod cost_reason;
#[path = "recipient_payment_comparison_costs.rs"]
mod costs;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Identity {
    lineage: u64,
    definition: u32,
    owner: u32,
}

struct Bindings<'a> {
    root: &'a PaymentPosition,
    identities: BTreeMap<ObjectId, Identity>,
}

pub(super) fn key(
    root: &PaymentPosition,
    pay: &SimulationAction,
    settled: &PaymentPosition,
    view: &MagicView,
) -> Option<Hash256> {
    let SimulationActionKind::Pay(selection) = &pay.kind else {
        return None;
    };
    let context = root.context().ok()?;
    let bindings = Bindings::new(root, view)?;
    let cursor = root.engine().in_flight.as_ref()?;
    if root.engine().decision_authority(cursor.decision_player) != Some(root.actor()) {
        return None;
    }
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return None;
    };
    let mut hash = CanonicalHasher::new(b"vizier-prepared-payment-comparison-v2");
    hash.hash(root.engine().pack.canonical_hash());
    hash.hash(root.engine().pack.ruleset().hash());
    hash.u32(root.payer().0);
    hash.u64(view.turn.ordinal);
    match cursor.subject {
        InFlightSubject::Cast(object) => {
            hash.tag(1);
            bindings.object(&mut hash, object)?;
        }
        InFlightSubject::ActivatedAbility(activation) => {
            hash.tag(2);
            bindings.ability(&mut hash, activation.source, activation.ability_ordinal)?;
        }
        _ => return None,
    }
    hash.bool(selection.assist_player.is_some());
    if let Some(player) = selection.assist_player {
        hash.u32(player.0);
    }
    hash.bool(selection.assist_amount.is_some());
    if let Some(amount) = selection.assist_amount {
        hash.i64(amount);
    }
    hash.u32(selection.phyrexian_life);
    hash.u64(choices.modes.len() as u64);
    for mode in &choices.modes {
        hash.u32(mode.0);
    }
    hash.u64(choices.variables.len() as u64);
    for (id, amount) in &choices.variables {
        hash.u32(id.0);
        hash.i64(amount.get());
    }
    // Targets and damage divisions identify the spell's effect, not its
    // payment. Target-dependent costs still enter through the production
    // requirements and additional-cost plan below.
    hash.u64(choices.ordered_objects.len() as u64);
    for reference in &choices.ordered_objects {
        bindings.reference(&mut hash, reference)?;
    }
    requirements(&mut hash, &root.engine().pending_payment_requirements()?.0);
    costs::encode(&bindings, &mut hash, cursor, selection, settled)?;
    hash.u64(selection.sources.len() as u64);
    for source in &selection.sources {
        let object = context.object(source.source).ok()?;
        bindings.ability(&mut hash, object, source.ordinal)?;
        crate::game::in_flight::hash_optional_mana_pick(&mut hash, source.mana);
        requirements(
            &mut hash,
            &root
                .engine()
                .mana_activation_requirements(crate::ManaAbilityActivation {
                    source: object,
                    ability_ordinal: source.ordinal,
                    mana_kind: source.mana,
                    sacrifice: source
                        .sacrifice
                        .map(|object| context.object(object))
                        .transpose()
                        .ok()?,
                    counters_removed: source.counters_removed,
                })?,
        );
        let before = root.engine().state.active_object(object)?;
        hash.u64(before.counters.len() as u64);
        for (kind, amount) in &before.counters {
            hash.u32(kind.0);
            hash.i64(amount.get());
        }
        if let Some(after) = settled.engine().state.active_object(object) {
            hash.tag(1);
            if let crate::state::ObjectRole::Permanent(permanent) = &after.role {
                hash.tag(1);
                hash.tag(u8::from(permanent.tapped));
                hash.i64(permanent.damage.marked.get());
            } else {
                return None;
            }
            hash.u64(after.counters.len() as u64);
            for (kind, amount) in &after.counters {
                hash.u32(kind.0);
                hash.i64(amount.get());
            }
        } else {
            hash.tag(0);
        }
    }
    // Effects can repeat. Preserve occurrence order and the permitted source
    // descriptor rather than hashing traversal-local effect handles.
    hash.u64(selection.special_sources.len() as u64);
    for source in &selection.special_sources {
        let effect = context.effect(*source).ok()?;
        let permission = crate::game::life_paid_mana::permission(root.engine(), effect)?;
        let crate::state::RulesSource::Object(source) = &permission.source else {
            return None;
        };
        bindings.reference(&mut hash, source)?;
        hash.u32(permission.controller.0);
        hash.u32(permission.life_cost);
        hash.tag(permission.mana_kind as u8);
        hash.u32(permission.mana_amount);
        let effect = root.engine().rules_query().effect(effect)?;
        hash.u32(effect.program.index());
        match &effect.duration {
            crate::state::Duration::Permanent => hash.tag(1),
            crate::state::Duration::UntilEndOfTurn(turn)
                if turn.game == root.engine().state.active_game_id()
                    && turn.flow == root.engine().active_flow_id()
                    && turn.turn == root.engine().active_flow().turn.turn =>
            {
                hash.tag(2);
            }
            _ => return None,
        }
    }
    let payer = root.engine().player(root.payer())?;
    hash.u64(selection.floating.len() as u64);
    for index in &selection.floating {
        hash.u32(*index);
        bindings.unit(&mut hash, payer.mana.get(*index as usize)?, root.engine())?;
    }
    if !selection.floating_assignments.is_empty() {
        hash.bytes(b"floating-mana-assignments");
        hash.u64(selection.floating_assignments.len() as u64);
        for assignment in &selection.floating_assignments {
            hash.u32(assignment.pick);
            hash.u32(assignment.requirement.0);
        }
    }
    hash.u64(selection.sacrifices.len() as u64);
    for source in &selection.sacrifices {
        bindings.object(&mut hash, context.object(*source).ok()?)?;
    }
    hash.u64(selection.counters.len() as u64);
    for pick in &selection.counters {
        bindings.object(&mut hash, context.object(pick.object).ok()?)?;
        hash.u32(pick.kind.0);
    }
    let after = settled.engine().player(root.payer())?;
    hash.i64(payer.life.get());
    hash.i64(after.life.get());
    hash.u64(after.mana.len() as u64);
    for unit in &after.mana {
        bindings.unit(&mut hash, unit, settled.engine())?;
    }
    Some(hash.finish())
}

impl<'a> Bindings<'a> {
    fn new(root: &'a PaymentPosition, view: &MagicView) -> Option<Self> {
        let rows = view
            .zones
            .iter()
            .flat_map(|zone| zone.cards.iter())
            .chain(view.players.iter().flat_map(|player| player.hand.iter()))
            .map(|row| {
                (
                    row.handle,
                    row.lineage,
                    Some(row.definition.index()),
                    row.owner.0,
                )
            })
            .chain(view.battlefield.iter().map(|row| {
                (
                    row.handle,
                    row.lineage,
                    match row.definition {
                        VisiblePermanentDefinition::Card(definition) => Some(definition.index()),
                        _ => None,
                    },
                    row.owner.0,
                )
            }))
            .chain(view.stack.iter().map(|row| {
                (
                    row.handle,
                    row.lineage,
                    row.definition.map(vizier_content_magic::CardDefId::index),
                    row.owner.0,
                )
            }));
        let mut identities = BTreeMap::new();
        for (handle, lineage, definition, owner) in rows {
            let Some(definition) = definition else {
                continue;
            };
            if lineage == 0 {
                return None;
            }
            let object = *root.root_bindings().get(&AnalysisHandle(handle))?;
            let identity = Identity {
                lineage,
                definition,
                owner,
            };
            if identities
                .insert(object, identity)
                .is_some_and(|old| old != identity)
            {
                return None;
            }
        }
        Some(Self { root, identities })
    }

    fn object(&self, hash: &mut CanonicalHasher, object: ObjectId) -> Option<()> {
        let identity = self.identities.get(&object)?;
        // A root binding cannot retain authority after concealment.
        self.root
            .engine()
            .retained_recipient_definition(self.root.actor(), object)?;
        hash.u64(identity.lineage);
        hash.u32(identity.definition);
        hash.u32(identity.owner);
        let mut characteristics = CanonicalHasher::new(b"vizier-public-payment-characteristics-v1");
        self.root
            .engine()
            .current_characteristics(object)
            .ok()?
            .encode_canonical(&mut characteristics);
        hash.hash(characteristics.finish());
        Some(())
    }

    fn reference(&self, hash: &mut CanonicalHasher, reference: &ObjectReference) -> Option<()> {
        self.reference_from(hash, reference, self.root.engine())
    }

    fn reference_from(
        &self,
        hash: &mut CanonicalHasher,
        reference: &ObjectReference,
        engine: &crate::MagicEngine,
    ) -> Option<()> {
        match reference {
            ObjectReference::Live(object) => {
                hash.tag(1);
                self.object(hash, *object)
            }
            ObjectReference::LastKnown(id) => {
                let retained = engine.recipient_retained_state(self.root.actor(), *id)?;
                // Exact old incarnation only. Never join a retained source to
                // a physical successor or hash a native snapshot allocator ID.
                let identity = self.identities.get(&retained.object.id)?;
                engine.retained_definition(self.root.actor(), retained)?;
                hash.tag(2);
                hash.u64(identity.lineage);
                hash.u32(identity.definition);
                hash.u32(identity.owner);
                Some(())
            }
        }
    }

    fn ability(&self, hash: &mut CanonicalHasher, object: ObjectId, ordinal: u32) -> Option<()> {
        self.object(hash, object)?;
        let ability = self
            .root
            .engine()
            .effective_activated_ability_definition(object, ordinal)?;
        hash.u32(ordinal);
        hash.u32(ability.id.index());
        Some(())
    }

    fn unit(
        &self,
        hash: &mut CanonicalHasher,
        unit: &ManaUnit,
        engine: &crate::MagicEngine,
    ) -> Option<()> {
        hash.tag(unit.kind as u8);
        hash.i64(unit.amount.get());
        self.reference_from(hash, &unit.source, engine)?;
        hash.tag(u8::from(unit.snow));
        hash.tag(unit.expires as u8);
        hash.bool(unit.cast_only.is_some());
        if let Some(restriction) = &unit.cast_only {
            hash.bool(restriction.spell.is_some());
            if let Some(spell) = &restriction.spell {
                self.reference_from(hash, spell, engine)?;
            }
        }
        hash.u64(unit.restrictions.len() as u64);
        for restriction in &unit.restrictions {
            hash.u32(restriction.0);
        }
        hash.u64(unit.riders.len() as u64);
        for rider in &unit.riders {
            hash.u32(rider.0);
        }
        Some(())
    }
}

#[cfg(test)]
#[path = "recipient_payment_comparison_tests.rs"]
mod tests;

fn requirements(hash: &mut CanonicalHasher, requirements: &[ManaRequirement]) {
    hash.u64(requirements.len() as u64);
    for requirement in requirements {
        match requirement {
            ManaRequirement::Generic(amount) => {
                hash.tag(1);
                hash.i64(amount.get());
            }
            ManaRequirement::Colored(color, amount) => {
                hash.tag(2);
                hash.tag(*color as u8);
                hash.i64(amount.get());
            }
            ManaRequirement::Colorless(amount) => {
                hash.tag(3);
                hash.i64(amount.get());
            }
            ManaRequirement::Hybrid(first, second, amount) => {
                hash.tag(5);
                hash.tag(*first as u8);
                hash.tag(*second as u8);
                hash.i64(amount.get());
            }
            ManaRequirement::Snow(amount) => {
                hash.tag(4);
                hash.i64(amount.get());
            }
        }
    }
}
