use std::collections::BTreeSet;
use vizier_magic::TargetGroupRelation;

use super::damage::{decode_damage_affected, encode_damage_affected};
use crate::wire::target_relation_rule;

pub(super) use super::super::variable_domain::{decode_variable_range, encode_variable_range};
use super::in_flight::{decode_replacement_option, encode_replacement_option};

use super::{
    DecisionId, PaymentSubject, PendingBasicLandTypeDecision, PendingComponentDecision,
    PendingDamageInterceptionOption, PendingDamageOrderDecision, PendingDiscardPlacementDecision,
    PendingManaAbilityDecision, PendingManaPaymentDecision, PendingModeDecision,
    PendingObjectChoiceDecision, PendingObjectGroupDecision, PendingReplacementDecision,
    PendingTapStateDecision, PendingTargetDecision, PendingTargetGroup, PendingTextWordDecision,
    PendingVariableDecision, StateRevision, Target, WireError, bounded, core,
    decode_basic_land_type, decode_component_id, decode_damage_interception_kind, decode_entity,
    decode_object_group_choice_kind, decode_object_id, decode_player, decode_text_word_domain,
    encode_basic_land_type, encode_component_id, encode_damage_interception_kind, encode_entity,
    encode_object_group_choice_kind, encode_object_id, encode_player, encode_text_word_domain,
    private, required, wire,
};

pub(super) fn encode_pending_replacement(
    value: &PendingReplacementDecision,
) -> private::PendingReplacementDecision {
    let PendingReplacementDecision {
        id,
        player,
        authority,
        expected_revision,
        options,
    } = value;
    private::PendingReplacementDecision {
        decision: Some(core::DecisionId { value: id.0 }),
        player: Some(encode_player(*player)),
        authority: Some(encode_player(*authority)),
        expected_revision: Some(core::StateRevision {
            value: expected_revision.0,
        }),
        options: options
            .iter()
            .copied()
            .map(encode_replacement_option)
            .collect(),
    }
}

pub(super) fn decode_pending_replacement(
    value: private::PendingReplacementDecision,
) -> Result<PendingReplacementDecision, WireError> {
    bounded(value.options.len(), "pending_replacement.options")?;
    let mut ids = BTreeSet::new();
    let options = value
        .options
        .into_iter()
        .map(|option| {
            if option.option_id == 0 || !ids.insert(option.option_id) {
                return Err(WireError::new(
                    super::WireErrorKind::InvalidDecision,
                    "pending_replacement.options",
                ));
            }
            decode_replacement_option(option)
        })
        .collect::<Result<Vec<_>, WireError>>()?;
    if options.is_empty() {
        return Err(WireError::new(
            super::WireErrorKind::EmptyCollection,
            "pending_replacement.options",
        ));
    }
    Ok(PendingReplacementDecision {
        id: DecisionId(required(value.decision, "pending_replacement.decision")?.value),
        player: decode_player(required(value.player, "pending_replacement.player")?),
        authority: decode_player(required(value.authority, "pending_replacement.authority")?),
        expected_revision: StateRevision(
            required(
                value.expected_revision,
                "pending_replacement.expected_revision",
            )?
            .value,
        ),
        options,
    })
}

pub(super) fn encode_pending_object_group(
    value: &PendingObjectGroupDecision,
) -> private::PendingObjectGroupDecision {
    let PendingObjectGroupDecision {
        id,
        player,
        authority,
        source,
        expected_revision,
        kind,
        minimum,
        maximum,
        ordered,
        candidates,
    } = value;
    private::PendingObjectGroupDecision {
        decision: Some(core::DecisionId { value: id.0 }),
        player: Some(encode_player(*player)),
        authority: Some(encode_player(*authority)),
        source: source.map(encode_object_id),
        expected_revision: Some(core::StateRevision {
            value: expected_revision.0,
        }),
        kind: encode_object_group_choice_kind(*kind),
        minimum: *minimum,
        maximum: *maximum,
        ordered: *ordered,
        candidates: candidates.iter().copied().map(encode_object_id).collect(),
    }
}

