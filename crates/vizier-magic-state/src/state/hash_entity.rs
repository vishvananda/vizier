use crate::state::hash_key::{SequenceClass, StateHasher};
use vizier_core::{CanonicalEncode, CanonicalHasher, ObjectId};

use super::{
    AffectedSetPolicy, CardComponentState, CardLikeRepresentation, CardSubstrate, CastMethod,
    Color, ComponentArrangement, ComponentOrigin, ComponentOwner, ContinuousLayer, CopiableValues,
    CopyState, CostComponent, CostComponentKind, CostStage, CurrentCharacteristics, DamageState,
    DesignationState, Duration, EffectKind, EffectState, ExtensionRecord, FaceOrientation,
    FaceState, LastKnownState, LayerPart, LockedCost, ManaExpiry, ManaKind, ManaRequirement,
    ObjectLocation, ObjectProvenance, ObjectReference, ObjectRole, ObjectState, OwnerBindingState,
    PaymentRecord, PermanentState, PowerToughnessLayer, RecordFieldKind, RecordMigration,
    RecordOwner, RecordOwnerKind, RecordRetention, RecordScalarType, RecordSchema, RecordStatus,
    RecordValue, RecordVisibility, RelationEndpoint, RelationKind, RelationSnapshot, RelationState,
    Representation, RuleQueryKind, RulesSource, SourceSnapshotPolicy, StackAbilityKind,
    StackChoices, TypedValue, VirtualObjectKind,
};

#[path = "hash_entity_cost.rs"]
mod cost;
#[path = "hash_entity_record.rs"]
mod record;
#[path = "hash_entity_value.rs"]
mod value;

pub(super) use cost::*;
#[cfg(feature = "test-support")]
pub use record::hash_record;
pub(super) use record::*;
pub(super) use value::*;

pub(super) fn hash_component<H: StateHasher>(hash: &mut H, value: &CardComponentState) {
    hash.component(value.id);
    match value.owner {
        ComponentOwner::Player(player) => {
            hash.tag(1);
            hash.u32(player.0);
        }
        ComponentOwner::Binding(binding) => {
            hash.tag(2);
            hash.u32(binding.index());
        }
    }
    hash.u32(value.definition.index());
    hash_component_origin(hash, value.origin);
    hash_option_object(hash, value.current_object);
    hash_designations(hash, &value.designations);
}

fn hash_component_origin<H: StateHasher>(hash: &mut H, value: ComponentOrigin) {
    match value {
        ComponentOrigin::Deck { seat, slot } => {
            hash.tag(1);
            hash.u32(seat.0);
            hash.deck_slot(slot);
        }
        ComponentOrigin::OutsideGame => hash.tag(2),
        ComponentOrigin::CreatedByRule { event } => {
            hash.tag(3);
            hash.event(event);
        }
        ComponentOrigin::CarriedIntoRestart { event } => {
            hash.tag(4);
            hash.event(event);
        }
        ComponentOrigin::Scenario { slot } => {
            hash.tag(5);
            hash.u32(slot);
        }
    }
}

pub(super) fn hash_owner_binding<H: StateHasher>(hash: &mut H, value: &OwnerBindingState) {
    hash.u32(value.id.index());
    hash.u32(value.game.index());
    hash.u32(value.kind.0);
    hash.u32(value.effective_owner.0);
    hash_rules_source(hash, &value.source);
    hash.event(value.changed_at);
    hash_option_event(hash, value.retired_at);
}

pub fn hash_object<H: StateHasher>(hash: &mut H, value: &ObjectState) {
    hash_object_id(hash, value.id);
    hash.u32(value.game.index());
    hash_location(hash, value.location);
    hash_representation(hash, &value.representation);
    hash_role(hash, &value.role);
    hash.u64(value.counters.len().try_into().expect("counter count"));
    for (kind, count) in &value.counters {
        hash.u32(kind.0);
        hash.i64(count.get());
    }
    if let Some(stamps) = &value.keyword_counter_stamps {
        hash.u64(stamps.len().try_into().expect("keyword counter count"));
        for (kind, timestamp) in stamps.iter() {
            hash.u32(kind.0);
            hash.keyword_counter_timestamp(*timestamp);
        }
    }
    hash_designations(hash, &value.designations);
    hash_provenance(hash, &value.provenance);
    hash.provenance_timestamp(value.created_at);
    hash.provenance_timestamp(value.entered_location_at);
}

fn hash_representation<H: StateHasher>(hash: &mut H, value: &Representation) {
    match value {
        Representation::CardLike(value) => {
            hash.tag(1);
            hash_card_like(hash, value);
        }
        Representation::Ability {
            instance,
            definition,
            source,
        } => {
            hash.tag(2);
            hash.sequence(SequenceClass::AbilityInstance, instance.0);
            hash.u32(definition.index());
            hash_object_reference(hash, source);
        }
        Representation::InherentAbility(ability) => {
            hash.tag(4);
            super::speed::hash_ability(hash, ability);
        }
        Representation::Emblem {
            definition,
            owner,
            source,
        } => {
            hash.tag(3);
            hash.u32(definition.index());
            hash.u32(owner.0);
            match source {
                Some(source) => hash_object_reference(hash, source),
                None => hash.tag(0),
            }
        }
    }
}

