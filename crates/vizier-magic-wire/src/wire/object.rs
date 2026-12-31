use vizier_core::EventSeq;
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

use super::{
    WireError, decode_ability_definition_id, decode_ability_instance_id, decode_card_id,
    decode_card_name_id, decode_color_set, decode_component_id, decode_component_owner,
    decode_cost_component_id, decode_counters, decode_designation, decode_duration, decode_entity,
    decode_face, decode_game_id, decode_keyword_ability_id, decode_lki_id, decode_location,
    decode_mana_restriction_id, decode_mana_rider_id, decode_mode_id, decode_object_id,
    decode_object_lineage_id, decode_owner_binding_id, decode_owner_binding_kind_id, decode_player,
    decode_program_id, decode_reference, decode_region_id, decode_rule_tag, decode_seat_id,
    decode_source, decode_target, decode_target_occurrence_id, decode_target_spec_id,
    decode_team_id, decode_text_word_substitution, decode_token_id, decode_trigger_id,
    decode_type_line, decode_typed, decode_variable_id, encode_ability_definition_id,
    encode_ability_instance_id, encode_card_id, encode_card_name_id, encode_component_id,
    encode_component_owner, encode_cost_component_id, encode_counters, encode_designation,
    encode_duration, encode_entity, encode_face, encode_game_id, encode_keyword_ability_id,
    encode_lki_id, encode_location, encode_mana_restriction_id, encode_mana_rider_id,
    encode_mode_id, encode_object_id, encode_object_lineage_id, encode_owner_binding_id,
    encode_owner_binding_kind_id, encode_player, encode_program_id, encode_reference,
    encode_region_id, encode_rule_tag, encode_seat_id, encode_source, encode_target,
    encode_target_occurrence_id, encode_target_spec_id, encode_team_id,
    encode_text_word_substitution, encode_token_id, encode_trigger_id, encode_type_line,
    encode_typed, encode_variable_id, required,
};
use crate::state::{
    CardComponentState, CardLikeRepresentation, CardSubstrate, CastMethod, ComponentArrangement,
    ComponentOrigin, CopiableValues, CopyState, CostAdjustment, CostAlternative, CostComponent,
    CostComponentKind, CostMinimum, CostStage, CreationSize, CurrentCharacteristics, DamageState,
    DivisionAssignment, LastKnownState, LockedCost, ManaExpiry, ManaKind, ManaRequirement,
    ManaUnit, ObjectProvenance, ObjectRole, ObjectState, OwnerBindingState, Payment, PaymentRecord,
    PermanentState, RelationEndpoint, RelationKind, RelationSnapshot, RelationState,
    Representation, SpellState, StackAbilityKind, StackAbilityState, StackChoices, TargetGroup,
    Timestamp, VirtualObjectKind, VisibilityScope,
};

#[path = "object_components.rs"]
mod components;
#[path = "object_cost.rs"]
mod cost;
#[path = "object_counter_stamps.rs"]
mod counter_stamps;
pub(crate) use counter_stamps::{decode_keyword_counter_stamps, encode_keyword_counter_stamps};

#[cfg(test)]
#[path = "object_characteristic_storage_tests.rs"]
mod characteristic_storage_tests;

pub(crate) use components::*;
pub(crate) use cost::*;

pub(crate) fn encode_object(value: &ObjectState) -> wire::ObjectState {
    let ObjectState {
        id,
        game,
        location,
        representation,
        role,
        counters,
        keyword_counter_stamps,
        designations,
        provenance,
        created_at,
        entered_location_at,
    } = value;
    wire::ObjectState {
        id: Some(encode_object_id(*id)),
        game: Some(encode_game_id(*game)),
        location: Some(encode_location(*location)),
        representation: Some(encode_representation(representation)),
        role: Some(encode_role(role)),
        counters: encode_counters(counters),
        keyword_counter_stamps: encode_keyword_counter_stamps(
            keyword_counter_stamps.as_deref(),
            |time| time.0,
        ),
        designations: designations.iter().map(encode_designation).collect(),
        provenance: Some(encode_object_provenance(provenance)),
        created_at: created_at.0,
        entered_location_at: entered_location_at.0,
    }
}