pub(super) fn encode_pending_component(
    value: &PendingComponentDecision,
) -> private::PendingComponentDecision {
    let PendingComponentDecision {
        id,
        player,
        authority,
        source,
        expected_revision,
        candidates,
    } = value;
    private::PendingComponentDecision {
        decision: Some(core::DecisionId { value: id.0 }),
        player: Some(encode_player(*player)),
        authority: Some(encode_player(*authority)),
        source: source.map(encode_object_id),
        expected_revision: Some(core::StateRevision {
            value: expected_revision.0,
        }),
        candidates: candidates
            .iter()
            .copied()
            .map(encode_component_id)
            .collect(),
    }
}

pub(super) fn encode_component_selection(
    decision: DecisionId,
    revision: StateRevision,
    component: crate::state::CardComponentId,
) -> private::StoredComponentSelectionDecision {
    private::StoredComponentSelectionDecision {
        decision: Some(core::DecisionId { value: decision.0 }),
        decision_revision: Some(core::StateRevision { value: revision.0 }),
        component: Some(encode_component_id(component)),
    }
}

pub(super) fn decode_component_selection(
    value: private::StoredComponentSelectionDecision,
) -> Result<crate::MagicCommand, WireError> {
    Ok(crate::MagicCommand::ChooseComponent {
        decision_id: DecisionId(required(value.decision, "stored.component.decision")?.value),
        decision_revision: StateRevision(
            required(
                value.decision_revision,
                "stored.component.decision_revision",
            )?
            .value,
        ),
        component: decode_component_id(value.component, "stored.component.component")?,
    })
}

pub(super) fn decode_pending_component(
    value: private::PendingComponentDecision,
) -> Result<PendingComponentDecision, WireError> {
    bounded(value.candidates.len(), "pending_component.candidates")?;
    let candidates = value
        .candidates
        .into_iter()
        .map(|candidate| decode_component_id(Some(candidate), "pending_component.candidate"))
        .collect::<Result<Vec<_>, _>>()?;
    if candidates.is_empty()
        || candidates.iter().copied().collect::<BTreeSet<_>>().len() != candidates.len()
    {
        return Err(WireError::new(
            super::WireErrorKind::DuplicateKey,
            "pending_component.candidates",
        ));
    }
    Ok(PendingComponentDecision {
        id: DecisionId(required(value.decision, "pending_component.decision")?.value),
        player: decode_player(required(value.player, "pending_component.player")?),
        authority: decode_player(required(value.authority, "pending_component.authority")?),
        source: value.source.map(decode_object_id).transpose()?,
        expected_revision: StateRevision(
            required(
                value.expected_revision,
                "pending_component.expected_revision",
            )?
            .value,
        ),
        candidates,
    })
}

pub(super) fn decode_pending_object_group(
    value: private::PendingObjectGroupDecision,
) -> Result<PendingObjectGroupDecision, WireError> {
    bounded(value.candidates.len(), "pending_object_group.candidates")?;
    if value.minimum > value.maximum || value.maximum as usize > value.candidates.len() {
        return Err(WireError::new(
            super::WireErrorKind::OutOfRange,
            "pending_object_group.range",
        ));
    }
    let candidates = value
        .candidates
        .into_iter()
        .map(decode_object_id)
        .collect::<Result<Vec<_>, _>>()?;
    if candidates.iter().copied().collect::<BTreeSet<_>>().len() != candidates.len() {
        return Err(WireError::new(
            super::WireErrorKind::DuplicateKey,
            "pending_object_group.candidates",
        ));
    }
    Ok(PendingObjectGroupDecision {
        id: DecisionId(required(value.decision, "pending_object_group.decision")?.value),
        player: decode_player(required(value.player, "pending_object_group.player")?),
        authority: decode_player(required(value.authority, "pending_object_group.authority")?),
        source: value.source.map(decode_object_id).transpose()?,
        expected_revision: StateRevision(
            required(
                value.expected_revision,
                "pending_object_group.expected_revision",
            )?
            .value,
        ),
        kind: decode_object_group_choice_kind(value.kind, "pending_object_group.kind")?,
        minimum: value.minimum,
        maximum: value.maximum,
        ordered: value.ordered,
        candidates,
    })
}

