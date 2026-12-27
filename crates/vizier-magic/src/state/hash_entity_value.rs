use super::{
    CanonicalEncode, CanonicalHasher, Color, Duration, ManaExpiry, ManaKind, ObjectId,
    ObjectLocation, ObjectProvenance, ObjectReference, RelationEndpoint, RelationKind,
    RelationSnapshot, RulesSource, TypedValue,
};
use crate::state::hash_key::{SequenceClass, StateHasher};

impl CanonicalEncode for RulesSource {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash_rules_source(hash, self);
    }
}

pub(in crate::state) fn hash_rules_source<H: StateHasher>(hash: &mut H, value: &RulesSource) {
    match value {
        RulesSource::Object(object) => {
            hash.tag(1);
            hash_object_reference(hash, object);
        }
        RulesSource::Ability(ability) => {
            hash.tag(2);
            hash.u64(ability.0);
        }
        RulesSource::Rule(rule) => {
            hash.tag(3);
            hash.u32(rule.0);
        }
        RulesSource::Format(rule) => {
            hash.tag(4);
            hash.u32(rule.0);
        }
    }
}

pub(in crate::state) fn hash_typed_values<H: StateHasher>(hash: &mut H, values: &[TypedValue]) {
    hash.u64(values.len().try_into().expect("typed value count"));
    for value in values {
        hash_typed_value(hash, value);
    }
}

impl CanonicalEncode for TypedValue {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash_typed_value(hash, self);
    }
}

pub(in crate::state) fn hash_typed_value<H: StateHasher>(hash: &mut H, value: &TypedValue) {
    {
        match value {
            TypedValue::Bool(value) => {
                hash.tag(1);
                hash.bool(*value);
            }
            TypedValue::Integer(value) => {
                hash.tag(2);
                hash.i64(value.get());
            }
            TypedValue::Player(value) => {
                hash.tag(3);
                hash.u32(value.0);
            }
            TypedValue::Object(value) => {
                hash.tag(4);
                hash_object_reference(hash, value);
            }
            TypedValue::Component(value) => {
                hash.tag(5);
                hash.component(*value);
            }
            TypedValue::AbilityDefinition(value) => {
                hash.tag(11);
                hash.u32(value.index());
            }
            TypedValue::BasicLandType(value) => {
                hash.tag(12);
                hash.u32(u32::from(value.runtime_bit()));
            }
            TypedValue::CardDefinition(value) => {
                hash.tag(6);
                hash.u32(value.index());
            }
            TypedValue::CardName(value) => {
                hash.tag(7);
                hash.u32(value.index());
            }
            TypedValue::CreatureType(value) => {
                hash.tag(13);
                hash.u32(value.index());
            }
            TypedValue::CardType(value) => {
                hash.tag(14);
                hash.u32(value.index());
            }
            TypedValue::Color(value) => {
                hash.tag(8);
                hash_color(hash, *value);
            }
            TypedValue::KeywordAbility(value) => {
                hash.tag(10);
                hash.u32(value.index());
            }
            TypedValue::Rule(value) => {
                hash.tag(9);
                hash.u32(value.0);
            }
        }
    }
}

impl CanonicalEncode for Duration {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash_duration(hash, self);
    }
}

