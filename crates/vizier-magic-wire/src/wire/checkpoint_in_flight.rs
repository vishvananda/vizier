#![forbid(clippy::wildcard_enum_match_arm)]
// This private codec shard intentionally shares the parent module's bounded
// encode/decode helpers.
#[allow(
    clippy::wildcard_imports,
    reason = "this private codec shard shares the parent's bounded wire helpers"
)]
use super::*;
use vizier_magic::PlayerChoicePurpose;
#[path = "checkpoint_batch_optional_payments.rs"]
mod batch_optional_payments;

const COIN_FLIP_STAGE_MARKER: u32 = u32::MAX - 2;

pub(super) fn encode_in_flight(value: &InFlightAction) -> private::InFlightAction {
    // Exhaustive on purpose: extending pending work requires a wire decision.
    let InFlightAction {
        meta,
        address,
        decision_player,
        subject,
        cast_face,
        cast_choices,
        stage,
        evaluation,
        boundary_damage,
        activated_mana_abilities,
        source_mana_rewards,
        activated_special_mana,
        spent_floating,
        assist,
        mana_ability,
        object_group_selections,
        batch_optional_payment_answers,
        discard_placement_selections,
        random_discard_witnesses,
        rule_replacement_selections,
        decision,
        decision_revision,
        base_event,
        base_transaction,
        base_event_chain_hash,
        base_state_hash,
        rng_checkpoint,
        resume_hash,
    } = value;
    private::InFlightAction {
        boundary_damage: boundary_damage
            .as_deref()
            .map(super::boundary_damage::encode),
        evaluation: evaluation
            .as_ref()
            .map(crate::wire::evaluation::encode_bound),
        address: Some(crate::wire::topology::encode_flow_address(address)),
        meta: Some(encode_command_meta(*meta)),
        subject: Some(encode_in_flight_subject(*subject)),
        cast_face: cast_face.map(super::super::encode_face_id),
        cast_choices: Some(super::super::object::encode_choices_for_execution(
            cast_choices,
        )),
        stage: Some(encode_in_flight_stage(stage)),
        activated_mana_abilities: super::activation::encode_payment_sources(
            activated_mana_abilities,
            source_mana_rewards,
        ),
        activated_special_mana: activated_special_mana
            .iter()
            .copied()
            .map(encode_entity)
            .collect(),
        spent_floating: spent_floating.clone(),
        assist: assist.as_ref().map(super::assist::encode),
        paid_mana_ability: mana_ability
            .as_deref()
            .map(|mana| encode_mana_activation(mana.activation)),
        next_mana_trigger: mana_ability
            .as_deref()
            .and_then(|mana| mana.next_mana_trigger),
        mana_trigger_payment_resume: mana_ability
            .as_deref()
            .and_then(|mana| mana.payment_resume.as_deref())
            .map(super::super::object::encode_choices_for_execution),
        paid_mana_triggers: mana_ability
            .as_deref()
            .and_then(|mana| mana.triggered_mana.as_deref())
            .map(super::triggered_mana::encode),
        object_group_selections: object_group_selections
            .iter()
            .map(encode_object_group_selection)
            .collect(),
        batch_optional_payment_answers: batch_optional_payments::encode(
            batch_optional_payment_answers,
        ),
        discard_placement_selections: discard_placement_selections
            .iter()
            .map(encode_discard_placement_selection)
            .collect(),
        random_discard_witnesses: random_discard_witnesses
            .iter()
            .map(encode_random_discard_witness)
            .collect(),
        rule_replacement_selections: rule_replacement_selections
            .iter()
            .map(encode_rule_replacement_selection)
            .collect(),
        decision: Some(core::DecisionId { value: decision.0 }),
        decision_revision: Some(core::StateRevision {
            value: decision_revision.0,
        }),
        base_event: Some(core::EventSeq {
            value: base_event.0,
        }),
        base_transaction: Some(encode_transaction_id(*base_transaction)),
        base_event_chain_hash: Some(encode_hash(*base_event_chain_hash)),
        base_state_hash: Some(encode_hash(*base_state_hash)),
        rng_checkpoint: Some(encode_rng(*rng_checkpoint)),
        resume_hash: Some(encode_hash(*resume_hash)),
        origin: Some(encode_command_origin(meta.origin)),
        decision_player: Some(encode_player(*decision_player)),
    }
}