pub(super) fn encode_pending_discard_placement(
    value: &PendingDiscardPlacementDecision,
) -> private::PendingDiscardPlacementDecision {
    let PendingDiscardPlacementDecision {
        id,
        player,
        authority,
        source,
        expected_revision,
        cards,
    } = value;
    private::PendingDiscardPlacementDecision {
        decision: Some(core::DecisionId { value: id.0 }),
        player: Some(encode_player(*player)),
        authority: Some(encode_player(*authority)),
        source: source.map(encode_object_id),
        expected_revision: Some(core::StateRevision {
            value: expected_revision.0,
        }),
        cards: cards.iter().copied().map(encode_object_id).collect(),
    }
}

pub(super) fn decode_pending_discard_placement(
    value: private::PendingDiscardPlacementDecision,
) -> Result<PendingDiscardPlacementDecision, WireError> {
    bounded(value.cards.len(), "pending_discard_placement.cards")?;
    let cards = value
        .cards
        .into_iter()
        .map(decode_object_id)
        .collect::<Result<Vec<_>, _>>()?;
    if cards.is_empty() {
        return Err(WireError::new(
            super::WireErrorKind::EmptyCollection,
            "pending_discard_placement.cards",
        ));
    }
    if cards.iter().copied().collect::<BTreeSet<_>>().len() != cards.len() {
        return Err(WireError::new(
            super::WireErrorKind::DuplicateKey,
            "pending_discard_placement.cards",
        ));
    }
    Ok(PendingDiscardPlacementDecision {
        id: DecisionId(required(value.decision, "pending_discard_placement.decision")?.value),
        player: decode_player(required(value.player, "pending_discard_placement.player")?),
        authority: decode_player(required(
            value.authority,
            "pending_discard_placement.authority",
        )?),
        source: value.source.map(decode_object_id).transpose()?,
        expected_revision: StateRevision(
            required(
                value.expected_revision,
                "pending_discard_placement.expected_revision",
            )?
            .value,
        ),
        cards,
    })
}

pub(super) fn encode_mana_ability_selection(
    decision_id: DecisionId,
    decision_revision: StateRevision,
    activation: crate::ManaAbilityActivation,
) -> private::StoredManaAbilitySelectionDecision {
    private::StoredManaAbilitySelectionDecision {
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: Some(core::StateRevision {
            value: decision_revision.0,
        }),
        activation: Some(super::encode_mana_activation(activation)),
    }
}

pub(super) fn encode_pending_mana_ability(
    value: &PendingManaAbilityDecision,
) -> private::PendingManaAbilityDecision {
    let PendingManaAbilityDecision {
        id,
        player,
        authority,
        spell,
        expected_revision,
        sources,
    } = value;
    private::PendingManaAbilityDecision {
        decision: Some(core::DecisionId { value: id.0 }),
        player: Some(encode_player(*player)),
        authority: Some(encode_player(*authority)),
        spell: Some(encode_object_id(*spell)),
        expected_revision: Some(core::StateRevision {
            value: expected_revision.0,
        }),
        sources: sources
            .iter()
            .copied()
            .map(super::encode_mana_activation)
            .collect(),
    }
}

pub(super) fn decode_pending_mana_ability(
    value: private::PendingManaAbilityDecision,
) -> Result<PendingManaAbilityDecision, WireError> {
    Ok(PendingManaAbilityDecision {
        id: DecisionId(required(value.decision, "pending_mana_ability.decision")?.value),
        player: decode_player(required(value.player, "pending_mana_ability.player")?),
        authority: decode_player(required(value.authority, "pending_mana_ability.authority")?),
        spell: decode_object_id(required(value.spell, "pending_mana_ability.spell")?)?,
        expected_revision: StateRevision(
            required(
                value.expected_revision,
                "pending_mana_ability.expected_revision",
            )?
            .value,
        ),
        sources: value
            .sources
            .into_iter()
            .map(|activation| super::decode_mana_activation(&activation))
            .collect::<Result<_, _>>()?,
    })
}