fn hash_card_like<H: StateHasher>(hash: &mut H, value: &CardLikeRepresentation) {
    hash_card_substrate(hash, &value.substrate);
    hash_face_state(hash, &value.face);
    match value.copy.as_deref() {
        Some(copy) => {
            hash.tag(1);
            hash_copy_state(hash, copy);
        }
        None => hash.tag(0),
    }
}

fn hash_card_substrate<H: StateHasher>(hash: &mut H, value: &CardSubstrate) {
    match value {
        CardSubstrate::Opaque { owner } => {
            hash.tag(4);
            hash.u32(owner.0);
        }
        CardSubstrate::Components {
            definition,
            components,
            arrangement,
        } => {
            hash.tag(1);
            hash.u32(definition.index());
            hash.u64(components.len().try_into().expect("component count"));
            for component in components.iter() {
                hash.component(*component);
            }
            hash_arrangement(hash, arrangement);
        }
        CardSubstrate::Token {
            definition,
            owner,
            created_by,
            creation_colors,
            creation_x,
        } => {
            // A created size has its own tag, so other tokens hash as before.
            hash.tag(match creation_x.as_deref() {
                None => 2,
                Some(size) if size.toughness.is_none() => 4,
                Some(_) => 6,
            });
            hash.u32(definition.index());
            hash.u32(owner.0);
            hash_object_reference(hash, created_by);
            hash.bool(creation_colors.is_some());
            if let Some(colors) = creation_colors {
                hash.tag(colors.bits());
            }
            if let Some(size) = creation_x.as_deref() {
                hash.i64(size.x);
                if let Some(toughness) = size.toughness {
                    hash.i64(toughness);
                }
            }
        }
        CardSubstrate::Virtual {
            definition,
            owner,
            kind,
            created_by,
        } => {
            hash.tag(3);
            hash.u32(definition.index());
            hash.u32(owner.0);
            hash_virtual_kind(hash, *kind);
            hash.event(*created_by);
        }
    }
}

fn hash_arrangement<H: StateHasher>(hash: &mut H, value: &ComponentArrangement) {
    match value {
        ComponentArrangement::Single { component } => {
            hash.tag(1);
            hash.component(*component);
        }
        ComponentArrangement::Merged { top } => {
            hash.tag(2);
            hash.component(*top);
        }
        ComponentArrangement::Mutated { parts, mutations } => {
            hash.tag(4);
            hash.u32(*mutations);
            hash.u64(parts.len() as u64);
            for part in parts.iter() {
                hash_card_like(hash, part);
            }
        }
        ComponentArrangement::Melded { result } => {
            hash.tag(3);
            hash.u32(result.index());
        }
    }
}

fn hash_virtual_kind<H: StateHasher>(hash: &mut H, value: VirtualObjectKind) {
    hash.tag(match value {
        VirtualObjectKind::Conjured => 1,
        VirtualObjectKind::RulesCreated => 2,
        VirtualObjectKind::SpellCopy => 3,
    });
}

pub(in crate::state) fn hash_face_state<H: StateHasher>(hash: &mut H, value: &FaceState) {
    hash.u32(value.face.index());
    hash_option_u32(hash, value.face_down.map(|rule| rule.0));
    hash.tag(match value.orientation {
        FaceOrientation::Normal => 1,
        FaceOrientation::Transformed => 2,
        FaceOrientation::Flipped => 3,
    });
    hash_option_u32(hash, value.cast_method.map(|rule| rule.0));
    match value.mask_payment.as_deref() {
        Some(payment) => {
            hash.tag(1);
            hash.u64(payment.len().try_into().expect("Mask payment count"));
            for unit in payment {
                hash_mana_kind(hash, unit.kind);
                hash.i64(unit.amount.get());
                hash.bool(unit.snow);
                hash.u64(
                    unit.restrictions
                        .len()
                        .try_into()
                        .expect("mana restrictions"),
                );
                for restriction in &unit.restrictions {
                    hash.u32(restriction.0);
                }
            }
        }
        None => hash.tag(0),
    }
}

pub(super) fn hash_copy_state<H: StateHasher>(hash: &mut H, value: &CopyState) {
    hash_copiable(hash, &value.copiable);
    hash_object_reference(hash, &value.copied_from);
    hash.provenance_timestamp(value.established_at);
    // An object without hidden layers keeps its earlier encoding.
    if !value.beneath.is_empty() {
        hash.tag(1);
        // The layer's copy effect ends it by this timestamp.
        hash.timestamp(value.established_at);
        hash.u64(value.beneath.len() as u64);
        for layer in &value.beneath {
            hash_copiable(hash, &layer.copiable);
            hash_object_reference(hash, &layer.copied_from);
            hash.timestamp(layer.established_at);
            hash_other_face(hash, layer);
            hash_creator(hash, layer);
        }
    }
    hash_other_face(hash, value);
    hash_creator(hash, value);
}

/// A copy that records no creator keeps its earlier encoding.
fn hash_creator<H: StateHasher>(hash: &mut H, layer: &CopyState) {
    if let Some(creator) = &layer.creator {
        hash.tag(3);
        hash_object_reference(hash, creator);
    }
}