fn encode_in_flight_stage(stage: &InFlightStage) -> private::in_flight_action::Stage {
    use private::in_flight_action::Stage;
    match stage {
        InFlightStage::EntryValues(progress) => Stage::EntryValues(encode_entry_values(progress)),
        InFlightStage::TriggerOrder { candidates } => {
            Stage::TriggerOrder(private::InFlightTriggerOrderStage {
                candidates: candidates
                    .iter()
                    .copied()
                    .map(crate::wire::encode_trigger_id)
                    .collect(),
            })
        }
        InFlightStage::Modes {
            minimum,
            maximum,
            modes,
            gift,
        } => Stage::Modes(private::InFlightModeStage {
            minimum: *minimum,
            maximum: *maximum,
            modes: modes.iter().map(|mode| mode.0).collect(),
            choices: Some(super::super::object::encode_choices_for_execution(
                &vizier_magic::state::StackChoices {
                    gift: *gift,
                    ..vizier_magic::state::StackChoices::default()
                },
            )),
        }),
        InFlightStage::Variables { variables, choices } => {
            Stage::Variables(private::InFlightVariableStage {
                variables: variables.iter().map(encode_variable_range).collect(),
                choices: Some(super::super::object::encode_choices_for_execution(choices)),
            })
        }
        InFlightStage::Targets { groups, choices } => {
            Stage::Targets(private::InFlightTargetStage {
                groups: groups.iter().map(encode_pending_group).collect(),
                choices: Some(super::super::object::encode_choices_for_execution(choices)),
            })
        }
        InFlightStage::ValueChoice { candidates } => {
            Stage::ValueChoice(private::InFlightValueChoiceStage {
                candidates: candidates
                    .iter()
                    .copied()
                    .map(super::super::decision_value::encode)
                    .collect(),
            })
        }
        InFlightStage::CoinFlipDecision {
            target,
            controller,
            stake,
        } => Stage::ValueChoice(private::InFlightValueChoiceStage {
            candidates: encode_coin_flip_stage(*target, *controller, *stake),
        }),
        InFlightStage::ObjectChoice { candidates, chosen } => {
            Stage::ObjectChoice(private::InFlightObjectChoiceStage {
                candidates: candidates.iter().copied().map(encode_object_id).collect(),
                chosen: chosen.iter().copied().map(encode_object_id).collect(),
            })
        }
        InFlightStage::PlayerChoice {
            candidates,
            purpose,
        } => Stage::PlayerChoice(private::InFlightPlayerChoiceStage {
            candidates: candidates.iter().copied().map(encode_player).collect(),
            continuation: match purpose {
                PlayerChoicePurpose::Clash => Some(
                    private::in_flight_player_choice_stage::Continuation::Clash(true),
                ),
                PlayerChoicePurpose::Gift(choices) => Some(
                    private::in_flight_player_choice_stage::Continuation::GiftChoices(
                        super::super::object::encode_choices_for_execution(choices),
                    ),
                ),
                PlayerChoicePurpose::ResolutionOpponent => None,
                PlayerChoicePurpose::ModeChooser(choices) => Some(
                    private::in_flight_player_choice_stage::Continuation::ModeChooserChoices(
                        super::super::object::encode_choices_for_execution(choices),
                    ),
                ),
                PlayerChoicePurpose::CostRecipient(choices) => Some(
                    private::in_flight_player_choice_stage::Continuation::CostRecipientChoices(
                        super::super::object::encode_choices_for_execution(choices),
                    ),
                ),
                PlayerChoicePurpose::TargetChooser(choices) => Some(
                    private::in_flight_player_choice_stage::Continuation::TargetChoices(
                        super::super::object::encode_choices_for_execution(choices),
                    ),
                ),
                PlayerChoicePurpose::ResolutionNumber(choices) => Some(
                    private::in_flight_player_choice_stage::Continuation::ResolutionNumberChoices(
                        super::super::object::encode_choices_for_execution(choices),
                    ),
                ),
            },
        }),
        InFlightStage::TapStateChoice {
            target,
            optional_untap,
        } => Stage::TapState(encode_tap_state_stage(*target, optional_untap.as_ref())),
        InFlightStage::TextWordChoice { target, domain } => {
            Stage::TextWord(text_word::encode_stage(*target, *domain))
        }
        InFlightStage::ManaAbilityChoice { lands } => {
            Stage::ManaAbility(private::InFlightManaAbilityStage {
                lands: lands.iter().copied().map(encode_object_id).collect(),
            })
        }
        InFlightStage::DamageOrder {
            proposal,
            choices,
            affected,
            options,
        } => Stage::DamageOrder(private::InFlightDamageOrderStage {
            proposal: Some(super::super::event::encode_damage_event(proposal)),
            choices: choices
                .iter()
                .copied()
                .map(encode_damage_interception)
                .collect(),
            affected: Some(encode_damage_affected(*affected)),
            options: options
                .iter()
                .copied()
                .map(encode_damage_interception_option)
                .collect(),
        }),
        InFlightStage::ReplacementChoice { proposal, options } => {
            Stage::ReplacementChoice(private::InFlightReplacementChoiceStage {
                proposal: Some(encode_replacement_proposal(proposal)),
                options: options
                    .iter()
                    .copied()
                    .map(encode_replacement_option)
                    .collect(),
            })
        }
        InFlightStage::ObjectGroupChoice {
            source,
            kind,
            minimum,
            maximum,
            ordered,
            candidates,
        } => Stage::ObjectGroupChoice(private::InFlightObjectGroupChoiceStage {
            source: source.map(encode_object_id),
            kind: encode_object_group_choice_kind(*kind),
            minimum: *minimum,
            maximum: *maximum,
            ordered: *ordered,
            candidates: candidates.iter().copied().map(encode_object_id).collect(),
        }),
        InFlightStage::VentureChoice { options } => {
            Stage::VentureChoice(private::InFlightVentureStage {
                options: options
                    .iter()
                    .copied()
                    .map(super::venture::encode_option)
                    .collect(),
            })
        }
        InFlightStage::ProliferateChoice { objects, players } => {
            Stage::ProliferateChoice(private::InFlightProliferateChoiceStage {
                objects: objects.iter().copied().map(encode_object_id).collect(),
                players: players.iter().copied().map(encode_player).collect(),
            })
        }
        InFlightStage::ComponentChoice {
            source,
            candidates,
            chosen,
        } => Stage::ComponentChoice(private::InFlightComponentChoiceStage {
            source: source.map(encode_object_id),
            candidates: candidates
                .iter()
                .copied()
                .map(encode_component_id)
                .collect(),
            chosen: chosen.map(encode_component_id),
        }),
        InFlightStage::DiscardPlacementChoice { source, cards } => {
            Stage::DiscardPlacementChoice(private::InFlightDiscardPlacementChoiceStage {
                source: source.map(encode_object_id),
                cards: cards.iter().copied().map(encode_object_id).collect(),
            })
        }
        InFlightStage::Payment(choices) => Stage::Payment(private::InFlightPaymentStage {
            choices: Some(super::super::object::encode_choices_for_execution(choices)),
        }),
    }
}

fn encode_rule_replacement_selection(
    value: &RuleReplacementSelection,
) -> private::InFlightReplacementSelection {
    let RuleReplacementSelection {
        proposal,
        selected,
        applied_program,
    } = value;
    private::InFlightReplacementSelection {
        proposal: Some(encode_replacement_proposal(proposal)),
        selected: selected.map(encode_replacement_option),
        applied_program: applied_program.map(vizier_content_magic::ProgramId::index),
    }
}