pub(super) fn encode_pending_modes(value: &PendingModeDecision) -> private::PendingModeDecision {
    let PendingModeDecision {
        allow_repetition,
        budget,
        id,
        player,
        authority,
        spell,
        expected_revision,
        minimum,
        maximum,
        modes,
    } = value;
    private::PendingModeDecision {
        allow_repetition: *allow_repetition,
        budget: budget.as_ref().map(|budget| budget.total),
        weights: budget
            .as_ref()
            .map_or_else(Vec::new, |budget| budget.weights.clone()),
        decision: Some(core::DecisionId { value: id.0 }),
        player: Some(encode_player(*player)),
        authority: Some(encode_player(*authority)),
        spell: Some(encode_object_id(*spell)),
        expected_revision: Some(core::StateRevision {
            value: expected_revision.0,
        }),
        minimum: *minimum,
        maximum: *maximum,
        modes: modes.iter().map(|mode| mode.0).collect(),
    }
}

pub(super) fn encode_pending_basic_land_type(
    value: &PendingBasicLandTypeDecision,
) -> private::PendingBasicLandTypeDecision {
    let PendingBasicLandTypeDecision {
        id,
        player,
        authority,
        source,
        expected_revision,
        excluded,
    } = value;
    private::PendingBasicLandTypeDecision {
        decision: Some(core::DecisionId { value: id.0 }),
        player: Some(encode_player(*player)),
        authority: Some(encode_player(*authority)),
        source: Some(encode_object_id(*source)),
        expected_revision: Some(core::StateRevision {
            value: expected_revision.0,
        }),
        excluded: excluded.map(encode_basic_land_type),
    }
}

pub(super) fn decode_pending_basic_land_type(
    value: private::PendingBasicLandTypeDecision,
) -> Result<PendingBasicLandTypeDecision, WireError> {
    Ok(PendingBasicLandTypeDecision {
        id: DecisionId(required(value.decision, "pending_basic_land_type.decision")?.value),
        player: decode_player(required(value.player, "pending_basic_land_type.player")?),
        authority: decode_player(required(
            value.authority,
            "pending_basic_land_type.authority",
        )?),
        source: decode_object_id(required(value.source, "pending_basic_land_type.source")?)?,
        excluded: value
            .excluded
            .map(|land_type| decode_basic_land_type(land_type, "pending_basic_land_type.excluded"))
            .transpose()?,
        expected_revision: StateRevision(
            required(
                value.expected_revision,
                "pending_basic_land_type.expected_revision",
            )?
            .value,
        ),
    })
}

pub(super) fn encode_pending_text_word(
    value: &PendingTextWordDecision,
) -> private::PendingTextWordDecision {
    let PendingTextWordDecision {
        id,
        player,
        authority,
        source,
        target,
        domain,
        expected_revision,
    } = value;
    private::PendingTextWordDecision {
        decision: Some(core::DecisionId { value: id.0 }),
        player: Some(encode_player(*player)),
        authority: Some(encode_player(*authority)),
        source: Some(encode_object_id(*source)),
        target: Some(encode_object_id(*target)),
        domain: encode_text_word_domain(*domain),
        expected_revision: Some(core::StateRevision {
            value: expected_revision.0,
        }),
    }
}

pub(super) fn decode_pending_text_word(
    value: private::PendingTextWordDecision,
) -> Result<PendingTextWordDecision, WireError> {
    Ok(PendingTextWordDecision {
        id: DecisionId(required(value.decision, "pending_text_word.decision")?.value),
        player: decode_player(required(value.player, "pending_text_word.player")?),
        authority: decode_player(required(value.authority, "pending_text_word.authority")?),
        source: decode_object_id(required(value.source, "pending_text_word.source")?)?,
        target: decode_object_id(required(value.target, "pending_text_word.target")?)?,
        domain: decode_text_word_domain(value.domain, "pending_text_word.domain")?,
        expected_revision: StateRevision(
            required(
                value.expected_revision,
                "pending_text_word.expected_revision",
            )?
            .value,
        ),
    })
}