/// A token without a second face keeps its earlier encoding.
fn hash_other_face<H: StateHasher>(hash: &mut H, layer: &CopyState) {
    if let Some(value) = &layer.other_face {
        hash.tag(2);
        hash_copiable(hash, value);
        hash.bool(layer.other_face_nonmodal);
    }
}

impl CanonicalEncode for CopyState {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash_copy_state(hash, self);
    }
}

fn hash_copiable<H: StateHasher>(hash: &mut H, value: &CopiableValues) {
    hash.bool(value.mana_cost.is_some());
    if let Some(cost) = value.mana_cost {
        hash.u32(cost.index());
    }
    hash_characteristics_body(
        hash,
        value.name.index(),
        value.colors.bits(),
        &value.type_line,
        &value.abilities,
        &value.keywords,
        [value.power, value.toughness, value.loyalty, value.defense],
    );
}

pub(super) fn hash_role<H: StateHasher>(hash: &mut H, value: &ObjectRole) {
    match value {
        ObjectRole::ZoneCard => hash.tag(1),
        ObjectRole::Permanent(permanent) => {
            hash.tag(2);
            hash_permanent(hash, permanent);
        }
        ObjectRole::Spell(spell) => {
            hash.tag(3);
            hash.u32(spell.controller.0);
            hash_location(hash, spell.cast_from);
            hash_cast_method(hash, spell.cast_via);
            hash.u32(spell.program.index());
            hash_stack_choices(hash, &spell.choices);
            hash_locked_cost(hash, &spell.cost);
            hash_payment(hash, &spell.payment);
            hash.event(spell.cast_event);
        }
        ObjectRole::InherentAbility(ability) => {
            hash.tag(6);
            super::speed::hash_ability(hash, ability);
        }
        ObjectRole::StackAbility(ability) => {
            hash.tag(4);
            hash.sequence(SequenceClass::AbilityInstance, ability.instance.0);
            hash.u32(ability.owner.0);
            hash.u32(ability.controller.0);
            hash_stack_ability_kind(hash, ability.kind);
            hash.bool(ability.is_copy);
            hash.u32(ability.definition.index());
            hash_object_reference(hash, &ability.source);
            hash_typed_values(hash, &ability.captured);
            hash.u32(ability.program.index());
            hash_stack_choices(hash, &ability.choices);
            match &ability.activation_cost {
                Some(cost) => {
                    hash.tag(1);
                    hash_locked_cost(hash, cost);
                }
                None => hash.tag(0),
            }
            if let Some(epoch) = ability.source_tap_epoch {
                hash.tag(1);
                hash.remembered_tap_epoch(&ability.source, epoch);
            } else {
                hash.tag(0);
            }
            hash.control_window_timestamp(ability.source_control_epoch, true);
            hash_payment(hash, &ability.payment);
            hash.event(ability.created_by);
        }
        ObjectRole::Emblem { controller } => {
            hash.tag(5);
            hash.u32(controller.0);
        }
    }
}

pub(super) fn hash_permanent<H: StateHasher>(hash: &mut H, value: &PermanentState) {
    hash.u32(value.base_controller.0);
    hash.control_timestamp(value.controlled_since);
    hash.bool(value.tapped);
    hash.tap_epoch(value.tap_state_epoch);
    hash.bool(value.phased_out);
    hash_damage(hash, &value.damage);
    hash.timestamp(value.battlefield_timestamp);
    hash_option_u64(hash, value.last_declared_attacker_turn.map(|turn| turn.0));
}

pub(super) fn hash_damage<H: StateHasher>(hash: &mut H, value: &DamageState) {
    hash.i64(value.marked.get());
    hash.u64(
        value
            .deathtouch_sources
            .len()
            .try_into()
            .expect("source count"),
    );
    for source in &value.deathtouch_sources {
        hash_object_reference(hash, source);
    }
    hash_option_event(hash, value.last_marked_at);
}

fn hash_cast_method<H: StateHasher>(hash: &mut H, value: CastMethod) {
    match value {
        CastMethod::Normal => hash.tag(1),
        CastMethod::Alternative(rule) => {
            hash.tag(2);
            hash.u32(rule.0);
        }
        CastMethod::Copy => hash.tag(3),
    }
}

fn hash_stack_ability_kind<H: StateHasher>(hash: &mut H, value: StackAbilityKind) {
    match value {
        StackAbilityKind::Activated => hash.tag(1),
        StackAbilityKind::Triggered { trigger } => {
            hash.tag(2);
            hash.sequence(SequenceClass::Trigger, trigger.0);
        }
        StackAbilityKind::ReflexiveTriggered { trigger } => {
            hash.tag(3);
            hash.sequence(SequenceClass::Trigger, trigger.0);
        }
    }
}

impl CanonicalEncode for StackChoices {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash_stack_choices(hash, self);
    }
}

