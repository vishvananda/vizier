//! Typed, observation-only keys for the admitted native simulation profile.
//! These are ephemeral search keys, not persistent replay commitments.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use vizier_core::{CanonicalHasher, Hash256, PlayerId};

use crate::{
    AnalysisIdentity, AnalysisPermanentFacts, MagicView, SimulationKnowledgeAdmission,
    SimulationObservation, ViewerProjection, VisibleCombat, VisibleManaPaymentDecision,
    VisibleObjectGroupDecision, VisibleStackObject, VisibleTarget,
};

use super::HypotheticalPosition;

pub(super) fn information_key(position: &HypotheticalPosition, viewer: PlayerId) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-hypothesis-information-v5");
    hash.u32(viewer.0);
    let Ok(export) = position.simulation_export(viewer) else {
        return native_information_key(position, viewer);
    };
    hash.tag(1);
    hash_observation(&mut hash, &export.observation);
    let mut projection = ViewerProjection::new(viewer, 1);
    let view = position.engine.project_with(&mut projection);
    let inverse: BTreeMap<_, _> = export
        .bindings
        .iter()
        .map(|(handle, object)| (*object, handle.0))
        .collect();
    let mut refs = BTreeMap::new();
    for zone in &view.zones {
        for card in &zone.cards {
            if let Some(reference) = projection
                .resolve(card.handle)
                .and_then(|object| inverse.get(&object))
            {
                refs.insert(card.handle, *reference);
            }
        }
    }
    for card in &view.battlefield {
        if let Some(reference) = projection
            .resolve(card.handle)
            .and_then(|object| inverse.get(&object))
        {
            refs.insert(card.handle, *reference);
        }
    }
    // Stack references are public order identities, not opaque object slots.
    let next = inverse.values().max().copied().unwrap_or(0) + 1;
    for (index, card) in view.stack.iter().enumerate() {
        refs.insert(
            card.handle,
            next + u64::try_from(index).expect("bounded stack"),
        );
    }
    sequence(&mut hash, &view.stack, |hash, card| {
        hash_stack(hash, card, &refs);
    });
    optional(&mut hash, view.combat.as_ref(), |hash, combat| {
        hash_combat(hash, combat, &refs);
    });
    hash_decisions(&mut hash, &view, &refs);
    optional(&mut hash, view.terminal.as_ref(), |hash, terminal| {
        sequence(hash, &terminal.winners, |hash, player| hash.u32(player.0));
        match terminal.reason {
            crate::state::EndReason::LifeTotal => hash.tag(1),
            crate::state::EndReason::EmptyLibrary => hash.tag(2),
            crate::state::EndReason::Concession => hash.tag(3),
            crate::state::EndReason::Rule(rule) => {
                hash.tag(4);
                hash.u32(rule.0);
            }
        }
    });
    hash.finish()
}

/// A root without the frozen V8 export is keyed by what its recipient sees:
/// the reference graph, the hidden cards it has a right to see and its own
/// hand, which the graph leaves out. The graph has no canonical encoding
/// yet, so its derived debug form stands in; every type in it iterates in a
/// fixed order, and this key never leaves the process.
fn native_information_key(position: &HypotheticalPosition, viewer: PlayerId) -> Hash256 {
    let engine = &position.engine;
    let mut hash = CanonicalHasher::new(b"vizier-hypothesis-information-native-v1");
    hash.u32(viewer.0);
    match engine.semantic_reference_graph(viewer) {
        Ok(graph) => {
            hash.tag(1);
            hash.bytes(format!("{graph:?}").as_bytes());
        }
        Err(_) => hash.tag(0),
    }
    match engine.recipient_hidden_rights(viewer) {
        Ok(rights) => {
            hash.tag(1);
            hash.bytes(format!("{rights:?}").as_bytes());
        }
        Err(_) => hash.tag(0),
    }
    let mut hand = engine
        .objects_in(engine.location(crate::state::ZoneKind::Hand, Some(viewer)))
        .iter()
        .filter_map(|object| engine.card_definition(*object))
        .collect::<Vec<_>>();
    hand.sort_unstable();
    sequence(&mut hash, &hand, |hash, card| hash.u32(card.index()));
    hash.finish()
}