pub(crate) fn decode_object(value: wire::ObjectState) -> Result<ObjectState, WireError> {
    let counters = decode_counters(value.counters)?;
    let keyword_counter_stamps =
        decode_keyword_counter_stamps(value.keyword_counter_stamps, &counters, |time| {
            Ok(Timestamp(time))
        })?;
    Ok(ObjectState {
        id: decode_object_id(required(value.id, "object.id")?)?,
        game: decode_game_id(value.game, "game")?,
        location: decode_location(required(value.location, "object.location")?)?,
        representation: decode_representation(required(
            value.representation,
            "object.representation",
        )?)?,
        role: decode_role(required(value.role, "object.role")?)?,
        counters,
        keyword_counter_stamps,
        designations: value
            .designations
            .into_iter()
            .map(decode_designation)
            .collect::<Result<_, _>>()?,
        provenance: decode_object_provenance(required(value.provenance, "object.provenance")?)?,
        created_at: Timestamp(value.created_at),
        entered_location_at: Timestamp(value.entered_location_at),
    })
}

fn encode_representation(value: &Representation) -> wire::Representation {
    use wire::representation::Kind;
    wire::Representation {
        kind: Some(match value {
            Representation::InherentAbility(value) => {
                Kind::InherentAbility(super::speed::encode_ability(value))
            }
            Representation::CardLike(value) => Kind::CardLike(encode_card_like(value)),
            Representation::Ability {
                instance,
                definition,
                source,
            } => Kind::Ability(wire::AbilityRepresentation {
                instance: Some(encode_ability_instance_id(*instance)),
                definition: Some(encode_ability_definition_id(*definition)),
                source: Some(encode_reference(source)),
            }),
            Representation::Emblem {
                definition,
                owner,
                source,
            } => Kind::Emblem(wire::EmblemRepresentation {
                definition_rule: None,
                owner: Some(encode_player(*owner)),
                source: source.as_ref().map(encode_reference),
                definition: Some(encode_card_id(*definition)),
            }),
        }),
    }
}

fn decode_representation(value: wire::Representation) -> Result<Representation, WireError> {
    use wire::representation::Kind;
    match required(value.kind, "representation.kind")? {
        Kind::InherentAbility(value) => {
            super::speed::decode_ability(value).map(Representation::InherentAbility)
        }
        Kind::CardLike(value) => decode_card_like(value).map(Representation::CardLike),
        Kind::Ability(value) => Ok(Representation::Ability {
            instance: decode_ability_instance_id(value.instance, "ability.instance")?,
            definition: decode_ability_definition_id(value.definition, "ability.definition")?,
            source: decode_reference(required(value.source, "ability.source")?)?,
        }),
        Kind::Emblem(value) => {
            if value.definition_rule.is_some() {
                return Err(WireError::new(
                    super::WireErrorKind::InvalidDomain,
                    "emblem.definition_rule",
                ));
            }
            Ok(Representation::Emblem {
                definition: decode_card_id(value.definition, "emblem.definition")?,
                owner: decode_player(required(value.owner, "emblem.owner")?),
                source: value.source.map(decode_reference).transpose()?,
            })
        }
    }
}

pub(crate) fn encode_card_like(value: &CardLikeRepresentation) -> wire::CardLikeRepresentation {
    let CardLikeRepresentation {
        substrate,
        face,
        copy,
    } = value;
    wire::CardLikeRepresentation {
        substrate: Some(encode_card_substrate(substrate)),
        face: Some(encode_face(face)),
        copy: copy.as_deref().map(encode_copy_state),
    }
}

pub(crate) fn decode_card_like(
    value: wire::CardLikeRepresentation,
) -> Result<CardLikeRepresentation, WireError> {
    Ok(CardLikeRepresentation {
        substrate: decode_card_substrate(required(value.substrate, "card_like.substrate")?)?,
        face: decode_face(required(value.face, "card_like.face")?)?,
        copy: value.copy.map(decode_copy_state).transpose()?.map(Box::new),
    })
}