pub(in crate::state) fn hash_duration<H: StateHasher>(hash: &mut H, value: &Duration) {
    {
        match value {
            Duration::Permanent => hash.tag(1),
            Duration::UntilEndOfTurn(turn) => {
                hash.tag(2);
                hash.u32(turn.game.index());
                hash_entity_id(hash, turn.flow.slot, turn.flow.generation);
                hash.u64(turn.turn.0);
            }
            Duration::UntilEndOfCombat(turn) => {
                hash.tag(6);
                hash.u32(turn.game.index());
                hash_entity_id(hash, turn.flow.slot, turn.flow.generation);
                hash.u64(turn.turn.0);
            }
            Duration::DuringNextTurn {
                game,
                flow,
                player,
                created_during,
            } => {
                hash.tag(14);
                hash.u32(game.index());
                hash_entity_id(hash, flow.slot, flow.generation);
                hash.u32(player.0);
                hash.u64(created_during.0);
            }
            Duration::UntilNextTurn {
                game,
                flow,
                player,
                created_during,
            } => {
                hash.tag(7);
                hash.u32(game.index());
                hash_entity_id(hash, flow.slot, flow.generation);
                hash.u32(player.0);
                hash.u64(created_during.0);
            }
            Duration::UntilNextStep {
                game,
                flow,
                player,
                step,
                created_during,
            } => {
                hash.tag(9);
                hash.u32(game.index());
                hash_entity_id(hash, flow.slot, flow.generation);
                hash.u32(player.0);
                crate::state::hash::hash_step(hash, *step);
                hash.u64(created_during.0);
            }
            Duration::MiracleReveal { source, ability } => {
                hash.tag(10);
                hash_object_reference(hash, source);
                hash.u32(ability.index());
            }
            Duration::ForecastReveal { source, scope } => {
                hash.tag(11);
                hash_object_reference(hash, source);
                hash.u32(scope.game.index());
                hash_entity_id(hash, scope.flow.slot, scope.flow.generation);
                hash.u64(scope.turn.0);
            }
            Duration::UntilControllerUntap(target) => {
                hash.tag(12);
                hash_object_reference(hash, target);
            }
            Duration::WhileSource(source) => {
                hash.tag(3);
                hash_object_reference(hash, source);
            }
            Duration::WhileSourceControlled(source) => {
                hash.tag(13);
                hash_object_reference(hash, source);
            }
            Duration::WhileSourceRemainsTapped {
                source,
                tap_state_epoch,
            } => {
                hash.tag(8);
                hash_object_reference(hash, source);
                hash.remembered_tap_epoch(source, *tap_state_epoch);
            }
            Duration::UntilEvent(event) => {
                hash.tag(4);
                hash.event(*event);
            }
            Duration::Uses(uses) => {
                hash.tag(5);
                hash.i64(uses.get());
            }
            Duration::UntilOccurrence { scope, event } => {
                hash.tag(34);
                hash.u32(scope.game.index());
                hash_entity_id(hash, scope.flow.slot, scope.flow.generation);
                hash.u64(scope.turn.0);
                hash.tag(event.tag());
            }
        }
    }
}

pub(in crate::state) fn hash_provenance<H: StateHasher>(hash: &mut H, value: &ObjectProvenance) {
    hash.event(value.created_by);
    hash.prior_object(value.prior_object);
    hash.sequence(SequenceClass::Lineage, value.lineage.0);
}

pub(in crate::state) fn hash_relation_snapshot<H: StateHasher>(
    hash: &mut H,
    value: &RelationSnapshot,
) {
    hash_relation_kind(hash, value.kind);
    hash_relation_endpoint(hash, value.from);
    hash_relation_endpoint(hash, value.to);
}

pub(in crate::state) fn hash_relation_kind<H: StateHasher>(hash: &mut H, value: RelationKind) {
    hash.tag(match value {
        RelationKind::Attachment => 1,
        RelationKind::Paired => 2,
        RelationKind::Protector => 3,
        RelationKind::Goad => 4,
        RelationKind::Creator => 5,
        RelationKind::CombatOpponent => 6,
        RelationKind::CombatBandmate => 7,
        RelationKind::CombatAttacking => 8,
        RelationKind::CombatBlocking => 9,
        RelationKind::RingBearer => 10,
        RelationKind::AttackingPlayer => 11,
        RelationKind::Goaded => 12,
    });
}

pub(in crate::state) fn hash_relation_endpoint<H: StateHasher>(
    hash: &mut H,
    value: RelationEndpoint,
) {
    match value {
        RelationEndpoint::Object(value) => {
            hash.tag(1);
            hash_object_id(hash, value);
        }
        RelationEndpoint::Component(value) => {
            hash.tag(2);
            hash.component(value);
        }
        RelationEndpoint::Player(value) => {
            hash.tag(3);
            hash.u32(value.0);
        }
        RelationEndpoint::Team(value) => {
            hash.tag(4);
            hash.u32(value.0);
        }
        RelationEndpoint::Region(value) => {
            hash.tag(5);
            hash.u32(value.index());
        }
        RelationEndpoint::Effect(value) => {
            hash.tag(6);
            hash.effect(value);
        }
    }
}