pub(super) fn hash_observation(hash: &mut CanonicalHasher, value: &SimulationObservation) {
    hash.hash(value.cardpack_hash);
    hash.u32(value.viewer.0);
    hash.tag(match value.profile {
        crate::SimulationProfileId::PrintedCombatV1 => 1,
        crate::SimulationProfileId::Unsupported => 2,
        crate::SimulationProfileId::DeclaredPrintedCombatV1 => 3,
        crate::SimulationProfileId::DeclaredTapDamageV1 => 4,
        crate::SimulationProfileId::DeclaredTargetedSpellsV1 => 5,
    });
    sequence(hash, &value.declared_decks, |hash, deck| {
        hash.u32(deck.player.0);
        sequence(hash, &deck.definitions, |hash, card| hash.u32(card.index()));
    });
    optional(hash, value.cleanup.as_ref(), |hash, choice| {
        hash.u32(choice.player.0);
        hash.u32(choice.minimum);
        hash.u32(choice.maximum);
        sequence(hash, &choice.candidates, |hash, card| hash.u64(card.0));
    });
    optional(hash, value.opening_bottom.as_ref(), |hash, choice| {
        hash.u32(choice.player.0);
        hash.u32(choice.count);
        if choice.begins_on_battlefield {
            hash.tag(1);
        }
        sequence(hash, &choice.candidates, |hash, card| hash.u64(card.0));
    });
    hash.tag(match value.memory_basis {
        crate::SimulationMemoryBasis::StandardMulliganOnly => 1,
        crate::SimulationMemoryBasis::Unsupported => 2,
    });
    hash.bool(value.ante);
    hash.tag(match value.knowledge {
        SimulationKnowledgeAdmission::Complete => 1,
        SimulationKnowledgeAdmission::UnsupportedPositionTracking => 2,
        SimulationKnowledgeAdmission::UnsupportedKnowledgeLifetime => 3,
    });
    sequence(hash, &value.players, |hash, player| {
        hash.u32(player.id.0);
        hash_opening_hand(hash, &player.opening_hand);
        hash.i64(player.life);
        hash.i64(player.lands_played);
        hash.i64(player.cards_drawn);
        hash.i64(player.spells_cast);
        hash.i64(player.attacks_declared);
        for mana in player.floating_mana {
            hash.i64(mana);
        }
        optional(hash, player.known_mana_order.as_ref(), |hash, order| {
            sequence(hash, order, |hash, kind| hash.tag(*kind as u8));
        });
    });
    let timing = &value.timing;
    hash.u64(timing.ordinal);
    hash.u32(timing.active_player.0);
    hash.tag(timing.phase as u8);
    optional(hash, timing.step.as_ref(), |hash, step| {
        hash.tag(*step as u8);
    });
    optional(hash, timing.priority_holder.as_ref(), |hash, player| {
        hash.u32(player.0);
    });
    sequence(hash, &timing.passed, |hash, player| hash.u32(player.0));
    hash.u32(timing.stack_count);
    hash.bool(timing.combat_active);
    sequence(hash, &value.stack, hash_stack_entry);
    sequence(hash, &value.past_permanents, |hash, past| {
        hash.u64(past.handle.0);
        hash_permanent(hash, &past.facts);
        hash.bool(past.controlled_since_turn_start);
    });
    sequence(hash, &value.past_spells, |hash, past| {
        hash.u64(past.handle.0);
        hash.u32(past.definition.index());
        hash.u32(past.owner.0);
        hash.u32(past.controller.0);
        sequence(hash, &past.targets, hash_stack_target);
    });
    optional(hash, value.target_choice.as_ref(), |hash, choice| {
        hash.u32(choice.player.0);
        hash_announcement(hash, &choice.announcement);
        sequence(hash, &choice.candidates, hash_simulation_target);
    });
    optional(hash, value.payment.as_ref(), |hash, payment| {
        hash.u32(payment.player.0);
        hash_announcement(hash, &payment.announcement);
        sequence(hash, &payment.targets, hash_stack_target);
        sequence(hash, &payment.selected, |hash, activation| {
            hash.u64(activation.source.0);
            hash.u32(activation.ordinal);
            optional(hash, activation.mana.as_ref(), |hash, mana| {
                hash_pick(hash, *mana);
            });
        });
        // Written only when chosen, so a payment without floating mana
        // chosen keeps the key it always had.
        if !payment.floating.is_empty() {
            hash.bytes(b"floating");
            sequence(hash, &payment.floating, |hash, position| {
                hash.u32(*position);
            });
        }
    });
    sequence(hash, &value.battlefield, |hash, card| {
        hash.u64(card.handle.0);
        hash_permanent(hash, &card.facts);
        hash.bool(card.controlled_since_turn_start);
    });
    optional(hash, value.combat.as_ref(), |hash, combat| {
        hash.tag(combat.stage as u8);
        hash.bool(combat.damage_pending);
        sequence(hash, &combat.assigned_damage, |hash, assignment| {
            hash.u64(assignment.source.0);
            match assignment.target {
                crate::SimulationTarget::Card(card) => {
                    hash.tag(1);
                    hash.u64(card.0);
                }
                crate::SimulationTarget::Player(player) => {
                    hash.tag(2);
                    hash.u32(player.0);
                }
            }
            hash.i64(assignment.amount);
        });
        sequence(hash, &combat.attackers, |hash, card| {
            hash.u64(card.attacker.0);
            hash.u32(card.defender.0);
            hash.tag(match card.block_status {
                crate::SimulationBlockStatus::Unblocked => 1,
                crate::SimulationBlockStatus::Blocked => 2,
            });
        });
        sequence(hash, &combat.blockers, |hash, (blocker, attacker)| {
            hash.u64(blocker.0);
            hash.u64(attacker.0);
        });
    });
    sequence(hash, &value.zones, |hash, zone| {
        hash.tag(zone.kind as u8);
        optional(hash, zone.owner.as_ref(), |hash, player| hash.u32(player.0));
        hash.u32(zone.count);
        sequence(hash, &zone.known, |hash, card| {
            hash.u64(card.handle.0);
            hash.u32(card.definition.index());
            hash.u32(card.owner.0);
        });
        sequence(hash, &zone.positions, |hash, position| {
            hash.u32(position.index);
            hash.u64(position.card.0);
        });
        sequence(hash, &zone.allowed_unknown_owners, |hash, player| {
            hash.u32(player.0);
        });
    });
}