pub(super) fn encode_pending_damage_order(
    value: &PendingDamageOrderDecision,
) -> private::PendingDamageOrderDecision {
    let PendingDamageOrderDecision {
        id,
        player,
        authority,
        expected_revision,
        options,
    } = value;
    private::PendingDamageOrderDecision {
        decision: Some(core::DecisionId { value: id.0 }),
        player: Some(encode_player(*player)),
        expected_revision: Some(core::StateRevision {
            value: expected_revision.0,
        }),
        authority: Some(encode_player(*authority)),
        options: options
            .iter()
            .map(
                |PendingDamageInterceptionOption {
                     id,
                     kind,
                     source,
                     share,
                 }| {
                    private::PendingDamageInterceptionOption {
                        option_id: *id,
                        kind: encode_damage_interception_kind(*kind),
                        source: source.map(encode_object_id),
                        share: share.map(|share| private::PendingDamageShare {
                            recipient: Some(encode_damage_affected(share.recipient)),
                            dealer: share.dealer.map(encode_object_id),
                            amount: share.amount,
                        }),
                    }
                },
            )
            .collect(),
    }
}

pub(super) fn decode_pending_damage_order(
    value: private::PendingDamageOrderDecision,
) -> Result<PendingDamageOrderDecision, WireError> {
    bounded(value.options.len(), "pending_damage_order.options")?;
    let mut ids = BTreeSet::new();
    let options = value
        .options
        .into_iter()
        .map(|option| {
            if option.option_id == 0 || !ids.insert(option.option_id) {
                return Err(WireError::new(
                    super::WireErrorKind::InvalidDecision,
                    "pending_damage_order.options",
                ));
            }
            Ok(PendingDamageInterceptionOption {
                id: option.option_id,
                kind: decode_damage_interception_kind(
                    option.kind,
                    "pending_damage_order.options.kind",
                )?,
                source: option.source.map(decode_object_id).transpose()?,
                share: option
                    .share
                    .map(|share| {
                        Ok::<_, WireError>(crate::DamageOrderShare {
                            dealer: share.dealer.map(decode_object_id).transpose()?,
                            recipient: decode_damage_affected(required(
                                share.recipient,
                                "pending_damage_order.options.share.recipient",
                            )?)?,
                            amount: share.amount,
                        })
                    })
                    .transpose()?,
            })
        })
        .collect::<Result<Vec<_>, WireError>>()?;
    if options.len() < 2 {
        return Err(WireError::new(
            super::WireErrorKind::InvalidDecision,
            "pending_damage_order.options",
        ));
    }
    Ok(PendingDamageOrderDecision {
        id: DecisionId(required(value.decision, "pending_damage_order.decision")?.value),
        player: decode_player(required(value.player, "pending_damage_order.player")?),
        authority: decode_player(required(value.authority, "pending_damage_order.authority")?),
        expected_revision: StateRevision(
            required(
                value.expected_revision,
                "pending_damage_order.expected_revision",
            )?
            .value,
        ),
        options,
    })
}

pub(super) fn encode_pending_tap_state(
    value: &PendingTapStateDecision,
) -> private::PendingTapStateDecision {
    let PendingTapStateDecision {
        id,
        player,
        authority,
        source,
        target,
        expected_revision,
    } = value;
    private::PendingTapStateDecision {
        decision: Some(core::DecisionId { value: id.0 }),
        player: Some(encode_player(*player)),
        authority: Some(encode_player(*authority)),
        source: Some(encode_object_id(*source)),
        target: Some(encode_object_id(*target)),
        expected_revision: Some(core::StateRevision {
            value: expected_revision.0,
        }),
    }
}

pub(super) fn decode_pending_tap_state(
    value: private::PendingTapStateDecision,
) -> Result<PendingTapStateDecision, WireError> {
    Ok(PendingTapStateDecision {
        id: DecisionId(required(value.decision, "pending_tap_state.decision")?.value),
        player: decode_player(required(value.player, "pending_tap_state.player")?),
        authority: decode_player(required(value.authority, "pending_tap_state.authority")?),
        source: decode_object_id(required(value.source, "pending_tap_state.source")?)?,
        target: decode_object_id(required(value.target, "pending_tap_state.target")?)?,
        expected_revision: StateRevision(
            required(
                value.expected_revision,
                "pending_tap_state.expected_revision",
            )?
            .value,
        ),
    })
}