fn encode_object_group_selection(
    value: &ObjectGroupSelection,
) -> private::InFlightObjectGroupSelection {
    let ObjectGroupSelection { choice, objects } = value;
    let ObjectGroupChoiceSpec {
        source,
        kind,
        minimum,
        maximum,
        ordered,
        candidates,
    } = choice;
    private::InFlightObjectGroupSelection {
        choice: Some(private::InFlightObjectGroupChoiceStage {
            source: source.map(encode_object_id),
            kind: encode_object_group_choice_kind(*kind),
            minimum: *minimum,
            maximum: *maximum,
            ordered: *ordered,
            candidates: candidates.iter().copied().map(encode_object_id).collect(),
        }),
        objects: objects.iter().copied().map(encode_object_id).collect(),
    }
}

fn encode_discard_placement_selection(
    value: &DiscardPlacementSelection,
) -> private::InFlightDiscardPlacementSelection {
    let DiscardPlacementSelection {
        source,
        cards,
        library_top,
    } = value;
    private::InFlightDiscardPlacementSelection {
        source: source.map(encode_object_id),
        cards: cards.iter().copied().map(encode_object_id).collect(),
        library_top: library_top.iter().copied().map(encode_object_id).collect(),
    }
}

pub(crate) fn encode_random_discard_witness(
    value: &RandomDiscardWitness,
) -> private::InFlightRandomDiscardWitness {
    private::InFlightRandomDiscardWitness {
        player: Some(encode_player(value.player)),
        count: value.count,
        cause: match value.cause {
            crate::state::DiscardCause::Effect => wire::DiscardCause::Effect as i32,
            crate::state::DiscardCause::Cost => wire::DiscardCause::Cost as i32,
            crate::state::DiscardCause::Cycling => wire::DiscardCause::Cycling as i32,
            crate::state::DiscardCause::TurnBased => wire::DiscardCause::TurnBased as i32,
        },
        event: Some(crate::wire::event::encode_region_random_selection(
            &value.event,
        )),
    }
}

fn encode_replacement_proposal(
    value: &RuleReplacementProposal,
) -> private::InFlightReplacementProposal {
    use private::in_flight_replacement_proposal::Kind;
    private::InFlightReplacementProposal {
        kind: Some(match value {
            RuleReplacementProposal::Destruction {
                target,
                player,
                prior_objects,
            } => Kind::Destruction(private::InFlightDestructionProtectionProposal {
                target: Some(encode_object_id(*target)),
                player: Some(encode_player(*player)),
                prior_objects: prior_objects
                    .iter()
                    .copied()
                    .map(encode_object_id)
                    .collect(),
            }),
            RuleReplacementProposal::DeathZoneMove {
                target,
                player,
                prior_objects,
            } => Kind::DeathZoneMove(private::InFlightDeathZoneMoveReplacementProposal {
                target: Some(encode_object_id(*target)),
                player: Some(encode_player(*player)),
                prior_objects: prior_objects
                    .iter()
                    .copied()
                    .map(encode_object_id)
                    .collect(),
            }),
            RuleReplacementProposal::LifeGain {
                player,
                amount,
                occurrence,
            } => Kind::LifeGain(private::InFlightLifeGainReplacementProposal {
                player: Some(encode_player(*player)),
                amount: *amount,
                occurrence: *occurrence,
            }),
            RuleReplacementProposal::TokenCreation {
                player,
                occurrence,
                input,
                groups,
            } => Kind::TokenCreation(private::InFlightTokenCreationProposal {
                player: Some(encode_player(*player)),
                occurrence: *occurrence,
                input: input.map(encode_object_id),
                groups: groups
                    .iter()
                    .map(|(group, target)| private::TokenCreationGroup {
                        group: *group,
                        target: target.map(encode_object_id),
                    })
                    .collect(),
            }),
            RuleReplacementProposal::CountedEvent { player, occurrence } => {
                Kind::CountedEvent(private::InFlightCountedReplacementProposal {
                    player: Some(encode_player(*player)),
                    occurrence: *occurrence,
                })
            }
            RuleReplacementProposal::Draw { player, occurrence } => {
                Kind::Draw(private::InFlightDrawReplacementProposal {
                    player: Some(encode_player(*player)),
                    occurrence: *occurrence,
                })
            }
            RuleReplacementProposal::Turn {
                player,
                extra_turn,
                occurrence,
                source,
            } => Kind::Turn(private::InFlightTurnReplacementProposal {
                player: Some(encode_player(*player)),
                extra_turn: *extra_turn,
                occurrence: *occurrence,
                source: source.as_ref().map(encode_reference),
            }),
        }),
    }
}