pub(in crate::state) fn hash_location<H: StateHasher>(hash: &mut H, value: ObjectLocation) {
    hash.u32(value.region.index());
    hash_option_entity(
        hash,
        value
            .container
            .map(|container| (container.slot, container.generation)),
    );
}

impl CanonicalEncode for ObjectReference {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash_object_reference(hash, self);
    }
}

pub(in crate::state) fn hash_object_reference<H: StateHasher>(
    hash: &mut H,
    value: &ObjectReference,
) {
    {
        match value {
            ObjectReference::Live(object) => {
                hash.tag(1);
                hash_object_id(hash, *object);
            }
            ObjectReference::LastKnown(lki) => {
                hash.tag(2);
                hash.last_known(*lki);
            }
        }
    }
}

pub(in crate::state) fn hash_object_id<H: StateHasher>(hash: &mut H, value: ObjectId) {
    hash.object(value);
}

pub(in crate::state) fn hash_entity_id<H: StateHasher>(hash: &mut H, slot: u32, generation: u32) {
    hash.u32(slot);
    hash.u32(generation);
}

pub(in crate::state) fn hash_option_object<H: StateHasher>(hash: &mut H, value: Option<ObjectId>) {
    match value {
        Some(value) => {
            hash.tag(1);
            hash_object_id(hash, value);
        }
        None => hash.tag(0),
    }
}

pub(in crate::state) fn hash_option_entity<H: StateHasher>(
    hash: &mut H,
    value: Option<(u32, u32)>,
) {
    match value {
        Some((slot, generation)) => {
            hash.tag(1);
            hash_entity_id(hash, slot, generation);
        }
        None => hash.tag(0),
    }
}

pub(in crate::state) fn hash_option_event<H: StateHasher>(
    hash: &mut H,
    value: Option<vizier_core::EventSeq>,
) {
    match value {
        Some(value) => {
            hash.tag(1);
            hash.event(value);
        }
        None => hash.tag(0),
    }
}

pub(in crate::state) fn hash_option_u32<H: StateHasher>(hash: &mut H, value: Option<u32>) {
    match value {
        Some(value) => {
            hash.tag(1);
            hash.u32(value);
        }
        None => hash.tag(0),
    }
}

pub(in crate::state) fn hash_option_u64<H: StateHasher>(hash: &mut H, value: Option<u64>) {
    match value {
        Some(value) => {
            hash.tag(1);
            hash.u64(value);
        }
        None => hash.tag(0),
    }
}

pub(in crate::state) fn hash_option_i64<H: StateHasher>(hash: &mut H, value: Option<i64>) {
    match value {
        Some(value) => {
            hash.tag(1);
            hash.i64(value);
        }
        None => hash.tag(0),
    }
}

pub(in crate::state) fn hash_dense_ids<H: StateHasher, K>(
    hash: &mut H,
    values: &[vizier_core::DenseId<K>],
) {
    hash.u64(values.len().try_into().expect("dense ID count"));
    for value in values {
        hash.u32(value.index());
    }
}

pub(in crate::state) fn hash_mana_kind<H: StateHasher>(hash: &mut H, value: ManaKind) {
    hash.tag(match value {
        ManaKind::White => 1,
        ManaKind::Blue => 2,
        ManaKind::Black => 3,
        ManaKind::Red => 4,
        ManaKind::Green => 5,
        ManaKind::Colorless => 6,
    });
}

pub(in crate::state) fn hash_mana_expiry<H: StateHasher>(hash: &mut H, value: ManaExpiry) {
    hash.tag(match value {
        ManaExpiry::Step => 1,
        ManaExpiry::Phase => 2,
        ManaExpiry::Turn => 3,
        ManaExpiry::Never => 4,
    });
}

impl CanonicalEncode for Color {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash_color(hash, *self);
    }
}

pub(in crate::state) fn hash_color<H: StateHasher>(hash: &mut H, value: Color) {
    hash.tag(match value {
        Color::White => 1,
        Color::Blue => 2,
        Color::Black => 3,
        Color::Red => 4,
        Color::Green => 5,
    });
}