pub(super) fn decode_pending_modes(
    value: private::PendingModeDecision,
) -> Result<PendingModeDecision, WireError> {
    Ok(PendingModeDecision {
        allow_repetition: value.allow_repetition,
        budget: crate::wire::decode_mode_budget(value.budget, value.weights, value.modes.len())?,
        id: DecisionId(required(value.decision, "pending_modes.decision")?.value),
        player: decode_player(required(value.player, "pending_modes.player")?),
        authority: decode_player(required(value.authority, "pending_modes.authority")?),
        spell: decode_object_id(required(value.spell, "pending_modes.spell")?)?,
        expected_revision: StateRevision(
            required(value.expected_revision, "pending_modes.expected_revision")?.value,
        ),
        minimum: value.minimum,
        maximum: value.maximum,
        modes: value
            .modes
            .into_iter()
            .map(vizier_magic::state::ModeId)
            .collect(),
    })
}

pub(super) fn encode_pending_variables(
    value: &PendingVariableDecision,
) -> private::PendingVariableDecision {
    let PendingVariableDecision {
        id,
        player,
        authority,
        spell,
        expected_revision,
        variables,
    } = value;
    private::PendingVariableDecision {
        decision: Some(core::DecisionId { value: id.0 }),
        player: Some(encode_player(*player)),
        authority: Some(encode_player(*authority)),
        spell: Some(encode_object_id(*spell)),
        expected_revision: Some(core::StateRevision {
            value: expected_revision.0,
        }),
        variables: variables.iter().map(encode_variable_range).collect(),
    }
}

pub(super) fn encode_pending_object_choice(
    value: &PendingObjectChoiceDecision,
) -> private::PendingObjectChoiceDecision {
    let PendingObjectChoiceDecision {
        id,
        player,
        authority,
        source,
        expected_revision,
        candidates,
    } = value;
    private::PendingObjectChoiceDecision {
        decision: Some(core::DecisionId { value: id.0 }),
        player: Some(encode_player(*player)),
        authority: Some(encode_player(*authority)),
        source: Some(encode_object_id(*source)),
        expected_revision: Some(core::StateRevision {
            value: expected_revision.0,
        }),
        candidates: candidates.iter().copied().map(encode_object_id).collect(),
    }
}

pub(super) fn decode_pending_object_choice(
    value: private::PendingObjectChoiceDecision,
) -> Result<PendingObjectChoiceDecision, WireError> {
    Ok(PendingObjectChoiceDecision {
        id: DecisionId(required(value.decision, "pending_object.decision")?.value),
        player: decode_player(required(value.player, "pending_object.player")?),
        authority: decode_player(required(value.authority, "pending_object.authority")?),
        source: decode_object_id(required(value.source, "pending_object.source")?)?,
        expected_revision: StateRevision(
            required(value.expected_revision, "pending_object.expected_revision")?.value,
        ),
        candidates: value
            .candidates
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
    })
}

pub(super) fn decode_pending_variables(
    value: private::PendingVariableDecision,
) -> Result<PendingVariableDecision, WireError> {
    Ok(PendingVariableDecision {
        id: DecisionId(required(value.decision, "pending_variables.decision")?.value),
        player: decode_player(required(value.player, "pending_variables.player")?),
        authority: decode_player(required(value.authority, "pending_variables.authority")?),
        spell: decode_object_id(required(value.spell, "pending_variables.spell")?)?,
        expected_revision: StateRevision(
            required(
                value.expected_revision,
                "pending_variables.expected_revision",
            )?
            .value,
        ),
        variables: value
            .variables
            .into_iter()
            .map(decode_variable_range)
            .collect::<Result<_, _>>()?,
    })
}