fn encode_card_substrate(value: &CardSubstrate) -> wire::CardSubstrate {
    use wire::card_substrate::Kind;
    let kind = match value {
        CardSubstrate::Opaque { .. } => {
            panic!("ephemeral opaque cost objects cannot be serialized")
        }
        CardSubstrate::Components {
            definition,
            components,
            arrangement,
        } => Kind::Components(wire::ComponentSubstrate {
            definition: Some(encode_card_id(*definition)),
            components: components
                .iter()
                .copied()
                .map(encode_component_id)
                .collect(),
            arrangement: Some(encode_arrangement(arrangement)),
        }),
        CardSubstrate::Token {
            definition,
            owner,
            created_by,
            creation_colors,
            creation_x,
        } => Kind::Token(wire::TokenSubstrate {
            definition: Some(encode_token_id(*definition)),
            owner: Some(encode_player(*owner)),
            created_by: Some(encode_reference(created_by)),
            creation_color_bits: creation_colors.map(|colors| u32::from(colors.bits())),
            creation_x: creation_x.as_deref().map(|size| size.x),
            creation_toughness: creation_x.as_deref().and_then(|size| size.toughness),
        }),
        CardSubstrate::Virtual {
            definition,
            owner,
            kind,
            created_by,
        } => Kind::VirtualObject(wire::VirtualSubstrate {
            definition: Some(encode_card_id(*definition)),
            owner: Some(encode_player(*owner)),
            kind: encode_virtual_kind(*kind),
            created_by: Some(core::EventSeq {
                value: created_by.0,
            }),
        }),
    };
    wire::CardSubstrate { kind: Some(kind) }
}

fn decode_card_substrate(value: wire::CardSubstrate) -> Result<CardSubstrate, WireError> {
    use wire::card_substrate::Kind;
    match required(value.kind, "card_substrate.kind")? {
        Kind::Components(value) => Ok(CardSubstrate::Components {
            definition: decode_card_id(value.definition, "component_substrate.definition")?,
            components: std::sync::Arc::new(
                value
                    .components
                    .into_iter()
                    .map(|value| decode_component_id(Some(value), "component_substrate.components"))
                    .collect::<Result<_, _>>()?,
            ),
            arrangement: decode_arrangement(required(
                value.arrangement,
                "component_substrate.arrangement",
            )?)?,
        }),
        Kind::Token(value) => Ok(CardSubstrate::Token {
            definition: decode_token_id(value.definition, "token.definition")?,
            owner: decode_player(required(value.owner, "token.owner")?),
            created_by: decode_reference(required(value.created_by, "token.created_by")?)?,
            creation_colors: value
                .creation_color_bits
                .map(decode_color_set)
                .transpose()?,
            creation_x: match (value.creation_x, value.creation_toughness) {
                (Some(x), toughness) => Some(Box::new(CreationSize { x, toughness })),
                (None, None) => None,
                (None, Some(_)) => {
                    return Err(WireError::new(
                        super::WireErrorKind::InvalidDomain,
                        "token.creation_toughness",
                    ));
                }
            },
        }),
        Kind::VirtualObject(value) => Ok(CardSubstrate::Virtual {
            definition: decode_card_id(value.definition, "virtual.definition")?,
            owner: decode_player(required(value.owner, "virtual.owner")?),
            kind: decode_virtual_kind(value.kind)?,
            created_by: EventSeq(required(value.created_by, "virtual.created_by")?.value),
        }),
    }
}

fn encode_arrangement(value: &ComponentArrangement) -> wire::ComponentArrangement {
    use wire::component_arrangement::Kind;
    wire::ComponentArrangement {
        kind: Some(match value {
            ComponentArrangement::Single { component } => {
                Kind::Single(encode_component_id(*component))
            }
            ComponentArrangement::Merged { top } => Kind::MergedTop(encode_component_id(*top)),
            ComponentArrangement::Melded { result } => Kind::MeldedResult(encode_card_id(*result)),
            ComponentArrangement::Mutated { parts, mutations } => {
                Kind::Mutated(wire::MutatedComponents {
                    parts: parts.iter().map(encode_card_like).collect(),
                    mutations: *mutations,
                })
            }
        }),
    }
}