pub(super) fn hash_stack_choices<H: StateHasher>(hash: &mut H, value: &StackChoices) {
    if value.empty_modes_selected {
        hash.bytes(b"empty-modal-election-v1");
    }
    if value.cast_outside_sorcery_timing.is_outside() {
        hash.tag(0xF2);
    }
    if value.held_as_cast {
        hash.bytes(b"held-as-cast-v1");
    }
    if let Some(caster) = value.main_phase_caster() {
        hash.bytes(b"main-phase-caster-v1");
        hash.u32(caster.0);
    }
    if !value.splices().is_empty() {
        hash.tag(0xBC);
        hash.u64(value.splices().len().try_into().expect("splice count"));
        for splice in value.splices() {
            hash.u32(splice.face.index());
            hash.u32(splice.ability_ordinal);
            hash.bool(splice.announcement_source.is_some());
            if let Some(source) = splice.announcement_source {
                hash.object(source);
            }
        }
    }
    {
        if value.buyback_paid {
            hash.tag(0xBB);
        }
        if value.waiver_declined {
            hash.bytes(b"waiver-declined-v1");
        }
        if value.offspring == crate::state::OffspringCost::Paid {
            hash.bytes(b"offspring-paid-v1");
        }
        if value.warped == crate::state::WarpCost::Paid {
            hash.u32(0x7185);
        }
        if value.sneak.is_some() {
            hash.u32(0x5190);
        }
        if let Some((defender, player)) = value.sneak_defender() {
            hash.u32(0x5191);
            super::hash::hash_defender(hash, defender);
            hash.u32(player.0);
        }
        if value.gift != super::GiftPromise::Unannounced {
            hash.u32(0x6749);
            hash.value(&value.gift);
        }
        if let Some((minimum, cards)) = value.collect_evidence() {
            hash.u32(0x70159);
            hash.u32(u32::from(*minimum));
            hash_object_references(hash, cards);
        }
        if value.blitzed == crate::state::BlitzCost::Paid {
            hash.u32(0x7152);
        }
        if value.freerunning == crate::state::FreerunningCost::Paid {
            hash.u32(0x7173);
        }
        if value.prowl == crate::state::ProwlCost::Paid {
            hash.u32(0x7076);
        }
        if value.spectacle == crate::state::SpectacleCost::Paid {
            hash.u32(0x7137);
        }
        if value.dashed == crate::state::DashCost::Paid {
            hash.u32(0x7109);
        }
        if value.emerged.is_paid() {
            hash.u32(0xE7119);
        }
        if value.web_slinging {
            hash.u32(0x7188);
        }
        if value.surged.is_paid() {
            hash.u32(0x7117);
        }
        if let Some(ability) = value.offered {
            hash.u32(0x7159F);
            hash.u32(ability.index());
        }
        if value.evoked {
            hash.u32(0xE7);
        }
        if value.teamwork_paid == super::TeamworkPayment::Declined {
            hash.u32(0x1940);
        }
        if value.teamwork_paid.is_paid() {
            hash.u32(0x194);
        }
        if value.casualty_paid.is_paid() {
            hash.u32(0xCA153);
        }
        if value.bargained.is_paid() {
            hash.u32(0xBA166);
        }
        if let Some(player) = value.mode_chooser() {
            hash.u32(0x7002E);
            hash.u32(player.0);
        }
        if let Some(player) = value.target_chooser() {
            hash.u32(0x6012C);
            hash.u32(player.0);
        }
        if let Some(player) = value.cost_recipient() {
            hash.u32(0x1189);
            hash.u32(player.0);
        }
        if value.second_kicker == super::SecondKickerPayment::Paid {
            hash.u32(0x702_33C);
        }
        if value.times_kicked > 0 {
            hash.bool(true);
            if value.times_kicked > 1 {
                hash.tag(0xBD);
                hash.u32(value.times_kicked);
            }
        }
        if !value.replicate_payments().is_empty() {
            hash.u32(0x70256);
            hash.u64(
                value
                    .replicate_payments()
                    .len()
                    .try_into()
                    .expect("replicate instances"),
            );
            for (ability, count) in value.replicate_payments() {
                hash.u32(ability.index());
                hash.u32(*count);
            }
        }
        hash.u64(value.modes.len().try_into().expect("mode count"));
        for mode in &value.modes {
            hash.u32(mode.0);
        }
        hash.u64(value.variables.len().try_into().expect("variable count"));
        for (key, number) in &value.variables {
            hash.u32(key.0);
            hash.i64(number.get());
        }
        hash.u64(
            value
                .target_groups
                .len()
                .try_into()
                .expect("target group count"),
        );
        for group in &value.target_groups {
            hash.u64(group.occurrence.0);
            hash.u32(group.restriction.0);
            hash.u64(group.targets.len().try_into().expect("target count"));
            for target in &group.targets {
                hash_target_ref(hash, target);
            }
        }
        hash.u64(value.divisions.len().try_into().expect("division count"));
        for division in &value.divisions {
            hash.u64(division.occurrence.0);
            hash.u32(u32::from(division.target_index));
            hash.i64(division.amount.get());
        }
        hash.u64(
            value
                .ordered_objects
                .len()
                .try_into()
                .expect("ordered object count"),
        );
        for object in &value.ordered_objects {
            hash_object_reference(hash, object);
        }
        // Appended, so that choices without picks keep their hash.
        if !value.counter_picks().is_empty() {
            hash.bytes(b"counter-picks");
            hash.u64(
                value
                    .counter_picks()
                    .len()
                    .try_into()
                    .expect("counter pick count"),
            );
            for pick in value.counter_picks() {
                hash_object_reference(hash, &ObjectReference::Live(pick.object));
                hash.u32(pick.kind.0);
            }
        }
    }
}