pub(super) fn encode_pending_payment(
    value: &PendingManaPaymentDecision,
) -> private::PendingManaPaymentDecision {
    use private::pending_mana_payment_decision::Subject;
    let PendingManaPaymentDecision {
        id,
        player,
        authority,
        subject,
        sources,
        special_sources,
        sacrifices,
        counters,
        expected_revision,
        cancelable,
        teamwork_available: _,
        kicker_available: _,
        second_kicker_available: _,
        replicate_available: _,
        bargain_available: _,
        buyback_available,
    } = value;
    private::PendingManaPaymentDecision {
        buyback_available: *buyback_available,
        decision: Some(core::DecisionId { value: id.0 }),
        player: Some(encode_player(*player)),
        authority: Some(encode_player(*authority)),
        subject: Some(match subject {
            PaymentSubject::Spell(object) => Subject::Spell(encode_object_id(*object)),
            PaymentSubject::ActivatedAbility(activation) => {
                Subject::ActivatedAbility(super::encode_ability_activation(*activation))
            }
            PaymentSubject::ResolutionAbility(object) => {
                Subject::ResolutionAbility(encode_object_id(*object))
            }
            PaymentSubject::SpecialAction(effect) => Subject::SpecialAction(encode_entity(*effect)),
            PaymentSubject::CombatDeclaration => {
                Subject::CombatDeclaration(private::InFlightCombatDeclarationSubject {})
            }
        }),
        sources: sources
            .iter()
            .copied()
            .map(super::activation::encode_mana_activation)
            .collect(),
        special_sources: special_sources.iter().copied().map(encode_entity).collect(),
        sacrifices: sacrifices.iter().copied().map(encode_object_id).collect(),
        counters: counters
            .iter()
            .copied()
            .map(super::encode_counter_pick)
            .collect(),
        expected_revision: Some(core::StateRevision {
            value: expected_revision.0,
        }),
        cancelable: *cancelable,
    }
}

pub(super) fn decode_pending_payment(
    value: private::PendingManaPaymentDecision,
) -> Result<PendingManaPaymentDecision, WireError> {
    use private::pending_mana_payment_decision::Subject;
    let subject = match required(value.subject, "pending_payment.subject")? {
        Subject::Spell(object) => PaymentSubject::Spell(decode_object_id(object)?),
        Subject::ActivatedAbility(activation) => {
            PaymentSubject::ActivatedAbility(super::decode_ability_activation(activation)?)
        }
        Subject::ResolutionAbility(object) => {
            PaymentSubject::ResolutionAbility(decode_object_id(object)?)
        }
        Subject::SpecialAction(effect) => PaymentSubject::SpecialAction(decode_entity(effect)?),
        Subject::CombatDeclaration(_) => PaymentSubject::CombatDeclaration,
    };
    Ok(PendingManaPaymentDecision {
        teamwork_available: false.into(),
        kicker_available: false,
        second_kicker_available: false,
        replicate_available: Vec::new(),
        bargain_available: false.into(),
        buyback_available: value.buyback_available,
        id: DecisionId(required(value.decision, "pending_payment.decision")?.value),
        player: decode_player(required(value.player, "pending_payment.player")?),
        authority: decode_player(required(value.authority, "pending_payment.authority")?),
        subject,
        sources: value
            .sources
            .into_iter()
            .map(|activation| super::activation::decode_mana_activation(&activation))
            .collect::<Result<_, _>>()?,
        special_sources: value
            .special_sources
            .into_iter()
            .map(decode_entity)
            .collect::<Result<_, _>>()?,
        sacrifices: value
            .sacrifices
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        counters: value
            .counters
            .into_iter()
            .map(super::decode_counter_pick)
            .collect::<Result<_, _>>()?,
        expected_revision: StateRevision(
            required(value.expected_revision, "pending_payment.expected_revision")?.value,
        ),
        cancelable: value.cancelable,
    })
}

pub(super) fn encode_pending(value: &PendingTargetDecision) -> private::PendingTargetDecision {
    let PendingTargetDecision {
        id,
        player,
        authority,
        spell,
        expected_revision,
        groups,
    } = value;
    private::PendingTargetDecision {
        decision: Some(core::DecisionId { value: id.0 }),
        player: Some(encode_player(*player)),
        authority: Some(encode_player(*authority)),
        spell: Some(encode_object_id(*spell)),
        expected_revision: Some(core::StateRevision {
            value: expected_revision.0,
        }),
        groups: groups.iter().map(encode_pending_group).collect(),
    }
}

