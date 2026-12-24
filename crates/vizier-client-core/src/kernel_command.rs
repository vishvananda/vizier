use super::{
    ClientKernel, CombatDamageInput, ConnectionStatus, FIRST_POLICY_COMMAND_ID, KernelError,
    client_decision, client_envelope, core, decode_hex, encode_combat_damage, encode_target, mtg,
    protocol,
};

fn prospective_mana_pick(
    draft: crate::intent::ProspectiveManaInput,
) -> mtg::ProspectiveManaSourcePick {
    let triggered_mana = draft
        .triggered_mana
        .map(|accepted| mtg::ManaTriggeredSelections {
            accepted: accepted
                .into_iter()
                .map(|reward| mtg::ManaTriggeredSelection {
                    source: Some(core::ViewHandle {
                        value: reward.source,
                    }),
                    ability: Some(mtg::AbilityDefinitionId {
                        value: reward.ability,
                    }),
                    amount: reward.amount,
                    produced_kind: reward.produced_kind,
                })
                .collect(),
        });
    mtg::ProspectiveManaSourcePick {
        source_index: draft.source_index,
        activation: Some(mtg::ManaAbilityCommand {
            source: Some(core::ViewHandle {
                value: draft.source,
            }),
            ability_ordinal: draft.ability_ordinal,
            mana_kind: draft.mana_kind,
            mana_combination: draft.mana_combination,
            triggered_mana,
        }),
    }
}

impl ClientKernel {
    pub(super) fn claim_seat(
        &self,
        seat: i32,
        deck: protocol::local_seat_claim::Deck,
        hash: &str,
    ) -> Result<client_envelope::Payload, KernelError> {
        let negotiated_hash = self
            .negotiated
            .as_ref()
            .and_then(|session| session.content.cardpack_hash.as_ref())
            .ok_or(KernelError::MissingNegotiatedContent)?;
        if decode_hex(hash, 32)? != negotiated_hash.value {
            return Err(KernelError::CardpackMismatch);
        }
        Ok(client_envelope::Payload::LocalSeatClaim(
            protocol::LocalSeatClaim {
                seat,
                cardpack_hash: Some(negotiated_hash.clone()),
                deck: Some(deck),
            },
        ))
    }

    pub(super) fn take_action(
        &mut self,
        offer_id: u64,
        objects: Vec<u64>,
        player: Option<u32>,
        blocks: Vec<crate::intent::BlockInput>,
        bands: Vec<crate::intent::BandInput>,
        damage_assignments: Vec<CombatDamageInput>,
    ) -> Result<client_envelope::Payload, KernelError> {
        let offer = self
            .model
            .actions
            .iter()
            .find(|offer| offer.id == offer_id)
            .ok_or(KernelError::StaleOffer)?;
        if offer.expiry_revision != self.model.revision
            || self.model.priority.as_ref().map(|value| value.grant_id)
                != Some(offer.priority_grant_id)
        {
            return Err(KernelError::StaleOffer);
        }
        let command = mtg::MagicCommand {
            kind: Some(mtg::magic_command::Kind::TakeAction(
                mtg::TakeOfferedAction {
                    attacker_defenders: Vec::new(),
                    triggered_mana: None,
                    offer_id: Some(mtg::ActionOfferId { value: offer_id }),
                    objects: objects
                        .into_iter()
                        .map(|value| core::ViewHandle { value })
                        .collect(),
                    player: player.map(|value| core::PlayerId { value }),
                    blocks: blocks
                        .into_iter()
                        .map(|block| mtg::BlockAssignment {
                            blocker: Some(core::ViewHandle {
                                value: block.blocker,
                            }),
                            attacker: Some(core::ViewHandle {
                                value: block.attacker,
                            }),
                        })
                        .collect(),
                    damage_assignments: damage_assignments
                        .into_iter()
                        .map(encode_combat_damage)
                        .collect::<Result<_, _>>()?,
                    bands: bands
                        .into_iter()
                        .map(|band| mtg::AttackBand {
                            attackers: band
                                .attackers
                                .into_iter()
                                .map(|value| core::ViewHandle { value })
                                .collect(),
                        })
                        .collect(),
                },
            )),
        };
        self.command_payload(protocol::client_command::Game::Mtg(command))
    }