fn hash_simulation_target(hash: &mut CanonicalHasher, target: &crate::SimulationTarget) {
    match target {
        crate::SimulationTarget::Card(card) => {
            hash.tag(1);
            hash.u64(card.0);
        }
        crate::SimulationTarget::Player(player) => {
            hash.tag(2);
            hash.u32(player.0);
        }
    }
}

fn hash_announcement(hash: &mut CanonicalHasher, announcement: &crate::SimulationAnnouncement) {
    match announcement {
        crate::SimulationAnnouncement::Spell { card } => {
            hash.tag(1);
            hash.u64(card.0);
        }
        crate::SimulationAnnouncement::ActivatedAbility {
            source,
            ability_ordinal,
        } => {
            hash.tag(2);
            hash.u64(source.0);
            hash.u32(*ability_ordinal);
        }
    }
}

fn hash_stack_entry(hash: &mut CanonicalHasher, entry: &crate::SimulationStackEntry) {
    hash.u64(entry.handle.0);
    hash.u32(entry.controller.0);
    match &entry.kind {
        crate::SimulationStackKind::Spell { card, targets } => {
            hash.tag(1);
            hash.u64(card.0);
            sequence(hash, targets, hash_stack_target);
        }
        crate::SimulationStackKind::ActivatedAbility {
            source,
            ability_ordinal,
            targets,
        } => {
            hash.tag(2);
            match source {
                crate::SimulationSourceRef::Present(card) => {
                    hash.tag(1);
                    hash.u64(card.0);
                }
                crate::SimulationSourceRef::Departed(past) => {
                    hash.tag(2);
                    hash.u64(past.0);
                }
            }
            hash.u32(*ability_ordinal);
            sequence(hash, targets, hash_stack_target);
        }
    }
}

fn hash_stack_target(hash: &mut CanonicalHasher, target: &crate::SimulationStackTarget) {
    match target {
        crate::SimulationStackTarget::Player(player) => {
            hash.tag(1);
            hash.u32(player.0);
        }
        crate::SimulationStackTarget::PresentCard(card) => {
            hash.tag(2);
            hash.u64(card.0);
        }
        crate::SimulationStackTarget::DepartedCard(past) => {
            hash.tag(3);
            hash.u64(past.0);
        }
    }
}

fn hash_opening_hand(hash: &mut CanonicalHasher, hand: &crate::state::OpeningHandState) {
    hash.u32(hand.starting_size);
    hash.u32(hand.free_mulligans);
    hash.u32(hand.mulligans_taken);
    hash.tag(match hand.status {
        crate::state::OpeningHandStatus::ChoosingStartingPlayer => 6,
        crate::state::OpeningHandStatus::Deciding => 1,
        crate::state::OpeningHandStatus::Kept => 2,
        crate::state::OpeningHandStatus::MulliganDeclared => 3,
        crate::state::OpeningHandStatus::Bottoming => 4,
        crate::state::OpeningHandStatus::PregameFinished => 5,
    });
}