fn decode_replacement_proposal(
    value: private::InFlightReplacementProposal,
) -> Result<RuleReplacementProposal, WireError> {
    use private::in_flight_replacement_proposal::Kind;
    match required(value.kind, "in_flight.replacement.proposal.kind")? {
        Kind::Destruction(value) => {
            if value.prior_objects.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES {
                return Err(WireError::new(
                    WireErrorKind::OutOfRange,
                    "in_flight.replacement.destruction.prior",
                ));
            }
            Ok(RuleReplacementProposal::Destruction {
                target: decode_object_id(required(
                    value.target,
                    "in_flight.replacement.destruction.target",
                )?)?,
                player: decode_player(required(
                    value.player,
                    "in_flight.replacement.destruction.player",
                )?),
                prior_objects: value
                    .prior_objects
                    .into_iter()
                    .map(decode_object_id)
                    .collect::<Result<_, _>>()?,
            })
        }
        Kind::DeathZoneMove(value) => {
            if value.prior_objects.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES {
                return Err(WireError::new(
                    WireErrorKind::OutOfRange,
                    "in_flight.replacement.death.prior",
                ));
            }
            Ok(RuleReplacementProposal::DeathZoneMove {
                target: decode_object_id(required(
                    value.target,
                    "in_flight.replacement.death.target",
                )?)?,
                player: decode_player(required(
                    value.player,
                    "in_flight.replacement.death.player",
                )?),
                prior_objects: value
                    .prior_objects
                    .into_iter()
                    .map(decode_object_id)
                    .collect::<Result<_, _>>()?,
            })
        }
        Kind::LifeGain(value) => Ok(RuleReplacementProposal::LifeGain {
            player: decode_player(required(
                value.player,
                "in_flight.replacement.life_gain.player",
            )?),
            amount: value.amount,
            occurrence: value.occurrence,
        }),
        Kind::TokenCreation(value) => {
            if value.groups.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES
                || (value.input.is_some() && !value.groups.is_empty())
            {
                return Err(WireError::new(
                    WireErrorKind::OutOfRange,
                    "in_flight.replacement.token_creation.groups",
                ));
            }
            let mut groups = Vec::new();
            for group in value.groups {
                if groups.iter().any(|(id, _)| *id == group.group) {
                    return Err(WireError::new(
                        WireErrorKind::OutOfRange,
                        "in_flight.replacement.token_creation.group",
                    ));
                }
                groups.push((group.group, group.target.map(decode_object_id).transpose()?));
            }
            Ok(RuleReplacementProposal::TokenCreation {
                player: decode_player(required(
                    value.player,
                    "in_flight.replacement.token_creation.player",
                )?),
                occurrence: value.occurrence,
                input: value.input.map(decode_object_id).transpose()?,
                groups,
            })
        }
        Kind::CountedEvent(value) => Ok(RuleReplacementProposal::CountedEvent {
            player: decode_player(required(
                value.player,
                "in_flight.replacement.counted_event.player",
            )?),
            occurrence: value.occurrence,
        }),
        Kind::Draw(value) => Ok(RuleReplacementProposal::Draw {
            player: decode_player(required(value.player, "in_flight.replacement.draw.player")?),
            occurrence: value.occurrence,
        }),
        Kind::Turn(value) => Ok(RuleReplacementProposal::Turn {
            player: decode_player(required(value.player, "in_flight.replacement.turn.player")?),
            extra_turn: value.extra_turn,
            occurrence: value.occurrence,
            source: value.source.map(decode_reference).transpose()?,
        }),
    }
}

pub(super) fn encode_replacement_option(
    option: crate::PendingReplacementOption,
) -> private::PendingReplacementOption {
    let crate::PendingReplacementOption {
        id,
        kind,
        source,
        effect,
    } = option;
    private::PendingReplacementOption {
        option_id: id,
        kind: encode_replacement_choice_kind(kind),
        source: source.map(encode_object_id),
        effect: effect.map(encode_entity),
    }
}

pub(super) fn decode_replacement_option(
    option: private::PendingReplacementOption,
) -> Result<crate::PendingReplacementOption, WireError> {
    let kind = decode_replacement_choice_kind(option.kind, "in_flight.replacement.kind")?;
    if !kind.admits_effect(option.effect.is_some()) {
        return Err(WireError::new(
            WireErrorKind::InvalidDecision,
            "in_flight.replacement.effect",
        ));
    }
    Ok(crate::PendingReplacementOption {
        id: option.option_id,
        kind,
        source: option.source.map(decode_object_id).transpose()?,
        effect: option.effect.map(decode_entity).transpose()?,
    })
}

fn decode_player_choice_stage(
    value: private::InFlightPlayerChoiceStage,
) -> Result<InFlightStage, WireError> {
    use private::in_flight_player_choice_stage::Continuation;
    Ok(InFlightStage::PlayerChoice {
        candidates: value.candidates.into_iter().map(decode_player).collect(),
        purpose: match value.continuation {
            Some(Continuation::Clash(true)) => PlayerChoicePurpose::Clash,
            Some(Continuation::Clash(false)) => {
                return Err(WireError::new(
                    WireErrorKind::InvalidInFlight,
                    "in_flight.clash",
                ));
            }
            Some(Continuation::GiftChoices(choices)) => PlayerChoicePurpose::Gift(
                super::super::object::decode_choices_for_execution(choices)?,
            ),
            None => PlayerChoicePurpose::ResolutionOpponent,
            Some(Continuation::ModeChooserChoices(choices)) => PlayerChoicePurpose::ModeChooser(
                super::super::object::decode_choices_for_execution(choices)?,
            ),
            Some(Continuation::CostRecipientChoices(choices)) => {
                PlayerChoicePurpose::CostRecipient(
                    super::super::object::decode_choices_for_execution(choices)?,
                )
            }
            Some(Continuation::TargetChoices(choices)) => PlayerChoicePurpose::TargetChooser(
                super::super::object::decode_choices_for_execution(choices)?,
            ),
            Some(Continuation::ResolutionNumberChoices(choices)) => {
                PlayerChoicePurpose::ResolutionNumber(
                    super::super::object::decode_choices_for_execution(choices)?,
                )
            }
        },
    })
}

fn encode_tap_state_stage(
    target: ObjectId,
    optional_untap: Option<&OptionalUntapProgress>,
) -> private::InFlightTapStateStage {
    let (constrained_choices, remaining, kept_tapped): (&[ObjectId], &[ObjectId], &[ObjectId]) =
        match optional_untap {
            Some(OptionalUntapProgress {
                constrained_choices,
                remaining,
                kept_tapped,
            }) => (constrained_choices, remaining, kept_tapped),
            None => (&[], &[], &[]),
        };
    private::InFlightTapStateStage {
        target: Some(encode_object_id(target)),
        constrained_choices: constrained_choices
            .iter()
            .copied()
            .map(encode_object_id)
            .collect(),
        remaining: remaining.iter().copied().map(encode_object_id).collect(),
        kept_tapped: kept_tapped.iter().copied().map(encode_object_id).collect(),
        optional_untap: optional_untap.is_some(),
    }
}