impl CanonicalEncode for super::TargetRef {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash_target_ref(hash, self);
    }
}

pub(super) fn hash_target_ref<H: StateHasher>(hash: &mut H, value: &super::TargetRef) {
    {
        match value {
            super::TargetRef::Object(object) => {
                hash.tag(1);
                hash_object_id(hash, *object);
            }
            super::TargetRef::Player(player) => {
                hash.tag(2);
                hash.u32(player.0);
            }
            super::TargetRef::Team(team) => {
                hash.tag(3);
                hash.u32(team.0);
            }
        }
    }
}

pub fn hash_effect<H: StateHasher>(hash: &mut H, value: &EffectState) {
    hash.effect(value.id);
    hash.u32(value.game.index());
    hash_option_entity(hash, value.flow.map(|flow| (flow.slot, flow.generation)));
    hash_rules_source(hash, &value.source);
    hash_option_u32(hash, value.controller.map(|player| player.0));
    hash.effect_timestamp(value.created_at);
    hash_duration(hash, &value.duration);
    hash.u32(value.program.index());
    hash_effect_kind(hash, &value.kind);
    hash_typed_values(hash, &value.captured);
}

fn hash_effect_kind<H: StateHasher>(hash: &mut H, value: &EffectKind) {
    match value {
        EffectKind::Continuous(value) => {
            hash.tag(1);
            hash_affected_set(hash, &value.affected);
            hash.u64(
                value
                    .duration_conditions
                    .len()
                    .try_into()
                    .expect("duration condition count"),
            );
            for condition in &value.duration_conditions {
                hash_duration_condition(hash, *condition);
            }
            hash.u64(value.parts.len().try_into().expect("layer part count"));
            for part in &value.parts {
                hash_layer_part(hash, part);
            }
        }
        EffectKind::Replacement(value) => {
            hash.tag(2);
            hash_proposal_kind(hash, value.proposal_kind);
            hash_option_u32(hash, value.predicate.map(|value| value.0));
            hash.u32(value.priority.0);
            hash_option_i64(hash, value.remaining.map(vizier_core::CheckedI64::get));
        }
        EffectKind::Prevention(value) => {
            hash.tag(3);
            hash_proposal_kind(hash, value.proposal_kind);
            hash_option_u32(hash, value.predicate.map(|value| value.0));
            hash.u32(value.priority.0);
            hash.i64(value.shield.get());
        }
        EffectKind::Query(value) => {
            hash.tag(4);
            hash.tag(match value.kind {
                RuleQueryKind::Permission => 1,
                RuleQueryKind::Restriction => 2,
                RuleQueryKind::Requirement => 3,
            });
            hash.u32(value.query.0);
            hash_option_u32(hash, value.predicate.map(|value| value.0));
            hash.i64(i64::from(value.priority));
        }
        EffectKind::DelayedTrigger(value) => {
            hash.tag(5);
            hash.u32(value.event_kind.0);
            hash.u32(value.ability.index());
            hash_option_u32(hash, value.predicate.map(|value| value.0));
            hash_source_policy(hash, value.source_policy);
            hash_option_i64(
                hash,
                value.cancellation_cost.map(vizier_core::CheckedI64::get),
            );
        }
        EffectKind::Scheduled(value) => {
            hash.tag(6);
            hash.u32(value.operation.0);
            hash.u32(value.event_kind.0);
            hash.event(value.armed_at);
            hash.u64(value.tracked.len().try_into().expect("tracked count"));
            for reference in &value.tracked {
                hash_object_reference(hash, reference);
            }
        }
    }
}

pub(in crate::state) fn hash_duration_condition<H: StateHasher>(
    hash: &mut H,
    value: vizier_rules::DurationCondition,
) {
    match value {
        vizier_rules::DurationCondition::ObjectIsTapped { object } => {
            hash.tag(1);
            hash_duration_object(hash, object);
        }
        vizier_rules::DurationCondition::ObjectControlledBy { object, player } => {
            hash.tag(2);
            hash_duration_object(hash, object);
            hash.tag(match player {
                vizier_rules::DurationPlayer::EffectController => 1,
                vizier_rules::DurationPlayer::PermittedPlayer => 2,
            });
        }
        vizier_rules::DurationCondition::ObjectHasCounter { object, counter } => {
            hash.tag(4);
            hash_duration_object(hash, object);
            hash.tag(counter.tag());
        }
        vizier_rules::DurationCondition::ObjectInState { object, fact } => {
            hash.tag(5);
            hash_duration_object(hash, object);
            hash.tag(fact.tag());
        }
        vizier_rules::DurationCondition::CompareCharacteristics {
            left_object,
            left,
            comparison,
            right_object,
            right,
        } => {
            hash.tag(3);
            hash_duration_object(hash, left_object);
            hash.tag(match left {
                vizier_rules::DurationCharacteristic::Power => 1,
            });
            hash.tag(match comparison {
                vizier_rules::DurationComparison::LessThanOrEqual => 1,
            });
            hash_duration_object(hash, right_object);
            hash.tag(match right {
                vizier_rules::DurationCharacteristic::Power => 1,
            });
        }
    }
}

fn hash_duration_object<H: StateHasher>(hash: &mut H, value: vizier_rules::DurationObject) {
    hash.tag(match value {
        vizier_rules::DurationObject::Source => 1,
        vizier_rules::DurationObject::Affected => 2,
    });
}