fn decode_arrangement(
    value: wire::ComponentArrangement,
) -> Result<ComponentArrangement, WireError> {
    use wire::component_arrangement::Kind;
    match required(value.kind, "component_arrangement.kind")? {
        Kind::Mutated(value) => Ok(ComponentArrangement::Mutated {
            parts: std::sync::Arc::new(
                value
                    .parts
                    .into_iter()
                    .map(decode_card_like)
                    .collect::<Result<_, _>>()?,
            ),
            mutations: value.mutations,
        }),
        Kind::Single(value) => Ok(ComponentArrangement::Single {
            component: decode_component_id(Some(value), "component_arrangement.single")?,
        }),
        Kind::MergedTop(value) => Ok(ComponentArrangement::Merged {
            top: decode_component_id(Some(value), "component_arrangement.merged_top")?,
        }),
        Kind::MeldedResult(value) => Ok(ComponentArrangement::Melded {
            result: decode_card_id(Some(value), "component_arrangement.melded_result")?,
        }),
    }
}

const fn encode_virtual_kind(value: VirtualObjectKind) -> i32 {
    match value {
        VirtualObjectKind::Conjured => wire::VirtualObjectKind::Conjured as i32,
        VirtualObjectKind::RulesCreated => wire::VirtualObjectKind::RulesCreated as i32,
        VirtualObjectKind::SpellCopy => wire::VirtualObjectKind::SpellCopy as i32,
    }
}

fn decode_virtual_kind(value: i32) -> Result<VirtualObjectKind, WireError> {
    match wire::VirtualObjectKind::try_from(value) {
        Ok(wire::VirtualObjectKind::Conjured) => Ok(VirtualObjectKind::Conjured),
        Ok(wire::VirtualObjectKind::RulesCreated) => Ok(VirtualObjectKind::RulesCreated),
        Ok(wire::VirtualObjectKind::SpellCopy) => Ok(VirtualObjectKind::SpellCopy),
        Ok(wire::VirtualObjectKind::Unspecified) | Err(_) => Err(WireError::new(
            super::WireErrorKind::UnknownEnum,
            "virtual.kind",
        )),
    }
}

pub(crate) fn encode_copy_state(value: &CopyState) -> wire::CopyState {
    let CopyState {
        copiable,
        copied_from,
        established_at,
        beneath,
        other_face,
        other_face_nonmodal,
        creator,
    } = value;
    wire::CopyState {
        creator: creator.as_ref().map(encode_reference),
        copiable: Some(encode_copiable(copiable)),
        copied_from: Some(encode_reference(copied_from)),
        established_at: established_at.0,
        beneath: beneath.iter().map(encode_copy_state).collect(),
        other_face: other_face.as_deref().map(encode_copiable),
        other_face_nonmodal: *other_face_nonmodal,
    }
}