fn decode_tap_state_stage(
    value: private::InFlightTapStateStage,
) -> Result<InFlightStage, WireError> {
    let optional_untap = value
        .optional_untap
        .then(|| {
            Ok(OptionalUntapProgress {
                constrained_choices: value
                    .constrained_choices
                    .into_iter()
                    .map(decode_object_id)
                    .collect::<Result<_, _>>()?,
                remaining: value
                    .remaining
                    .into_iter()
                    .map(decode_object_id)
                    .collect::<Result<_, _>>()?,
                kept_tapped: value
                    .kept_tapped
                    .into_iter()
                    .map(decode_object_id)
                    .collect::<Result<_, _>>()?,
            })
        })
        .transpose()?;
    Ok(InFlightStage::TapStateChoice {
        target: decode_object_id(required(value.target, "in_flight.tap_state.target")?)?,
        optional_untap,
    })
}

fn decode_component_choice_stage(
    value: private::InFlightComponentChoiceStage,
) -> Result<InFlightStage, WireError> {
    Ok(InFlightStage::ComponentChoice {
        source: value.source.map(decode_object_id).transpose()?,
        candidates: value
            .candidates
            .into_iter()
            .map(|candidate| decode_component_id(Some(candidate), "in_flight.component.candidate"))
            .collect::<Result<_, _>>()?,
        chosen: value
            .chosen
            .map(|chosen| decode_component_id(Some(chosen), "in_flight.component.chosen"))
            .transpose()?,
    })
}

pub(super) fn decode_in_flight(
    value: private::InFlightAction,
    match_id: MatchId,
) -> Result<InFlightAction, WireError> {
    bounded(
        value.rule_replacement_selections.len(),
        "in_flight.rule_replacement_selections",
    )?;
    bounded(
        value.random_discard_witnesses.len(),
        "in_flight.random_discard_witnesses",
    )?;
    let meta = decode_command_meta(
        required(value.meta, "in_flight.meta")?,
        match_id,
        decode_command_origin(required(value.origin, "in_flight.origin")?)?,
    )?;
    let stage = decode_in_flight_stage(required(value.stage, "in_flight.stage")?)?;
    let subject = decode_in_flight_subject(required(value.subject, "in_flight.subject")?)?;
    let (activated_mana_abilities, source_mana_rewards) =
        super::activation::decode_payment_sources(value.activated_mana_abilities)?;
    Ok(InFlightAction {
        boundary_damage: value
            .boundary_damage
            .map(|value| super::boundary_damage::decode(value, match_id).map(Box::new))
            .transpose()?,
        evaluation: value
            .evaluation
            .map(crate::wire::evaluation::decode_bound)
            .transpose()?,
        meta,
        address: crate::wire::topology::decode_flow_address(required(
            value.address,
            "in_flight.address",
        )?)?,
        decision_player: decode_player(required(
            value.decision_player,
            "in_flight.decision_player",
        )?),
        subject,
        cast_face: value
            .cast_face
            .map(|face| super::super::decode_face_id(Some(face), "in_flight.cast_face"))
            .transpose()?,
        cast_choices: value
            .cast_choices
            .map(super::super::object::decode_choices_for_execution)
            .transpose()?
            .unwrap_or_default(),
        stage,
        activated_mana_abilities,
        source_mana_rewards,
        activated_special_mana: value
            .activated_special_mana
            .into_iter()
            .map(decode_entity)
            .collect::<Result<_, _>>()?,
        spent_floating: value.spent_floating,
        assist: value.assist.map(super::assist::decode).transpose()?,
        mana_ability: super::triggered_mana::decode_pending(
            value.paid_mana_ability,
            value.paid_mana_triggers,
            value.next_mana_trigger,
            value.mana_trigger_payment_resume,
        )?,
        object_group_selections: value
            .object_group_selections
            .into_iter()
            .map(decode_object_group_selection)
            .collect::<Result<_, _>>()?,
        batch_optional_payment_answers: batch_optional_payments::decode(
            value.batch_optional_payment_answers,
        )?,
        discard_placement_selections: value
            .discard_placement_selections
            .into_iter()
            .map(decode_discard_placement_selection)
            .collect::<Result<_, _>>()?,
        random_discard_witnesses: value
            .random_discard_witnesses
            .into_iter()
            .map(|witness| decode_random_discard_witness(witness, match_id))
            .collect::<Result<_, _>>()?,
        rule_replacement_selections: value
            .rule_replacement_selections
            .into_iter()
            .map(|selection| {
                let selection = RuleReplacementSelection {
                    proposal: decode_replacement_proposal(required(
                        selection.proposal,
                        "in_flight.rule_replacement_selections.proposal",
                    )?)?,
                    selected: selection
                        .selected
                        .map(decode_replacement_option)
                        .transpose()?,
                    applied_program: selection
                        .applied_program
                        .map(vizier_content_magic::ProgramId::from_index),
                };
                if !selection.is_valid() {
                    return Err(WireError::new(
                        super::WireErrorKind::InvalidInFlight,
                        "in_flight.rule_replacement_selections",
                    ));
                }
                Ok(selection)
            })
            .collect::<Result<_, WireError>>()?,
        decision: DecisionId(required(value.decision, "in_flight.decision")?.value),
        decision_revision: StateRevision(
            required(value.decision_revision, "in_flight.decision_revision")?.value,
        ),
        base_event: vizier_core::EventSeq(
            required(value.base_event, "in_flight.base_event")?.value,
        ),
        base_transaction: decode_transaction_id(
            value.base_transaction,
            "in_flight.base_transaction",
        )?,
        base_event_chain_hash: decode_hash(
            required(
                value.base_event_chain_hash,
                "in_flight.base_event_chain_hash",
            )?,
            "in_flight.base_event_chain_hash",
        )?,
        base_state_hash: decode_hash(
            required(value.base_state_hash, "in_flight.base_state_hash")?,
            "in_flight.base_state_hash",
        )?,
        rng_checkpoint: decode_rng(
            required(value.rng_checkpoint, "in_flight.rng_checkpoint")?,
            match_id,
        )?,
        resume_hash: decode_hash(
            required(value.resume_hash, "in_flight.resume_hash")?,
            "in_flight.resume_hash",
        )?,
    })
}