    pub(super) fn choose_targets(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        groups: Vec<crate::intent::TargetGroupInput>,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        let answer = mtg::TargetSelectionDecision {
            decision: Some(core::DecisionId { value: decision_id }),
            decision_revision,
            groups: groups
                .into_iter()
                .map(|group| mtg::TargetGroupSelection {
                    group_id: Some(mtg::TargetGroupId {
                        value: group.group_id,
                    }),
                    targets: group.targets.into_iter().map(encode_target).collect(),
                    divisions: group.divisions,
                })
                .collect(),
        };
        self.decision_payload(decision_id, client_decision::Answer::MtgTargets(answer))
    }

    pub(super) fn choose_variables(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        variables: Vec<crate::intent::VariableInput>,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        let answer = mtg::VariableSelectionDecision {
            decision: Some(core::DecisionId { value: decision_id }),
            decision_revision,
            variables: variables
                .into_iter()
                .map(|variable| mtg::VariableSelection {
                    variable: Some(mtg::VariableId {
                        value: variable.variable,
                    }),
                    value: variable.value,
                })
                .collect(),
        };
        self.decision_payload(decision_id, client_decision::Answer::MtgVariables(answer))
    }

    pub(super) fn choose_modes(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        modes: Vec<u32>,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        let answer = mtg::ModeSelectionDecision {
            decision: Some(core::DecisionId { value: decision_id }),
            decision_revision,
            modes,
        };
        self.decision_payload(decision_id, client_decision::Answer::MtgModes(answer))
    }

    pub(super) fn choose_payment(
        &mut self,
        (decision_id, decision_revision): (u64, u64),
        choice: i32,
        payment_offer_ids: Vec<u64>,
        phyrexian_life: u32,
        assist: (Option<u32>, Option<i64>),
        (counter_payments, floating_assignments, prospective_sources): (
            Vec<crate::intent::CounterManaInput>,
            Vec<crate::intent::FloatingManaInput>,
            Vec<crate::intent::ProspectiveManaInput>,
        ),
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        if !prospective_sources.is_empty()
            && (self.view_transport != super::ViewTransport::PlayerView
                || prospective_sources.iter().any(|draft| {
                    !self
                        .model
                        .battlefield
                        .iter()
                        .any(|row| row.handle == draft.source)
                }))
        {
            return Err(KernelError::InvalidRecipientAction);
        }
        self.decision_payload(
            decision_id,
            client_decision::Answer::MtgPayment(mtg::ManaPaymentDecision {
                assist_player: assist.0.map(|value| core::PlayerId { value }),
                assist_amount: assist.1,
                phyrexian_life,
                decision: Some(core::DecisionId { value: decision_id }),
                decision_revision,
                choice,
                triggered_mana: Vec::new(),
                counter_payments: counter_payments
                    .into_iter()
                    .map(|choice| mtg::PaymentCounterSelection {
                        source: Some(mtg::ManaSourceOfferId {
                            value: choice.source,
                        }),
                        counters_removed: choice.counters_removed,
                    })
                    .collect(),
                floating_assignments: floating_assignments
                    .into_iter()
                    .map(|choice| mtg::PaymentFloatingAssignment {
                        floating: Some(mtg::ManaSourceOfferId {
                            value: choice.floating,
                        }),
                        requirement: choice.requirement,
                    })
                    .collect(),
                payment_offer_ids: payment_offer_ids
                    .into_iter()
                    .map(|value| mtg::ManaSourceOfferId { value })
                    .collect(),
                prospective_sources: prospective_sources
                    .into_iter()
                    .map(prospective_mana_pick)
                    .collect(),
            }),
        )
    }