pub(crate) fn decode_copy_state(value: wire::CopyState) -> Result<CopyState, WireError> {
    let beneath = value
        .beneath
        .into_iter()
        .map(|layer| {
            if !layer.beneath.is_empty() {
                return Err(WireError::new(
                    super::WireErrorKind::MalformedProtobuf,
                    "copy.beneath",
                ));
            }
            decode_copy_state(layer)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(CopyState {
        copiable: decode_copiable(required(value.copiable, "copy.copiable")?)?,
        copied_from: decode_reference(required(value.copied_from, "copy.copied_from")?)?,
        established_at: Timestamp(value.established_at),
        beneath,
        other_face: value
            .other_face
            .map(decode_copiable)
            .transpose()?
            .map(Box::new),
        other_face_nonmodal: value.other_face_nonmodal,
        creator: value.creator.map(decode_reference).transpose()?,
    })
}

fn encode_copiable(value: &CopiableValues) -> wire::CopiableValues {
    let CopiableValues {
        mana_cost,
        name,
        colors,
        type_line,
        abilities,
        keywords,
        power,
        toughness,
        loyalty,
        defense,
    } = value;
    wire::CopiableValues {
        mana_cost: mana_cost.map(|id| wire::CostExpressionId { value: id.index() }),
        name: Some(encode_card_name_id(*name)),
        color_bits: u32::from(colors.bits()),
        type_line: Some(encode_type_line(type_line)),
        abilities: abilities
            .iter()
            .copied()
            .map(encode_ability_definition_id)
            .collect(),
        keywords: keywords
            .iter()
            .copied()
            .map(encode_keyword_ability_id)
            .collect(),
        power: power.map(vizier_core::CheckedI64::get),
        toughness: toughness.map(vizier_core::CheckedI64::get),
        loyalty: loyalty.map(vizier_core::CheckedI64::get),
        defense: defense.map(vizier_core::CheckedI64::get),
    }
}

fn decode_copiable(value: wire::CopiableValues) -> Result<CopiableValues, WireError> {
    Ok(CopiableValues {
        mana_cost: value
            .mana_cost
            .map(|id| vizier_content_magic::CostExprId::from_index(id.value)),
        name: decode_card_name_id(value.name, "copiable.name")?,
        colors: decode_color_set(value.color_bits)?,
        type_line: decode_type_line(required(value.type_line, "copiable.type_line")?)?,
        abilities: value
            .abilities
            .into_iter()
            .map(|value| decode_ability_definition_id(Some(value), "copiable.abilities"))
            .collect::<Result<_, _>>()?,
        keywords: value
            .keywords
            .into_iter()
            .map(|value| decode_keyword_ability_id(Some(value), "copiable.keywords"))
            .collect::<Result<_, _>>()?,
        power: value.power.map(Into::into),
        toughness: value.toughness.map(Into::into),
        loyalty: value.loyalty.map(Into::into),
        defense: value.defense.map(Into::into),
    })
}

pub(crate) fn encode_role(value: &ObjectRole) -> wire::ObjectRole {
    use wire::object_role::Kind;
    wire::ObjectRole {
        kind: Some(match value {
            ObjectRole::ZoneCard => Kind::ZoneCard(wire::Empty {}),
            ObjectRole::Permanent(value) => Kind::Permanent(encode_permanent(value)),
            ObjectRole::Spell(value) => Kind::Spell(encode_spell(value)),
            ObjectRole::InherentAbility(value) => {
                Kind::InherentAbility(super::speed::encode_ability(value))
            }
            ObjectRole::StackAbility(value) => Kind::StackAbility(encode_stack_ability(value)),
            ObjectRole::Emblem { controller } => Kind::EmblemController(encode_player(*controller)),
        }),
    }
}

pub(crate) fn decode_role(value: wire::ObjectRole) -> Result<ObjectRole, WireError> {
    use wire::object_role::Kind;
    match required(value.kind, "object_role.kind")? {
        Kind::ZoneCard(_) => Ok(ObjectRole::ZoneCard),
        Kind::Permanent(value) => decode_permanent(value).map(ObjectRole::Permanent),
        Kind::Spell(value) => decode_spell(value)
            .map(vizier_core::Shared::new)
            .map(ObjectRole::Spell),
        Kind::InherentAbility(value) => {
            super::speed::decode_ability(value).map(ObjectRole::InherentAbility)
        }
        Kind::StackAbility(value) => decode_stack_ability(value)
            .map(vizier_core::Shared::new)
            .map(ObjectRole::StackAbility),
        Kind::EmblemController(value) => Ok(ObjectRole::Emblem {
            controller: decode_player(value),
        }),
    }
}

pub(crate) fn encode_damage(value: &DamageState) -> wire::DamageState {
    let DamageState {
        marked,
        deathtouch_sources,
        last_marked_at,
    } = value;
    wire::DamageState {
        marked: marked.get(),
        deathtouch_sources: deathtouch_sources.iter().map(encode_reference).collect(),
        last_marked_at: last_marked_at.map(|value| core::EventSeq { value: value.0 }),
    }
}

pub(crate) fn decode_damage(value: wire::DamageState) -> Result<DamageState, WireError> {
    Ok(DamageState {
        marked: value.marked.into(),
        deathtouch_sources: value
            .deathtouch_sources
            .into_iter()
            .map(decode_reference)
            .collect::<Result<_, _>>()?,
        last_marked_at: value.last_marked_at.map(|value| EventSeq(value.value)),
    })
}

pub(crate) fn encode_permanent(value: &PermanentState) -> wire::PermanentState {
    let PermanentState {
        base_controller,
        controlled_since,
        tapped,
        tap_state_epoch,
        phased_out,
        damage,
        battlefield_timestamp,
        last_declared_attacker_turn,
    } = value;
    wire::PermanentState {
        base_controller: Some(encode_player(*base_controller)),
        controlled_since: controlled_since.0,
        tapped: *tapped,
        tap_state_epoch: tap_state_epoch.0,
        phased_out: *phased_out,
        damage: Some(encode_damage(damage)),
        battlefield_timestamp: battlefield_timestamp.0,
        last_declared_attacker_turn: last_declared_attacker_turn.map(|turn| turn.0),
    }
}

pub(crate) fn decode_permanent(value: wire::PermanentState) -> Result<PermanentState, WireError> {
    Ok(PermanentState {
        base_controller: decode_player(required(
            value.base_controller,
            "permanent.base_controller",
        )?),
        controlled_since: Timestamp(value.controlled_since),
        tapped: value.tapped,
        tap_state_epoch: Timestamp(value.tap_state_epoch),
        phased_out: value.phased_out,
        damage: decode_damage(required(value.damage, "permanent.damage")?)?,
        battlefield_timestamp: Timestamp(value.battlefield_timestamp),
        last_declared_attacker_turn: value.last_declared_attacker_turn.map(crate::state::TurnId),
    })
}

fn encode_spell(value: &SpellState) -> wire::SpellState {
    let SpellState {
        controller,
        cast_from,
        cast_via,
        program,
        choices,
        cost,
        payment,
        cast_event,
    } = value;
    wire::SpellState {
        controller: Some(encode_player(*controller)),
        cast_from: Some(encode_location(*cast_from)),
        program: Some(encode_program_id(*program)),
        choices: Some(encode_choices(choices)),
        cost: Some(encode_cost(cost)),
        payment: Some(encode_payment(payment)),
        cast_event: Some(core::EventSeq {
            value: cast_event.0,
        }),
        cast_via: Some(encode_cast_method(*cast_via)),
    }
}

fn decode_spell(value: wire::SpellState) -> Result<SpellState, WireError> {
    Ok(SpellState {
        controller: decode_player(required(value.controller, "spell.controller")?),
        cast_from: decode_location(required(value.cast_from, "spell.cast_from")?)?,
        cast_via: decode_cast_method(required(value.cast_via, "spell.cast_via")?)?,
        program: decode_program_id(value.program, "spell.program")?,
        choices: decode_choices(required(value.choices, "spell.choices")?)?,
        cost: decode_cost(required(value.cost, "spell.cost")?)?,
        payment: decode_payment(required(value.payment, "spell.payment")?)?,
        cast_event: EventSeq(required(value.cast_event, "spell.cast_event")?.value),
    })
}

fn encode_stack_ability(value: &StackAbilityState) -> wire::StackAbilityState {
    let StackAbilityState {
        is_copy,
        instance,
        owner,
        controller,
        kind,
        definition,
        source,
        captured,
        program,
        choices,
        activation_cost,
        source_tap_epoch,
        source_control_epoch,
        payment,
        created_by,
    } = value;
    wire::StackAbilityState {
        is_copy: *is_copy,
        instance: Some(encode_ability_instance_id(*instance)),
        owner: Some(encode_player(*owner)),
        controller: Some(encode_player(*controller)),
        definition: Some(encode_ability_definition_id(*definition)),
        source: Some(encode_reference(source)),
        captured: captured.iter().map(encode_typed).collect(),
        program: Some(encode_program_id(*program)),
        choices: Some(encode_choices(choices)),
        activation_cost: activation_cost.as_ref().map(encode_cost),
        source_tap_epoch: source_tap_epoch.map(|epoch| epoch.0),
        source_control_epoch: source_control_epoch.map(|epoch| epoch.0),
        payment: Some(encode_payment(payment)),
        created_by: Some(core::EventSeq {
            value: created_by.0,
        }),
        kind: Some(encode_stack_ability_kind(*kind)),
    }
}

fn decode_stack_ability(value: wire::StackAbilityState) -> Result<StackAbilityState, WireError> {
    Ok(StackAbilityState {
        is_copy: value.is_copy,
        instance: decode_ability_instance_id(value.instance, "stack_ability.instance")?,
        owner: decode_player(required(value.owner, "stack_ability.owner")?),
        controller: decode_player(required(value.controller, "stack_ability.controller")?),
        kind: decode_stack_ability_kind(required(value.kind, "stack_ability.kind")?)?,
        definition: decode_ability_definition_id(value.definition, "stack_ability.definition")?,
        source: decode_reference(required(value.source, "stack_ability.source")?)?,
        captured: value
            .captured
            .into_iter()
            .map(decode_typed)
            .collect::<Result<_, _>>()?,
        program: decode_program_id(value.program, "stack_ability.program")?,
        choices: decode_choices(required(value.choices, "stack_ability.choices")?)?,
        activation_cost: value.activation_cost.map(decode_cost).transpose()?,
        source_tap_epoch: value.source_tap_epoch.map(Timestamp),
        source_control_epoch: value.source_control_epoch.map(Timestamp),
        payment: decode_payment(required(value.payment, "stack_ability.payment")?)?,
        created_by: EventSeq(required(value.created_by, "stack_ability.created_by")?.value),
    })
}

fn encode_cast_method(value: CastMethod) -> wire::CastMethod {
    use wire::cast_method::Kind;
    wire::CastMethod {
        kind: Some(match value {
            CastMethod::Normal => Kind::Normal(wire::Empty {}),
            CastMethod::Alternative(rule) => Kind::AlternativeRule(encode_rule_tag(rule)),
            CastMethod::Copy => Kind::Copy(wire::Empty {}),
        }),
    }
}

fn decode_cast_method(value: wire::CastMethod) -> Result<CastMethod, WireError> {
    use wire::cast_method::Kind;
    match required(value.kind, "cast_method.kind")? {
        Kind::Normal(_) => Ok(CastMethod::Normal),
        Kind::AlternativeRule(value) => Ok(CastMethod::Alternative(decode_rule_tag(
            Some(value),
            "cast_method.alternative_rule",
        )?)),
        Kind::Copy(_) => Ok(CastMethod::Copy),
    }
}

fn encode_stack_ability_kind(value: StackAbilityKind) -> wire::StackAbilityKind {
    use wire::stack_ability_kind::Kind;
    wire::StackAbilityKind {
        kind: Some(match value {
            StackAbilityKind::Activated => Kind::Activated(wire::Empty {}),
            StackAbilityKind::Triggered { trigger } => Kind::Triggered(encode_trigger_id(trigger)),
            StackAbilityKind::ReflexiveTriggered { trigger } => {
                Kind::ReflexiveTriggered(encode_trigger_id(trigger))
            }
        }),
    }
}

fn decode_stack_ability_kind(value: wire::StackAbilityKind) -> Result<StackAbilityKind, WireError> {
    use wire::stack_ability_kind::Kind;
    match required(value.kind, "stack_ability_kind.kind")? {
        Kind::Activated(_) => Ok(StackAbilityKind::Activated),
        Kind::Triggered(value) => Ok(StackAbilityKind::Triggered {
            trigger: decode_trigger_id(Some(value), "stack_ability_kind.triggered")?,
        }),
        Kind::ReflexiveTriggered(value) => Ok(StackAbilityKind::ReflexiveTriggered {
            trigger: decode_trigger_id(Some(value), "stack_ability_kind.reflexive_triggered")?,
        }),
    }
}

fn encode_object_provenance(value: &ObjectProvenance) -> wire::ObjectProvenance {
    let ObjectProvenance {
        created_by,
        prior_object,
        lineage,
    } = value;
    wire::ObjectProvenance {
        created_by: Some(core::EventSeq {
            value: created_by.0,
        }),
        prior_object: prior_object.map(encode_object_id),
        lineage: Some(encode_object_lineage_id(*lineage)),
    }
}

fn decode_object_provenance(value: wire::ObjectProvenance) -> Result<ObjectProvenance, WireError> {
    Ok(ObjectProvenance {
        created_by: EventSeq(required(value.created_by, "provenance.created_by")?.value),
        prior_object: value.prior_object.map(decode_object_id).transpose()?,
        lineage: decode_object_lineage_id(value.lineage, "provenance.lineage")?,
    })
}

#[cfg(test)]
pub(crate) fn assert_casualty_choices_contract() {
    cost::casualty_tests::casting_election_roundtrips_without_losing_other_choices();
}