fn decode_object_group_selection(
    value: private::InFlightObjectGroupSelection,
) -> Result<ObjectGroupSelection, WireError> {
    let choice = required(value.choice, "in_flight.object_group_selection.choice")?;
    Ok(ObjectGroupSelection {
        choice: ObjectGroupChoiceSpec {
            source: choice.source.map(decode_object_id).transpose()?,
            kind: decode_object_group_choice_kind(
                choice.kind,
                "in_flight.object_group_selection.kind",
            )?,
            minimum: choice.minimum,
            maximum: choice.maximum,
            ordered: choice.ordered,
            candidates: choice
                .candidates
                .into_iter()
                .map(decode_object_id)
                .collect::<Result<_, _>>()?,
        },
        objects: value
            .objects
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
    })
}

fn decode_discard_placement_selection(
    value: private::InFlightDiscardPlacementSelection,
) -> Result<DiscardPlacementSelection, WireError> {
    Ok(DiscardPlacementSelection {
        source: value.source.map(decode_object_id).transpose()?,
        cards: value
            .cards
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        library_top: value
            .library_top
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
    })
}

pub(crate) fn decode_random_discard_witness(
    value: private::InFlightRandomDiscardWitness,
    match_id: MatchId,
) -> Result<RandomDiscardWitness, WireError> {
    let cause = match wire::DiscardCause::try_from(value.cause).ok() {
        Some(wire::DiscardCause::Effect) => crate::state::DiscardCause::Effect,
        Some(wire::DiscardCause::Cost) => crate::state::DiscardCause::Cost,
        Some(wire::DiscardCause::Cycling) => crate::state::DiscardCause::Cycling,
        Some(wire::DiscardCause::TurnBased) => crate::state::DiscardCause::TurnBased,
        Some(wire::DiscardCause::Unspecified) | None => {
            return Err(WireError::new(
                WireErrorKind::InvalidEnum,
                "in_flight.random_discard_witness.cause",
            ));
        }
    };
    Ok(RandomDiscardWitness {
        player: decode_player(required(
            value.player,
            "in_flight.random_discard_witness.player",
        )?),
        count: value.count,
        cause,
        event: crate::wire::event::decode_region_random_selection(
            required(value.event, "in_flight.random_discard_witness.event")?,
            match_id,
        )?,
    })
}

fn decode_in_flight_subject(
    value: private::in_flight_action::Subject,
) -> Result<InFlightSubject, WireError> {
    use private::in_flight_action::Subject;
    Ok(match value {
        Subject::Cast(object) => InFlightSubject::Cast(decode_object_id(object)?),
        Subject::PlayLand(object) => InFlightSubject::PlayLand(decode_object_id(object)?),
        Subject::CastBack(object) => InFlightSubject::CastBack(decode_object_id(object)?),
        Subject::ActivatedAbility(activation) => {
            InFlightSubject::ActivatedAbility(decode_ability_activation(activation)?)
        }
        Subject::ResolutionAbility(object) => {
            InFlightSubject::ResolutionAbility(decode_object_id(object)?)
        }
        Subject::ResolutionSpell(object) => {
            InFlightSubject::ResolutionSpell(decode_object_id(object)?)
        }
        Subject::ReturnEntry(object) => InFlightSubject::ReturnEntry(decode_object_id(object)?),
        Subject::SpecialAction(effect) => InFlightSubject::SpecialAction(decode_entity(effect)?),
        Subject::TurnUntap(source) => InFlightSubject::TurnUntap(decode_object_id(source)?),
        Subject::CombatDamage(_) => InFlightSubject::CombatDamage,
        Subject::CombatDamageAssignment(_) => InFlightSubject::CombatDamageAssignment,
        Subject::TurnBoundary(_) => InFlightSubject::TurnBoundary,
        Subject::TriggerPlacement(value) => {
            InFlightSubject::TriggerPlacement(crate::wire::topology::decode_flow_address(
                required(value.address, "trigger_placement.address")?,
            )?)
        }
        Subject::OpeningHand(_) => InFlightSubject::OpeningHand,
        Subject::CombatDeclaration(_) => InFlightSubject::CombatDeclaration,
    })
}

pub(super) fn encode_command_meta(value: crate::MagicCommandMeta) -> core::CommandMeta {
    // Every enclosing private record encodes the origin as its own sibling field.
    let crate::MagicCommandMeta {
        match_id,
        command_id,
        actor,
        player,
        base_revision,
        origin: _,
    } = value;
    core::CommandMeta {
        match_id: Some(core::MatchId {
            value: match_id.0.to_vec(),
        }),
        command_id: Some(core::ClientCommandId {
            value: command_id.0,
        }),
        actor: Some(core::ActorId { value: actor.0 }),
        player: Some(encode_player(player)),
        base_revision: Some(core::StateRevision {
            value: base_revision.0,
        }),
    }
}