fn hash_permanent(hash: &mut CanonicalHasher, facts: &AnalysisPermanentFacts) {
    match facts.identity {
        AnalysisIdentity::Unknown => hash.tag(0),
        AnalysisIdentity::Card(id) => {
            hash.tag(1);
            hash.u32(id.index());
        }
        AnalysisIdentity::Token(id) => {
            hash.tag(2);
            hash.u32(id.index());
        }
    }
    hash.u32(facts.owner.0);
    hash.u32(facts.controller.0);
    hash.bool(facts.tapped);
    hash.bool(facts.phased_out);
    hash.bool(facts.face_down);
    hash.i64(facts.damage);
    optional(hash, facts.power.as_ref(), |hash, value| hash.i64(*value));
    optional(hash, facts.toughness.as_ref(), |hash, value| {
        hash.i64(*value);
    });
    sequence(hash, &facts.counters, |hash, (kind, amount)| {
        hash.u32(kind.0);
        hash.i64(*amount);
    });
    sequence(hash, &facts.colors, |hash, color| {
        hash.tag(color.runtime_bit());
    });
}

fn hash_stack(hash: &mut CanonicalHasher, card: &VisibleStackObject, refs: &BTreeMap<u64, u64>) {
    optional(hash, card.definition.as_ref(), |hash, id| {
        hash.u32(id.index());
    });
    hash.u32(card.owner.0);
    hash.u32(card.controller.0);
    hash.bool(card.face_down);
    optional(hash, card.object_kind.as_ref(), |hash, kind| {
        hash.tag(*kind as u8);
    });
    optional(hash, card.source.as_ref(), |hash, source| {
        reference(hash, *source, refs);
    });
    optional(hash, card.source_definition.as_ref(), |hash, id| {
        hash.u32(id.index());
    });
    sequence(hash, &card.targets, |hash, target| match target {
        VisibleTarget::Player(player) => {
            hash.tag(1);
            hash.u32(player.0);
        }
        VisibleTarget::Handle(handle) => {
            hash.tag(2);
            reference(hash, *handle, refs);
        }
        VisibleTarget::Team(team) => {
            hash.tag(3);
            hash.u32(*team);
        }
    });
    sequence(hash, &card.variables, |hash, variable| {
        hash.u32(variable.id.0);
        hash.i64(variable.value.get());
    });
    sequence(hash, &card.colors, |hash, color| {
        hash.tag(color.runtime_bit());
    });
}

fn hash_combat(hash: &mut CanonicalHasher, combat: &VisibleCombat, refs: &BTreeMap<u64, u64>) {
    hash.tag(combat.stage as u8);
    sequence(hash, &combat.defenders, |hash, player| hash.u32(player.0));
    let mut attackers: Vec<_> = combat
        .attackers
        .iter()
        .map(|card| (refs.get(&card.attacker).copied(), card.defender))
        .collect();
    attackers.sort_unstable();
    sequence(hash, &attackers, |hash, (attacker, defender)| {
        optional(hash, attacker.as_ref(), |hash, handle| hash.u64(*handle));
        hash.u32(defender.0);
    });
    let mut blockers: Vec<_> = combat
        .blockers
        .iter()
        .map(|card| {
            let mut attackers: Vec<_> = card
                .attackers
                .iter()
                .map(|handle| refs.get(handle).copied())
                .collect();
            attackers.sort_unstable();
            (refs.get(&card.blocker).copied(), attackers)
        })
        .collect();
    blockers.sort();
    sequence(hash, &blockers, |hash, (blocker, attackers)| {
        optional(hash, blocker.as_ref(), |hash, handle| hash.u64(*handle));
        sequence(hash, attackers, |hash, attacker| {
            optional(hash, attacker.as_ref(), |hash, handle| hash.u64(*handle));
        });
    });
}

fn hash_decisions(hash: &mut CanonicalHasher, view: &MagicView, refs: &BTreeMap<u64, u64>) {
    optional(hash, view.decision_source.as_ref(), |hash, source| {
        hash.u32(source.definition.index());
        optional(hash, source.ability_ordinal.as_ref(), |hash, ordinal| {
            hash.u32(*ordinal);
        });
        hash.bool(source.is_ability);
    });
    optional(hash, view.payment.as_ref(), |hash, payment| {
        hash_payment(hash, payment, refs);
    });
    optional(hash, view.object_group.as_ref(), |hash, choice| {
        hash_group(hash, choice, refs);
    });
}