    pub(super) fn choose_mana_ability(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        offer_id: u64,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        self.decision_payload(
            decision_id,
            client_decision::Answer::MtgManaAbility(mtg::ManaAbilitySelectionDecision {
                decision: Some(core::DecisionId { value: decision_id }),
                decision_revision,
                offer_id: Some(mtg::ManaSourceOfferId { value: offer_id }),
            }),
        )
    }

    pub(super) fn choose_value(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        domain: &str,
        value: u32,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        let kind = match domain {
            "creature_type" => mtg::decision_value::Kind::CreatureType(mtg::SubtypeId { value }),
            "counter_kind" => mtg::decision_value::Kind::CounterKind(mtg::CounterKindId { value }),
            "player" => mtg::decision_value::Kind::Player(mtg::DecisionPlayerId { value }),
            "land_type" => mtg::decision_value::Kind::LandType(
                i32::try_from(value).map_err(|_| KernelError::StaleOffer)?,
            ),
            "card_name" => mtg::decision_value::Kind::CardName(mtg::CardNameId { value }),
            "color" => mtg::decision_value::Kind::Color(
                i32::try_from(value).map_err(|_| KernelError::StaleOffer)?,
            ),
            _ => return Err(KernelError::StaleOffer),
        };
        self.decision_payload(
            decision_id,
            client_decision::Answer::MtgValue(mtg::ValueSelectionDecision {
                decision: Some(core::DecisionId { value: decision_id }),
                decision_revision,
                value: Some(mtg::DecisionValue { kind: Some(kind) }),
            }),
        )
    }

    pub(super) fn choose_venture(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        option_index: u32,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        let decision = self
            .model
            .decision
            .as_ref()
            .ok_or(KernelError::StaleDecision)?;
        let option = decision
            .venture
            .get(usize::try_from(option_index).map_err(|_| KernelError::StaleOffer)?)
            .ok_or(KernelError::StaleOffer)?;
        let kind = match option {
            crate::model::RenderVentureOption::Dungeon(value) => {
                mtg::venture_option::Kind::Dungeon(mtg::CardDefinitionId { value: *value })
            }
            crate::model::RenderVentureOption::Room(value) => {
                mtg::venture_option::Kind::Room(u32::from(*value))
            }
        };
        let option = mtg::VentureOption { kind: Some(kind) };
        self.decision_payload(
            decision_id,
            client_decision::Answer::MtgVenture(mtg::VentureSelectionDecision {
                decision: Some(core::DecisionId { value: decision_id }),
                decision_revision,
                option: Some(option),
            }),
        )
    }

    pub(super) fn choose_proliferate(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        objects: Vec<u64>,
        players: Vec<u32>,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        self.decision_payload(
            decision_id,
            client_decision::Answer::MtgProliferate(mtg::ProliferateSelectionDecision {
                decision: Some(core::DecisionId { value: decision_id }),
                decision_revision,
                objects: objects
                    .into_iter()
                    .map(|value| core::ViewHandle { value })
                    .collect(),
                players: players
                    .into_iter()
                    .map(|value| core::PlayerId { value })
                    .collect(),
            }),
        )
    }

    pub(super) fn choose_object(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        object: u64,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        self.decision_payload(
            decision_id,
            client_decision::Answer::MtgObject(mtg::ObjectSelectionDecision {
                decision: Some(core::DecisionId { value: decision_id }),
                decision_revision,
                object: Some(core::ViewHandle { value: object }),
            }),
        )
    }

    pub(super) fn choose_tapped_state(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        tapped: bool,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        self.decision_payload(
            decision_id,
            client_decision::Answer::MtgTapState(mtg::TapStateSelectionDecision {
                decision: Some(core::DecisionId { value: decision_id }),
                decision_revision,
                state: if tapped {
                    mtg::TapState::Tapped as i32
                } else {
                    mtg::TapState::Untapped as i32
                },
            }),
        )
    }