pub(super) fn hash_proposal_kind<H: StateHasher>(hash: &mut H, value: vizier_rules::ProposalKind) {
    hash.tag(match value {
        vizier_rules::ProposalKind::Damage => 1,
        vizier_rules::ProposalKind::LifeChange => 2,
        vizier_rules::ProposalKind::ZoneMove => 3,
        vizier_rules::ProposalKind::Draw => 4,
        vizier_rules::ProposalKind::CounterChange => 5,
        vizier_rules::ProposalKind::CreateToken => 6,
        vizier_rules::ProposalKind::CreateTokenCopy => 11,
        vizier_rules::ProposalKind::Discard => 7,
        vizier_rules::ProposalKind::TapState => 8,
        vizier_rules::ProposalKind::Reveal => 9,
        vizier_rules::ProposalKind::RecordChosenValue => 10,
        vizier_rules::ProposalKind::DestroyObjects => 12,
    });
}

fn hash_affected_set<H: StateHasher>(hash: &mut H, value: &AffectedSetPolicy) {
    match value {
        AffectedSetPolicy::Dynamic(selector) => {
            hash.tag(1);
            hash.u32(selector.0);
        }
        AffectedSetPolicy::Locked(objects) => {
            hash.tag(2);
            hash_object_references(hash, objects);
        }
        AffectedSetPolicy::LockedSpellToPermanent(objects) => {
            hash.tag(4);
            hash_object_references(hash, objects);
        }
        AffectedSetPolicy::PerPart(parts) => {
            hash.tag(3);
            hash.u64(parts.len().try_into().expect("affected part count"));
            for part in parts {
                hash.u32(u32::from(part.part));
                hash_object_references(hash, &part.objects);
            }
        }
    }
}

fn hash_layer_part<H: StateHasher>(hash: &mut H, value: &LayerPart) {
    hash_continuous_layer(hash, value.layer);
    hash.u32(value.operation.0);
    hash.u32(u32::from(value.capture_range.start));
    hash.u32(u32::from(value.capture_range.end));
    hash.timestamp(value.timestamp);
    hash.u64(value.depends_on.len().try_into().expect("dependency count"));
    for dependency in &value.depends_on {
        hash.effect(*dependency);
    }
    hash.u64(value.reads.len().try_into().expect("read count"));
    for dependency in &value.reads {
        hash.u32(dependency.0);
    }
    hash.u64(value.writes.len().try_into().expect("write count"));
    for dependency in &value.writes {
        hash.u32(dependency.0);
    }
}

fn hash_continuous_layer<H: StateHasher>(hash: &mut H, value: ContinuousLayer) {
    match value {
        ContinuousLayer::Copy => hash.tag(1),
        ContinuousLayer::Control => hash.tag(2),
        ContinuousLayer::Text => hash.tag(3),
        ContinuousLayer::Type => hash.tag(4),
        ContinuousLayer::Color => hash.tag(5),
        ContinuousLayer::Ability => hash.tag(6),
        ContinuousLayer::PowerToughness(value) => {
            hash.tag(7);
            hash.tag(match value {
                PowerToughnessLayer::CharacteristicDefining => 1,
                PowerToughnessLayer::Set => 2,
                PowerToughnessLayer::Modify => 3,
                PowerToughnessLayer::Counters => 4,
                PowerToughnessLayer::Switch => 5,
            });
        }
    }
}

fn hash_source_policy<H: StateHasher>(hash: &mut H, value: SourceSnapshotPolicy) {
    hash.tag(match value {
        SourceSnapshotPolicy::Live => 1,
        SourceSnapshotPolicy::LastKnownAtCreation => 2,
        SourceSnapshotPolicy::LastKnownAtTrigger => 3,
    });
}

fn hash_object_references<H: StateHasher>(hash: &mut H, values: &[ObjectReference]) {
    hash.u64(values.len().try_into().expect("object reference count"));
    for value in values {
        hash_object_reference(hash, value);
    }
}

pub fn hash_relation<H: StateHasher>(hash: &mut H, value: &RelationState) {
    hash.relation(value.id);
    hash.u32(value.game.index());
    hash_relation_kind(hash, value.kind);
    hash_relation_endpoint(hash, value.from);
    hash_relation_endpoint(hash, value.to);
    hash_rules_source(hash, &value.source);
    hash.provenance_timestamp(value.created_at);
    hash_duration(hash, &value.duration);
}

pub(super) fn hash_last_known<H: StateHasher>(hash: &mut H, value: &LastKnownState) {
    hash.last_known(value.id);
    hash.u32(value.game.index());
    hash.event(value.observed_at);
    hash_object(hash, &value.object);
    hash.u32(value.effective_owner.0);
    hash_current_characteristics(hash, &value.characteristics);
    hash.u64(
        value
            .relations
            .len()
            .try_into()
            .expect("relation snapshot count"),
    );
    for relation in &value.relations {
        hash_relation_snapshot(hash, relation);
    }
    hash_visibility_scope(hash, &value.visibility);
}