pub(super) fn decode_command_meta(
    value: core::CommandMeta,
    expected_match: MatchId,
    origin: crate::CommandOrigin,
) -> Result<crate::MagicCommandMeta, WireError> {
    let match_id = decode_match_id(required(value.match_id, "command_meta.match_id")?)?;
    if match_id != expected_match {
        return Err(WireError::new(
            super::WireErrorKind::MatchMismatch,
            "command_meta.match_id",
        ));
    }
    let player = decode_player(required(value.player, "command_meta.player")?);
    let actor = ActorId(required(value.actor, "command_meta.actor")?.value);
    if actor.0 == 0 {
        return Err(WireError::new(
            super::WireErrorKind::InvalidActor,
            "command_meta.actor",
        ));
    }
    Ok(crate::MagicCommandMeta {
        match_id,
        command_id: ClientCommandId(required(value.command_id, "command_meta.command_id")?.value),
        actor,
        player,
        base_revision: StateRevision(
            required(value.base_revision, "command_meta.base_revision")?.value,
        ),
        origin,
    })
}

fn encode_in_flight_subject(subject: InFlightSubject) -> private::in_flight_action::Subject {
    use private::in_flight_action::Subject;
    match subject {
        InFlightSubject::Cast(object) => Subject::Cast(encode_object_id(object)),
        InFlightSubject::PlayLand(object) => Subject::PlayLand(encode_object_id(object)),
        InFlightSubject::CastBack(object) => Subject::CastBack(encode_object_id(object)),
        InFlightSubject::ActivatedAbility(activation) => {
            Subject::ActivatedAbility(encode_ability_activation(activation))
        }
        InFlightSubject::ResolutionAbility(object) => {
            Subject::ResolutionAbility(encode_object_id(object))
        }
        InFlightSubject::ResolutionSpell(object) => {
            Subject::ResolutionSpell(encode_object_id(object))
        }
        InFlightSubject::ReturnEntry(object) => Subject::ReturnEntry(encode_object_id(object)),
        InFlightSubject::SpecialAction(effect) => Subject::SpecialAction(encode_entity(effect)),
        InFlightSubject::TurnUntap(source) => Subject::TurnUntap(encode_object_id(source)),
        InFlightSubject::CombatDamage => {
            Subject::CombatDamage(private::InFlightCombatDamageSubject {})
        }
        InFlightSubject::CombatDamageAssignment => {
            Subject::CombatDamageAssignment(private::InFlightCombatDamageAssignmentSubject {})
        }
        InFlightSubject::TriggerPlacement(address) => {
            Subject::TriggerPlacement(private::InFlightTriggerPlacementSubject {
                address: Some(crate::wire::topology::encode_flow_address(&address)),
            })
        }
        InFlightSubject::TurnBoundary => {
            Subject::TurnBoundary(private::InFlightTurnBoundarySubject {})
        }
        InFlightSubject::OpeningHand => {
            Subject::OpeningHand(private::InFlightOpeningHandSubject {})
        }
        InFlightSubject::CombatDeclaration => {
            Subject::CombatDeclaration(private::InFlightCombatDeclarationSubject {})
        }
    }
}

fn decode_in_flight_stage(
    stage: private::in_flight_action::Stage,
) -> Result<InFlightStage, WireError> {
    use private::in_flight_action::Stage;
    Ok(match stage {
        Stage::EntryValues(value) => decode_entry_values(value)?,
        Stage::Modes(value) => InFlightStage::Modes {
            gift: super::super::object::decode_choices_for_execution(required(
                value.choices,
                "in_flight.modes.choices",
            )?)?
            .gift,
            minimum: value.minimum,
            maximum: value.maximum,
            modes: value
                .modes
                .into_iter()
                .map(vizier_magic::state::ModeId)
                .collect(),
        },
        Stage::Variables(value) => InFlightStage::Variables {
            variables: value
                .variables
                .into_iter()
                .map(decode_variable_range)
                .collect::<Result<_, _>>()?,
            choices: super::super::object::decode_choices_for_execution(required(
                value.choices,
                "in_flight.variables.choices",
            )?)?,
        },
        Stage::Targets(value) => InFlightStage::Targets {
            groups: value
                .groups
                .into_iter()
                .map(decode_pending_group)
                .collect::<Result<_, _>>()?,
            choices: super::super::object::decode_choices_for_execution(required(
                value.choices,
                "in_flight.targets.choices",
            )?)?,
        },
        Stage::Payment(value) => {
            InFlightStage::Payment(super::super::object::decode_choices_for_execution(
                required(value.choices, "in_flight.payment.choices")?,
            )?)
        }
        Stage::ValueChoice(value) => {
            if let Some(stage) = decode_coin_flip_stage(&value.candidates)? {
                stage
            } else {
                InFlightStage::ValueChoice {
                    candidates: value
                        .candidates
                        .into_iter()
                        .map(super::super::decision_value::decode)
                        .collect::<Result<_, _>>()?,
                }
            }
        }
        Stage::ObjectChoice(value) => InFlightStage::ObjectChoice {
            candidates: value
                .candidates
                .into_iter()
                .map(decode_object_id)
                .collect::<Result<_, _>>()?,
            chosen: value
                .chosen
                .into_iter()
                .map(decode_object_id)
                .collect::<Result<_, _>>()?,
        },
        Stage::PlayerChoice(value) => decode_player_choice_stage(value)?,
        Stage::TapState(value) => decode_tap_state_stage(value)?,
        Stage::TextWord(value) => text_word::decode_stage(value)?,
        Stage::ManaAbility(value) => InFlightStage::ManaAbilityChoice {
            lands: value
                .lands
                .into_iter()
                .map(decode_object_id)
                .collect::<Result<_, _>>()?,
        },
        Stage::DamageOrder(value) => InFlightStage::DamageOrder {
            proposal: super::super::event::decode_damage_event(required(
                value.proposal,
                "in_flight.damage_order.proposal",
            )?)?,
            choices: value
                .choices
                .into_iter()
                .map(decode_damage_interception)
                .collect::<Result<_, _>>()?,
            affected: decode_damage_affected(required(
                value.affected,
                "in_flight.damage_order.affected",
            )?)?,
            options: value
                .options
                .into_iter()
                .map(decode_damage_interception_option)
                .collect::<Result<_, _>>()?,
        },
        Stage::ReplacementChoice(value) => InFlightStage::ReplacementChoice {
            proposal: decode_replacement_proposal(required(
                value.proposal,
                "in_flight.replacement.proposal",
            )?)?,
            options: value
                .options
                .into_iter()
                .map(decode_replacement_option)
                .collect::<Result<_, WireError>>()?,
        },
        Stage::ObjectGroupChoice(value) => InFlightStage::ObjectGroupChoice {
            source: value.source.map(decode_object_id).transpose()?,
            kind: decode_object_group_choice_kind(value.kind, "in_flight.object_group.kind")?,
            minimum: value.minimum,
            maximum: value.maximum,
            ordered: value.ordered,
            candidates: value
                .candidates
                .into_iter()
                .map(decode_object_id)
                .collect::<Result<_, _>>()?,
        },
        Stage::VentureChoice(value) => InFlightStage::VentureChoice {
            options: super::venture::decode_options(value.options)?,
        },
        Stage::ProliferateChoice(value) => InFlightStage::ProliferateChoice {
            objects: value
                .objects
                .into_iter()
                .map(decode_object_id)
                .collect::<Result<_, _>>()?,
            players: value.players.into_iter().map(decode_player).collect(),
        },
        Stage::TriggerOrder(value) => {
            crate::wire::bounded(value.candidates.len(), "trigger_order.candidates")?;
            InFlightStage::TriggerOrder {
                candidates: value
                    .candidates
                    .into_iter()
                    .map(|id| crate::wire::decode_trigger_id(Some(id), "trigger_order.candidate"))
                    .collect::<Result<_, _>>()?,
            }
        }
        Stage::ComponentChoice(value) => decode_component_choice_stage(value)?,
        Stage::DiscardPlacementChoice(value) => InFlightStage::DiscardPlacementChoice {
            source: value.source.map(decode_object_id).transpose()?,
            cards: value
                .cards
                .into_iter()
                .map(decode_object_id)
                .collect::<Result<_, _>>()?,
        },
    })
}