    pub(super) fn choose_basic_land_type(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        land_type: i32,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        self.decision_payload(
            decision_id,
            client_decision::Answer::MtgBasicLandType(mtg::BasicLandTypeSelectionDecision {
                decision: Some(core::DecisionId { value: decision_id }),
                decision_revision,
                land_type,
            }),
        )
    }

    pub(super) fn choose_text_word_substitution(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        domain: i32,
        from: i32,
        to: i32,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        let kind = if domain == mtg::TextWordDomain::BasicLandType as i32 {
            mtg::text_word_substitution::Kind::BasicLandType(mtg::BasicLandTypeSubstitution {
                from,
                to,
            })
        } else {
            mtg::text_word_substitution::Kind::Color(mtg::ColorSubstitution { from, to })
        };
        self.decision_payload(
            decision_id,
            client_decision::Answer::MtgTextWordSubstitution(mtg::TextWordSubstitutionDecision {
                decision: Some(core::DecisionId { value: decision_id }),
                decision_revision,
                substitution: Some(mtg::TextWordSubstitution { kind: Some(kind) }),
            }),
        )
    }

    pub(super) fn choose_damage_interception(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        option_id: u32,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        self.decision_payload(
            decision_id,
            client_decision::Answer::MtgDamageInterception(
                mtg::DamageInterceptionSelectionDecision {
                    decision: Some(core::DecisionId { value: decision_id }),
                    decision_revision,
                    option_id,
                },
            ),
        )
    }

    pub(super) fn choose_replacement(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        option_id: u32,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        self.decision_payload(
            decision_id,
            client_decision::Answer::MtgReplacement(mtg::ReplacementSelectionDecision {
                decision: Some(core::DecisionId { value: decision_id }),
                decision_revision,
                option_id,
            }),
        )
    }

    pub(super) fn choose_object_group(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        objects: Vec<u64>,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        self.decision_payload(
            decision_id,
            client_decision::Answer::MtgObjectGroup(mtg::ObjectGroupSelectionDecision {
                decision: Some(core::DecisionId { value: decision_id }),
                decision_revision,
                objects: objects
                    .into_iter()
                    .map(|value| core::ViewHandle { value })
                    .collect(),
            }),
        )
    }

    pub(super) fn choose_discard_placement(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        library_top: Vec<u64>,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        self.decision_payload(
            decision_id,
            client_decision::Answer::MtgDiscardPlacement(mtg::DiscardPlacementSelectionDecision {
                decision: Some(core::DecisionId { value: decision_id }),
                decision_revision,
                library_top: library_top
                    .into_iter()
                    .map(|value| core::ViewHandle { value })
                    .collect(),
            }),
        )
    }

    pub(super) fn choose_trigger_order(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        order: Vec<u32>,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        self.decision_payload(
            decision_id,
            client_decision::Answer::MtgTriggerOrder(mtg::TriggerOrderDecision {
                decision: Some(core::DecisionId { value: decision_id }),
                decision_revision,
                order,
            }),
        )
    }

    pub(super) fn choose_component(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
        component: u32,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        self.decision_payload(
            decision_id,
            client_decision::Answer::MtgComponent(mtg::ComponentSelectionDecision {
                decision: Some(core::DecisionId { value: decision_id }),
                decision_revision,
                component: Some(mtg::CardComponentId { value: component }),
            }),
        )
    }

    pub(super) fn cancel_decision(
        &mut self,
        decision_id: u64,
        decision_revision: u64,
    ) -> Result<client_envelope::Payload, KernelError> {
        self.validate_decision(decision_id, decision_revision)?;
        if self
            .model
            .decision
            .as_ref()
            .is_none_or(|decision| !decision.cancelable)
        {
            return Err(KernelError::DecisionNotCancelable);
        }
        self.decision_payload(
            decision_id,
            client_decision::Answer::Cancel(mtg::DecisionCancellation {
                decision: Some(core::DecisionId { value: decision_id }),
                decision_revision,
            }),
        )
    }