pub(super) fn hash_visibility_scope<H: StateHasher>(hash: &mut H, value: &super::VisibilityScope) {
    match value {
        super::VisibilityScope::Public => hash.tag(1),
        super::VisibilityScope::Players(players) => {
            hash.tag(2);
            hash.u64(players.len().try_into().expect("visible player count"));
            for player in players {
                hash.u32(player.0);
            }
        }
        super::VisibilityScope::Private => hash.tag(3),
    }
}

impl CanonicalEncode for CurrentCharacteristics {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash_current_characteristics(hash, self);
    }
}

fn hash_current_characteristics<H: StateHasher>(hash: &mut H, value: &CurrentCharacteristics) {
    hash_characteristics_body(
        hash,
        value.name.index(),
        value.colors.bits(),
        &value.type_line,
        &value.abilities,
        &value.keywords,
        [value.power, value.toughness, value.loyalty, value.defense],
    );
    hash_option_u32(hash, value.controller.map(|player| player.0));
    hash_characteristic_mana_and_landwalk(hash, value);
    // Only base numbers that differ are part of the traversal.
    if let Some((power, toughness)) = value.base {
        hash.tag(9);
        hash.u64(power.get().cast_unsigned());
        hash.u64(toughness.get().cast_unsigned());
    }
    if !value.text_substitutions.is_empty() {
        hash.tag(1);
        hash.u64(
            value
                .text_substitutions
                .len()
                .try_into()
                .expect("text substitution count"),
        );
        for substitution in &value.text_substitutions {
            match substitution {
                super::TextWordSubstitution::BasicLandType { from, to } => {
                    hash.tag(1);
                    hash.tag(*from as u8 + 1);
                    hash.tag(*to as u8 + 1);
                }
                super::TextWordSubstitution::Color { from, to } => {
                    hash.tag(2);
                    hash.tag(*from as u8 + 1);
                    hash.tag(*to as u8 + 1);
                }
            }
        }
    }
}

fn hash_characteristic_mana_and_landwalk<H: StateHasher>(
    hash: &mut H,
    value: &CurrentCharacteristics,
) {
    // Empty extensions retain the historical traversal. Nonempty values are
    // committed in their stored order, including repeated replacements.
    if !value.mana_replacements.is_empty() {
        hash.tag(2);
        hash.u64(
            value
                .mana_replacements
                .len()
                .try_into()
                .expect("mana replacement count"),
        );
        for (land, color) in &value.mana_replacements {
            hash.tag(*land as u8 + 1);
            hash.tag(*color as u8 + 1);
        }
    }
    for (tag, lands) in [
        (3, &value.landwalk_land_types),
        (4, &value.landwalk_snow_land_types),
    ] {
        if !lands.is_empty() {
            hash.tag(tag);
            hash.u64(lands.len().try_into().expect("landwalk type count"));
            for land in lands {
                hash.tag(land.tag());
            }
        }
    }
}