fn hash_payment(
    hash: &mut CanonicalHasher,
    payment: &VisibleManaPaymentDecision,
    refs: &BTreeMap<u64, u64>,
) {
    hash.u32(payment.subject.0);
    hash.u32(payment.authority.0);
    hash.bool(payment.cancelable);
    hash.bool(payment.auto_pay_available);
    if !payment.replicate_available.is_empty() {
        hash.u32(0x70256);
        sequence(hash, &payment.replicate_available, |hash, ability| {
            hash.u32(ability.index());
        });
    }
    sequence(hash, &payment.remaining, |hash, mana| {
        hash.tag(mana.kind as u8);
        hash.i64(mana.amount);
    });
    // IDs, labels and local projection order are omitted. Permitted semantic
    // source choices are canonicalized by their observation references.
    let mut sources: Vec<_> = payment
        .sources
        .iter()
        .map(|source| {
            (
                source.source.and_then(|handle| refs.get(&handle)).copied(),
                source.ability_ordinal,
                source.mana_kind,
            )
        })
        .collect();
    sources.sort();
    sequence(hash, &sources, |hash, (source, ordinal, mana)| {
        optional(hash, source.as_ref(), |hash, handle| hash.u64(*handle));
        hash.u32(*ordinal);
        optional(hash, mana.as_ref(), |hash, pick| hash_pick(hash, *pick));
    });
    let mut sacrifices: Vec<_> = payment
        .sacrifices
        .iter()
        .map(|card| refs.get(&card.object).copied())
        .collect();
    sacrifices.sort_unstable();
    sequence(hash, &sacrifices, |hash, handle| {
        optional(hash, handle.as_ref(), |hash, value| hash.u64(*value));
    });
    let mut counters: Vec<_> = payment
        .sacrifices
        .iter()
        .filter_map(|card| Some((refs.get(&card.object).copied(), card.counter?.0)))
        .collect();
    if !counters.is_empty() {
        counters.sort_unstable();
        hash.bytes(b"counter-offers");
        sequence(hash, &counters, |hash, (handle, kind)| {
            optional(hash, handle.as_ref(), |hash, value| hash.u64(*value));
            hash.u32(*kind);
        });
    }
}

fn hash_group(
    hash: &mut CanonicalHasher,
    choice: &VisibleObjectGroupDecision,
    refs: &BTreeMap<u64, u64>,
) {
    hash.u32(choice.subject.0);
    hash.u32(choice.authority.0);
    hash.bool(choice.cancelable);
    hash.tag(choice.kind as u8);
    hash.u32(choice.minimum);
    hash.u32(choice.maximum);
    hash.bool(choice.ordered);
    let mut candidates: Vec<_> = choice
        .candidates
        .iter()
        .map(|card| refs.get(card).copied())
        .collect();
    candidates.sort_unstable();
    sequence(hash, &candidates, |hash, handle| {
        optional(hash, handle.as_ref(), |hash, value| hash.u64(*value));
    });
    sequence(hash, &choice.prior_selections, |hash, selection| {
        hash.u32(selection.player.0);
        sequence(hash, &selection.objects, |hash, handle| {
            reference(hash, *handle, refs);
        });
    });
}

fn reference(hash: &mut CanonicalHasher, handle: u64, refs: &BTreeMap<u64, u64>) {
    optional(hash, refs.get(&handle), |hash, value| hash.u64(*value));
}

fn optional<T>(
    hash: &mut CanonicalHasher,
    value: Option<&T>,
    encode: impl FnOnce(&mut CanonicalHasher, &T),
) {
    if let Some(value) = value {
        hash.tag(1);
        encode(hash, value);
    } else {
        hash.tag(0);
    }
}

fn sequence<T>(
    hash: &mut CanonicalHasher,
    values: &[T],
    mut encode: impl FnMut(&mut CanonicalHasher, &T),
) {
    hash.u64(u64::try_from(values.len()).expect("bounded sequence"));
    for value in values {
        encode(hash, value);
    }
}

/// A kind keeps the key it had before a payment could name a combination.
fn hash_pick(hash: &mut vizier_core::CanonicalHasher, pick: crate::state::ManaPick) {
    match pick {
        crate::state::ManaPick::Kind(kind) => hash.tag(kind as u8),
        crate::state::ManaPick::Replacement { kind, amount_index } => {
            hash.tag(u8::MAX - 1);
            hash.tag(kind as u8);
            hash.tag(amount_index);
        }
        crate::state::ManaPick::Combination(combination) => {
            hash.tag(u8::MAX);
            hash.u32(combination.code());
        }
    }
}