    pub(super) fn validate_decision(&self, id: u64, revision: u64) -> Result<(), KernelError> {
        if self
            .model
            .decision
            .as_ref()
            .is_none_or(|decision| decision.id != id || decision.revision != revision)
        {
            Err(KernelError::StaleDecision)
        } else {
            Ok(())
        }
    }

    pub(super) fn resume(&mut self, token: &str) -> Result<client_envelope::Payload, KernelError> {
        self.model.connection = ConnectionStatus::Reconnecting;
        Ok(client_envelope::Payload::Resume(protocol::ResumeRequest {
            resume_token: decode_hex(token, 32)?,
            last_server_message_seq: self.last_server_sequence,
            applied_revision: Some(core::StateRevision {
                value: self.model.revision,
            }),
            applied_event: Some(core::EventSeq {
                value: self.model.projected_event,
            }),
            projection_epoch: self.model.projection_epoch,
        }))
    }

    pub(super) fn command_payload(
        &mut self,
        game: protocol::client_command::Game,
    ) -> Result<client_envelope::Payload, KernelError> {
        let maximum = self
            .negotiated
            .as_ref()
            .ok_or(KernelError::MissingNegotiatedSession)?
            .limits
            .maximum_pending_inputs as usize;
        if self.pending_commands.len() >= maximum {
            return Err(KernelError::PendingCommandLimit);
        }
        let player_view_delivery = self.player_view_delivery()?;
        let (command_id, meta) = self.next_meta()?;
        self.pending_commands.insert(command_id);
        self.model.pending_commands = self.pending_commands.len();
        Ok(client_envelope::Payload::Command(protocol::ClientCommand {
            meta: Some(meta),
            last_applied_event: Some(core::EventSeq {
                value: self.model.projected_event,
            }),
            player_view_delivery,
            game: Some(game),
        }))
    }

    pub(super) fn decision_payload(
        &mut self,
        decision_id: u64,
        answer: client_decision::Answer,
    ) -> Result<client_envelope::Payload, KernelError> {
        let player_view_delivery = self.player_view_delivery()?;
        let command_id = self
            .decision_parent
            .filter(|(decision, _)| *decision == decision_id)
            .map(|(_, parent)| parent)
            .ok_or(KernelError::MissingDecisionParent)?;
        let subject = self
            .model
            .decision
            .as_ref()
            .filter(|decision| decision.id == decision_id)
            .map(|decision| decision.subject)
            .ok_or(KernelError::StaleDecision)?;
        let meta = self.meta_for_player(command_id, subject)?;
        Ok(client_envelope::Payload::Decision(
            protocol::ClientDecision {
                meta: Some(meta),
                last_applied_event: Some(core::EventSeq {
                    value: self.model.projected_event,
                }),
                player_view_delivery,
                answer: Some(answer),
            },
        ))
    }

    pub(super) fn next_meta(&mut self) -> Result<(u64, core::CommandMeta), KernelError> {
        let command_id = self.next_command_id;
        if command_id >= FIRST_POLICY_COMMAND_ID {
            return Err(KernelError::CommandIdOverflow);
        }
        self.next_command_id += 1;
        let player = self.model.viewer.ok_or(KernelError::MatchNotStarted)?;
        Ok((command_id, self.meta_for_player(command_id, player)?))
    }

    pub(super) fn meta_for_player(
        &self,
        command_id: u64,
        player: u32,
    ) -> Result<core::CommandMeta, KernelError> {
        Ok(core::CommandMeta {
            match_id: Some(core::MatchId {
                value: self.match_id.clone(),
            }),
            command_id: Some(core::ClientCommandId { value: command_id }),
            actor: Some(core::ActorId {
                value: self.actor.ok_or(KernelError::MissingActor)?,
            }),
            player: Some(core::PlayerId { value: player }),
            base_revision: Some(core::StateRevision {
                value: self.model.revision,
            }),
        })
    }
}