pub(super) fn decode_pending(
    value: private::PendingTargetDecision,
) -> Result<PendingTargetDecision, WireError> {
    Ok(PendingTargetDecision {
        id: DecisionId(required(value.decision, "pending.decision")?.value),
        player: decode_player(required(value.player, "pending.player")?),
        authority: decode_player(required(value.authority, "pending.authority")?),
        spell: decode_object_id(required(value.spell, "pending.spell")?)?,
        expected_revision: StateRevision(
            required(value.expected_revision, "pending.expected_revision")?.value,
        ),
        groups: value
            .groups
            .into_iter()
            .map(decode_pending_group)
            .collect::<Result<_, WireError>>()?,
    })
}

pub(super) fn encode_pending_group(value: &PendingTargetGroup) -> private::PendingTargetGroup {
    let PendingTargetGroup {
        id,
        minimum,
        maximum,
        ordered,
        allow_repeated,
        legal_targets,
        candidate_partitions,
        relations,
    } = value;
    private::PendingTargetGroup {
        group_id: Some(wire::TargetGroupId { value: *id }),
        minimum: *minimum,
        maximum: *maximum,
        ordered: *ordered,
        allow_repeated: *allow_repeated,
        legal_targets: legal_targets.iter().copied().map(encode_target).collect(),
        candidate_partitions: candidate_partitions
            .iter()
            .map(|partition| private::PendingTargetPartition {
                candidates: partition.iter().copied().map(encode_target).collect(),
            })
            .collect(),
        relations: relations.iter().map(encode_pending_relation).collect(),
    }
}

fn encode_pending_relation(value: &TargetGroupRelation<Target>) -> private::PendingTargetRelation {
    let Ok((rule, limit, other_group, members)) =
        target_relation_rule::split(value, |target, values| {
            Ok::<_, std::convert::Infallible>(private::PendingTargetRelationMember {
                target: Some(encode_target(*target)),
                values,
            })
        });
    private::PendingTargetRelation {
        rule,
        limit,
        other_group,
        members,
    }
}

fn decode_pending_relation(
    value: private::PendingTargetRelation,
) -> Result<TargetGroupRelation<Target>, WireError> {
    target_relation_rule::join(
        (value.rule, value.limit, value.other_group),
        value.members,
        |member| {
            let target = target_relation_rule::present(member.target)?;
            Ok((decode_target(target)?, member.values))
        },
    )
}

pub(super) fn decode_pending_group(
    value: private::PendingTargetGroup,
) -> Result<PendingTargetGroup, WireError> {
    Ok(PendingTargetGroup {
        id: required(value.group_id, "pending.group_id")?.value,
        minimum: value.minimum,
        maximum: value.maximum,
        ordered: value.ordered,
        allow_repeated: value.allow_repeated,
        legal_targets: value
            .legal_targets
            .into_iter()
            .map(decode_target)
            .collect::<Result<_, _>>()?,
        candidate_partitions: value
            .candidate_partitions
            .into_iter()
            .map(|partition| {
                partition
                    .candidates
                    .into_iter()
                    .map(decode_target)
                    .collect()
            })
            .collect::<Result<_, _>>()?,
        relations: value
            .relations
            .into_iter()
            .map(decode_pending_relation)
            .collect::<Result<_, _>>()?,
    })
}

pub(super) fn encode_target(value: Target) -> wire::Target {
    use wire::target::Kind;
    wire::Target {
        kind: Some(match value {
            Target::Player(value) => Kind::Player(encode_player(value)),
            Target::Object(value) => Kind::Object(encode_object_id(value)),
        }),
    }
}

pub(super) fn decode_target(value: wire::Target) -> Result<Target, WireError> {
    use wire::target::Kind;
    match required(value.kind, "pending.target.kind")? {
        Kind::Player(value) => Ok(Target::Player(decode_player(value))),
        Kind::Object(value) => decode_object_id(value).map(Target::Object),
        Kind::Team(_) => Err(WireError::new(
            super::super::WireErrorKind::InvalidTarget,
            "pending.target.team",
        )),
    }
}