fn encode_coin_flip_stage(
    target: vizier_core::PlayerId,
    controller: vizier_core::PlayerId,
    stake: i64,
) -> Vec<wire::DecisionValue> {
    let bytes = stake.to_be_bytes();
    [
        COIN_FLIP_STAGE_MARKER,
        target.0,
        controller.0,
        u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
    ]
    .into_iter()
    .map(|value| wire::DecisionValue {
        kind: Some(wire::decision_value::Kind::CardName(wire::CardNameId {
            value,
        })),
    })
    .collect()
}

fn decode_coin_flip_stage(
    candidates: &[wire::DecisionValue],
) -> Result<Option<InFlightStage>, WireError> {
    if candidates.first().copied().and_then(card_name_value) != Some(COIN_FLIP_STAGE_MARKER) {
        return Ok(None);
    }
    if candidates.len() != 5 {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "in_flight.coin_flip_stage",
        ));
    }
    let values = candidates
        .iter()
        .copied()
        .map(card_name_value)
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| WireError::new(WireErrorKind::InvalidEnum, "in_flight.coin_flip_stage"))?;
    let high = values[3].to_be_bytes();
    let low = values[4].to_be_bytes();
    let stake = i64::from_be_bytes([
        high[0], high[1], high[2], high[3], low[0], low[1], low[2], low[3],
    ]);
    Ok(Some(InFlightStage::CoinFlipDecision {
        target: vizier_core::PlayerId(values[1]),
        controller: vizier_core::PlayerId(values[2]),
        stake,
    }))
}

fn card_name_value(value: wire::DecisionValue) -> Option<u32> {
    match value.kind.as_ref()? {
        wire::decision_value::Kind::CardName(value) => Some(value.value),
        wire::decision_value::Kind::VoteOption(_)
        | wire::decision_value::Kind::Color(_)
        | wire::decision_value::Kind::CreatureType(_)
        | wire::decision_value::Kind::CounterKind(_)
        | wire::decision_value::Kind::LandType(_)
        | wire::decision_value::Kind::Player(_) => None,
    }
}

fn encode_entry_values(
    value: &vizier_magic::EntryValueProgress,
) -> private::InFlightEntryValuesStage {
    let vizier_magic::EntryValueProgress {
        chosen,
        copy,
        designations,
        copy_sources,
    } = value;
    private::InFlightEntryValuesStage {
        chosen: chosen
            .iter()
            .map(|value| private::EntryValueSelection {
                value: value.as_ref().map(crate::wire::domain_codec::encode_typed),
            })
            .collect(),
        copy: copy.as_ref().map(crate::wire::object::encode_copy_state),
        designations: designations
            .iter()
            .map(crate::wire::domain_codec::encode_designation)
            .collect(),
        copy_sources: copy_sources.iter().copied().map(encode_object_id).collect(),
    }
}

fn decode_entry_values(
    value: private::InFlightEntryValuesStage,
) -> Result<InFlightStage, WireError> {
    if value.chosen.len() >= 16
        || value.designations.len() > 16
        || value.copy_sources.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return Err(WireError::new(
            crate::wire::WireErrorKind::OutOfRange,
            "entry_values.prefix",
        ));
    }
    Ok(InFlightStage::EntryValues(Box::new(
        vizier_magic::EntryValueProgress {
            chosen: value
                .chosen
                .into_iter()
                .map(|value| {
                    value
                        .value
                        .map(crate::wire::domain_codec::decode_typed)
                        .transpose()
                })
                .collect::<Result<_, _>>()?,
            copy: value
                .copy
                .map(crate::wire::object::decode_copy_state)
                .transpose()?,
            designations: value
                .designations
                .into_iter()
                .map(crate::wire::domain_codec::decode_designation)
                .collect::<Result<_, _>>()?,
            copy_sources: value
                .copy_sources
                .into_iter()
                .map(decode_object_id)
                .collect::<Result<_, _>>()?,
        },
    )))
}