fn hash_characteristics_body<H: StateHasher>(
    hash: &mut H,
    name: u32,
    colors: u8,
    type_line: &vizier_content_magic::TypeLine,
    abilities: &[vizier_content_magic::AbilityDefId],
    keywords: &[vizier_content_magic::KeywordAbilityId],
    numbers: [Option<super::GameInt>; 4],
) {
    hash.u32(name);
    hash.tag(colors);
    hash_dense_ids(hash, &type_line.supertypes);
    hash_dense_ids(hash, &type_line.card_types);
    hash_dense_ids(hash, &type_line.subtypes);
    hash_dense_ids(hash, abilities);
    hash_dense_ids(hash, keywords);
    for number in numbers {
        hash_option_i64(hash, number.map(vizier_core::CheckedI64::get));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use vizier_core::{CanonicalEncode, CanonicalHasher, Hash256, ObjectId, PlayerId};

    use super::{Color, CurrentCharacteristics, ObjectReference, StackChoices, hash_stack_choices};
    use crate::state::{
        DivisionAssignment, ModeId, TargetGroup, TargetOccurrenceId, TargetRef, TargetSpecId,
        VariableId,
    };

    #[test]
    fn stored_mana_and_landwalk_facts_change_characteristic_hashes() {
        use vizier_content_magic::{BasicLandType, CardNameId, ColorSet, ManaColor, TypeLine};
        let empty = CurrentCharacteristics {
            name: CardNameId::from_index(0),
            colors: ColorSet::from_bits(0).unwrap(),
            type_line: TypeLine {
                supertypes: vizier_content_magic::TypeList::default(),
                card_types: vizier_content_magic::TypeList::default(),
                subtypes: vizier_content_magic::TypeList::default(),
            },
            abilities: vizier_content_magic::TypeList::default(),
            keywords: vizier_content_magic::TypeList::default(),
            controller: None,
            power: None,
            toughness: None,
            base: None,
            loyalty: None,
            defense: None,
            text_substitutions: Vec::new(),
            mana_replacements: Vec::new(),
            landwalk_land_types: Vec::new(),
            landwalk_snow_land_types: Vec::new(),
        };
        let mut variants = vec![empty.clone()];
        for color in ManaColor::ALL.into_iter().chain([ManaColor::Colorless]) {
            let mut value = empty.clone();
            value.mana_replacements.push((BasicLandType::Island, color));
            variants.push(value);
        }
        for land in [
            BasicLandType::Plains,
            BasicLandType::Island,
            BasicLandType::Swamp,
            BasicLandType::Mountain,
            BasicLandType::Forest,
        ] {
            let mut value = empty.clone();
            value.mana_replacements.push((land, ManaColor::Red));
            // The red Island variant above already covers this value.
            if land != BasicLandType::Island {
                variants.push(value);
            }
            let mut ordinary = empty.clone();
            ordinary.landwalk_land_types.push(land.into());
            variants.push(ordinary);
            let mut snow = empty.clone();
            snow.landwalk_snow_land_types.push(land.into());
            variants.push(snow);
        }
        let mut ordered = empty.clone();
        ordered.mana_replacements = vec![
            (BasicLandType::Island, ManaColor::Blue),
            (BasicLandType::Forest, ManaColor::Red),
        ];
        variants.push(ordered.clone());
        ordered.mana_replacements.reverse();
        variants.push(ordered);
        let mut repeated = variants[1].clone();
        repeated
            .mana_replacements
            .push(repeated.mana_replacements[0]);
        variants.push(repeated);
        let hashes = variants
            .iter()
            .map(|value| {
                let mut hash = CanonicalHasher::new(b"vizier-characteristic-hash-facts-test");
                value.encode_canonical(&mut hash);
                hash.finish()
            })
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(hashes.len(), variants.len());
    }

    #[test]
    fn colors_and_stack_choices_have_frozen_canonical_vectors() {
        let mut colors = CanonicalHasher::new(b"vizier-mtg-color-v1");
        for color in [
            Color::White,
            Color::Blue,
            Color::Black,
            Color::Red,
            Color::Green,
        ] {
            color.encode_canonical(&mut colors);
        }
        assert_eq!(
            colors.finish(),
            Hash256([
                174, 219, 42, 146, 50, 83, 209, 31, 241, 191, 107, 138, 24, 41, 255, 140, 223, 243,
                6, 89, 181, 246, 143, 201, 252, 221, 152, 233, 70, 243, 189, 74,
            ])
        );

        let choices = StackChoices {
            sneak: None,
            gift: crate::state::GiftPromise::Unannounced,
            held_as_cast: false,
            cast_outside_sorcery_timing: crate::state::CastTiming::Sorcery,
            times_kicked: 0,
            second_kicker: crate::state::SecondKickerPayment::Unpaid,
            bargained: false.into(),
            teamwork_paid: false.into(),
            casualty_paid: false.into(),
            buyback_paid: false,
            waiver_declined: false,
            offspring: crate::state::OffspringCost::Unpaid,
            evoked: false,
            web_slinging: false,
            surged: false.into(),
            offered: None,
            emerged: false.into(),
            warped: crate::state::WarpCost::Unpaid,
            blitzed: crate::state::BlitzCost::Unpaid,
            dashed: crate::state::DashCost::Unpaid,
            freerunning: crate::state::FreerunningCost::Unpaid,
            prowl: crate::state::ProwlCost::Unpaid,
            spectacle: crate::state::SpectacleCost::Unpaid,
            modes: vec![ModeId(7)],
            empty_modes_selected: false,
            variables: BTreeMap::from([(VariableId(3), 4_i64.into())]),
            target_groups: vec![TargetGroup {
                occurrence: TargetOccurrenceId(9),
                restriction: TargetSpecId(2),
                targets: vec![
                    TargetRef::Player(PlayerId(6)),
                    TargetRef::Object(ObjectId::from_parts(4, 2)),
                ],
            }],
            divisions: vec![DivisionAssignment {
                occurrence: TargetOccurrenceId(9),
                target_index: 1,
                amount: 3_i64.into(),
            }],
            ordered_objects: vec![ObjectReference::Live(ObjectId::from_parts(4, 2))],
            extras: None,
        };
        let mut direct = CanonicalHasher::new(b"vizier-mtg-stack-choices-v1");
        choices.encode_canonical(&mut direct);
        let direct = direct.finish();
        let mut helper = CanonicalHasher::new(b"vizier-mtg-stack-choices-v1");
        hash_stack_choices(&mut helper, &choices);
        assert_eq!(helper.finish(), direct);
        assert_eq!(
            direct,
            Hash256([
                67, 103, 122, 11, 4, 189, 170, 209, 141, 245, 69, 89, 237, 12, 4, 171, 243, 60, 90,
                90, 134, 218, 180, 32, 223, 111, 149, 50, 214, 253, 234, 137,
            ])
        );
    }
    #[test]
    fn empty_mode_election_is_distinct_and_disallows_mixed_elections() {
        let unannounced = StackChoices::default();
        let elected = StackChoices {
            empty_modes_selected: true,
            ..Default::default()
        };
        assert!(!unannounced.modes_announced());
        assert!(elected.modes_announced());
        assert!(crate::state::validate::validate_stack_choices(&elected).is_ok());
        let mixed = StackChoices {
            modes: vec![ModeId(1)],
            ..elected.clone()
        };
        assert!(crate::state::validate::validate_stack_choices(&mixed).is_err());
        let hash = |choices: &StackChoices| {
            let mut digest = CanonicalHasher::new(b"vizier-mtg-stack-choices-v1");
            hash_stack_choices(&mut digest, choices);
            digest.finish()
        };
        assert_ne!(hash(&unannounced), hash(&elected));
    }
}
