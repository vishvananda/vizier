//! Payment and mana-ability prompts as the viewer sees them. A search
//! projection skips the `AutoPay` plan; everything else is the same view.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{PlayerId, StateRevision};

use super::{
    MagicEngine, ViewerProjection, VisibleFloatingManaOffer, VisibleManaAbilityDecision,
    VisibleManaPaymentDecision, VisibleManaSourceOffer, VisibleSacrificeOffer, mana_output_label,
    project_requirement,
};

#[path = "projection_payment_labels.rs"]
mod labels;

impl MagicEngine {
    #[inline(never)]
    pub(super) fn project_payment(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
    ) -> Option<VisibleManaPaymentDecision> {
        let in_flight = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.address == self.rules_query().address())?;
        let crate::game::in_flight::InFlightStage::Payment(choices) = &in_flight.stage else {
            return None;
        };
        let authority = self.decision_authority(in_flight.decision_player)?;
        if authority != viewer {
            return None;
        }
        let (requirements, remaining, life) = self.pending_payment_quote()?;
        let pending = self.pending_payment()?;
        let search = projection.is_search();
        let object_cost_label = if pending.sacrifices.is_empty() {
            ""
        } else {
            let costs = self.additional_costs_for_subject(in_flight.subject, choices);
            // A list of several parts is labelled by its first open part.
            let open = costs.as_deref().and_then(|costs| {
                crate::game::additional_cost::composite::open_cost(
                    self,
                    viewer,
                    in_flight.subject,
                    costs,
                    choices,
                )
            });
            labels::object_cost_label(
                costs.as_deref(),
                choices,
                self.static_sacrifice_count(in_flight.subject),
                open,
            )
        };
        let protected_sources = crate::game::payment::payment_protected_sources(choices);
        // Search and the recipient client plan their own payments.
        let auto_payment_plan = if projection.needs_host_payment_plan() {
            self.auto_pay_plan_for_subject_with_payment_selected_and_protected(
                viewer,
                in_flight.subject,
                &requirements,
                &in_flight.activated_mana_abilities,
                &in_flight.activated_special_mana,
                &protected_sources,
            )
        } else {
            None
        };
        let suggested_sources = auto_payment_plan
            .as_ref()
            .into_iter()
            .flatten()
            .map(|activation| projection.handle(activation.source))
            .collect();
        let assist_players = crate::game::payment::assist::available(self);
        let assist_stage = crate::game::payment::assist::current_stage(self);
        let assist_prompt = if !search && (assist_stage.is_some() || !assist_players.is_empty()) {
            let name = self
                .card_definition(in_flight.subject.object())
                .and_then(|card| self.pack.name_for_definition(card))?;
            Some(match assist_stage {
                Some(crate::AssistManaStage::AssistantMana) => {
                    format!("Help pay for {name}: make mana")
                }
                Some(crate::AssistManaStage::CasterMana) => format!("Make mana for {name}"),
                Some(crate::AssistManaStage::Contribution) => {
                    let maximum = crate::game::payment::assist::pending_cost(self)?
                        .into_iter()
                        .next()
                        .map(crate::game::payment_requirement::requirement_amount)?
                        .get();
                    format!("How much of the {{{maximum}}} generic mana of {name} do you pay?")
                }
                None => format!("{name}: choose another player to help pay for it?"),
            })
        } else {
            None
        };
        // These share the offer namespace, after the objects.
        let counter_offers = pending
            .counters
            .iter()
            .enumerate()
            .filter_map(|(index, pick)| {
                let ordinal = u64::try_from(index).ok()?.checked_add(700_001)?;
                let id = in_flight
                    .decision_revision
                    .0
                    .checked_mul(1_000_000)?
                    .checked_add(ordinal)?;
                Some(VisibleSacrificeOffer {
                    id,
                    object: projection.handle(pick.object),
                    label: if search {
                        String::new()
                    } else {
                        labels::counter_label(pick.kind)
                    },
                    counter: Some(pick.kind),
                })
            })
            .collect::<Vec<_>>();
        Some(VisibleManaPaymentDecision {
            assist_players,
            assist_maximum: crate::game::payment::assist::pending_cost(self)
                .and_then(|cost| cost.first().copied())
                .map(crate::game::payment_requirement::requirement_amount)
                .map(vizier_core::CheckedI64::get),
            phyrexian_life_available: self.phyrexian_payment_selection(viewer).is_some().into(),
            alternative_life_cost: crate::game::triggers::destroy_unless_paid::payable_life(
                self,
                in_flight.subject,
            ),
            allow_standalone_mana_activation:
                crate::game::payment::resolution_mana::allows_activation(self),
            teamwork_available: pending.teamwork_available,
            kicker_available: pending.kicker_available,
            second_kicker_available: pending.second_kicker_available,
            replicate_available: pending.replicate_available.clone(),
            bargain_available: pending.bargain_available,
            buyback_available: pending.buyback_available.into(),
            id: in_flight.decision,
            revision: in_flight.decision_revision,
            subject: in_flight.decision_player,
            authority,
            cancelable: pending.cancelable,
            prompt: if search {
                String::new()
            } else if let Some(prompt) = assist_prompt {
                prompt
            } else if crate::game::payment::assist::awaiting(self) {
                "Contribute generic mana or decline".to_owned()
            } else if life > 0 {
                format!("Pay costs, including {life} life")
            } else if pending.bargain_available.is_available() {
                "Pay costs or bargain".to_owned()
            } else if pending.kicker_available || pending.second_kicker_available {
                "Pay costs or pay kicker".to_owned()
            } else if pending.buyback_available {
                "Pay costs or pay buyback".to_owned()
            } else {
                "Pay costs".to_owned()
            },
            remaining: remaining.iter().map(project_requirement).collect(),
            sources: self.project_payment_sources(
                in_flight.decision_player,
                in_flight.decision_revision,
                &pending.sources,
                &pending.special_sources,
                projection,
            ),
            sacrifices: pending
                .sacrifices
                .iter()
                .copied()
                .enumerate()
                .filter_map(|(index, object)| {
                    let ordinal = u64::try_from(index).ok()?.checked_add(500_001)?;
                    let id = in_flight
                        .decision_revision
                        .0
                        .checked_mul(1_000_000)?
                        .checked_add(ordinal)?;
                    Some(VisibleSacrificeOffer {
                        id,
                        object: projection.handle(object),
                        label: object_cost_label.to_owned(),
                        counter: None,
                    })
                })
                .chain(counter_offers)
                .collect(),
            auto_pay_available: assist_stage.is_none()
                && !crate::game::payment::assist::awaiting(self)
                && pending.sacrifices.is_empty()
                && pending.counters.is_empty()
                && auto_payment_plan.is_some(),
            suggested_sources,
            floating: self.project_floating(in_flight, projection),
        })
    }

    /// The floating mana the payment in flight may spend, one offer a mana:
    /// every unchosen mana of each unit it may take more from. An offer's
    /// id counts the pool one mana at a time.
    fn project_floating(
        &self,
        in_flight: &crate::game::in_flight::InFlightAction,
        projection: &mut ViewerProjection,
    ) -> Vec<VisibleFloatingManaOffer> {
        let Some(pool) = self
            .player(in_flight.decision_player)
            .map(|state| &state.mana)
        else {
            return Vec::new();
        };
        let choosable = self.choosable_floating();
        let mut offers = Vec::new();
        let mut position = 0_u64;
        for (index, mana) in pool.iter().enumerate() {
            let amount = u64::try_from(mana.amount.get()).unwrap_or(0);
            let unit = u32::try_from(index).unwrap_or(u32::MAX);
            let chosen = in_flight
                .spent_floating
                .iter()
                .filter(|spent| **spent == unit)
                .count() as u64;
            if choosable.contains(&unit)
                && let Some(restrictions) = mana
                    .restrictions
                    .iter()
                    .map(|restriction| restriction.definition())
                    .collect::<Option<Vec<_>>>()
            {
                let mut label =
                    crate::game::mana::restriction_label(self.pack.catalog(), &restrictions);
                if mana.cast_only.is_some() {
                    if label.is_empty() {
                        label.push_str("Spend only to cast the linked spell");
                    } else {
                        label.push_str(" and cast the linked spell");
                    }
                }
                for offset in chosen..amount {
                    let Some(id) = in_flight
                        .decision_revision
                        .0
                        .checked_mul(1_000_000)
                        .and_then(|base| base.checked_add(750_001 + position + offset))
                    else {
                        continue;
                    };
                    offers.push(VisibleFloatingManaOffer {
                        id,
                        unit,
                        kind: mana.kind,
                        snow: mana.snow,
                        restriction: label.clone(),
                        source: match mana.source {
                            crate::state::ObjectReference::Live(object) => {
                                Some(projection.handle(object))
                            }
                            crate::state::ObjectReference::LastKnown(_) => None,
                        },
                    });
                }
            }
            position += amount;
        }
        offers
    }

    #[cold]
    #[inline(never)]
    pub(super) fn project_mana_ability(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
    ) -> Option<VisibleManaAbilityDecision> {
        let pending = crate::game::forced_mana_transfer::pending(self)?;
        if pending.authority != viewer {
            return None;
        }
        Some(VisibleManaAbilityDecision {
            id: pending.id,
            revision: pending.expected_revision,
            subject: pending.player,
            authority: pending.authority,
            prompt: "Choose a land mana ability".to_owned(),
            sources: self.project_payment_sources(
                pending.player,
                pending.expected_revision,
                &pending.sources,
                &[],
                projection,
            ),
        })
    }

    fn project_payment_sources(
        &self,
        player: PlayerId,
        revision: StateRevision,
        sources: &[crate::ManaAbilityActivation],
        special_sources: &[crate::state::EffectId],
        projection: &mut ViewerProjection,
    ) -> Vec<VisibleManaSourceOffer> {
        let search = projection.is_search();
        let mut offers = sources
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(index, activation)| {
                let counter_payment_limit = self.mana_counter_payment_limit(activation);
                let production = self.mana_production_for(player, activation).ok()?;
                let units = production.units();
                if units.is_empty() {
                    return None;
                }
                let ordinal = u64::try_from(index).ok()?.checked_add(1)?;
                let id = revision.0.checked_mul(1_000_000)?.checked_add(ordinal)?;
                let (ability, output, restriction, cost) = if search {
                    (String::new(), String::new(), String::new(), String::new())
                } else {
                    let (output, restriction) = self.project_mana_production_labels(units)?;
                    let ability = if crate::game::payment::delve::is_delve(activation) {
                        "Exile for delve".to_owned()
                    } else if crate::game::payment::improvise::is_improvise(activation) {
                        "Tap artifact for improvise".to_owned()
                    } else if crate::game::payment::waterbend::is_waterbend(activation) {
                        "Tap artifact or creature for waterbend".to_owned()
                    } else {
                        self.mana_source_ability_label(activation)
                    };
                    let output = if crate::game::payment::delve::is_delve(activation)
                        || crate::game::payment::improvise::is_improvise(activation)
                        || crate::game::payment::waterbend::is_waterbend(activation)
                    {
                        "Pay {1}".to_owned()
                    } else {
                        output
                    };
                    let cost = match self.mana_source_life_cost(activation) {
                        0 if activation.sacrifice.is_some() => {
                            "Sacrifice chosen permanent".to_owned()
                        }
                        0 if counter_payment_limit.is_some() => {
                            "Choose counters to remove".to_owned()
                        }
                        0 => String::new(),
                        life => format!("Pay {life} life"),
                    };
                    (ability, output, restriction, cost)
                };
                Some(VisibleManaSourceOffer {
                    id,
                    source: Some(projection.handle(activation.source)),
                    effect_handle: None,
                    special_source: None,
                    ability_ordinal: activation.ability_ordinal,
                    mana_kind: activation.mana_kind,
                    counter_payment_limit,
                    sacrifice: activation.sacrifice.map(|object| projection.handle(object)),
                    counter_payment_base: counter_payment_limit
                        .map_or(0, |_| self.mana_counter_payment_base(player, activation)),
                    triggered_mana_options: self
                        .project_payment_triggered_mana(player, activation, units, projection),
                    ability,
                    output,
                    restriction,
                    cost,
                })
            })
            .collect::<Vec<_>>();
        offers.extend(
            special_sources
                .iter()
                .copied()
                .enumerate()
                .filter_map(|(index, effect)| {
                    let permission = crate::game::life_paid_mana::permission(self, effect)?;
                    let ordinal = u64::try_from(index).ok()?.checked_add(250_001)?;
                    let id = revision.0.checked_mul(1_000_000)?.checked_add(ordinal)?;
                    let (ability, output, cost) = if search {
                        (String::new(), String::new(), String::new())
                    } else {
                        (
                            crate::game::life_paid_mana::ability_label().to_owned(),
                            crate::game::life_paid_mana::output_label(&permission),
                            crate::game::life_paid_mana::cost_label(&permission),
                        )
                    };
                    Some(VisibleManaSourceOffer {
                        id,
                        source: None,
                        effect_handle: None,
                        special_source: Some(effect),
                        ability_ordinal: 0,
                        mana_kind: Some(permission.mana_kind.into()),
                        counter_payment_limit: None,
                        sacrifice: None,
                        counter_payment_base: 0,
                        triggered_mana_options: Vec::new(),
                        ability,
                        output,
                        restriction: String::new(),
                        cost,
                    })
                }),
        );
        offers
    }

    fn project_payment_triggered_mana(
        &self,
        player: PlayerId,
        activation: crate::ManaAbilityActivation,
        units: &[crate::state::ManaUnit],
        projection: &mut ViewerProjection,
    ) -> Vec<crate::VisibleTriggeredManaSelection> {
        let mut options = self.project_optional_triggered_mana(player, activation, projection);
        if !units.is_empty()
            && crate::game::mana_activation_triggers::has_activation_trigger_sources(
                self.rules_query(),
            )
        {
            options.extend(
                self.mana_trigger_questions(player, activation)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|question| question.choose_produced_kind)
                    .flat_map(|question| question.options)
                    .filter_map(|(selection, _)| selection)
                    .map(|selection| crate::VisibleTriggeredManaSelection {
                        source: projection.handle(selection.source),
                        ability: selection.ability,
                        amount: selection.amount,
                        produced_kind: selection.produced_kind,
                    }),
            );
        }
        options
    }

    fn mana_source_ability_label(&self, activation: crate::ManaAbilityActivation) -> String {
        use vizier_content_magic::ActivationSourceDisposition;

        let Some(ability) =
            self.effective_mana_ability_definition(activation.source, activation.ability_ordinal)
        else {
            return "Activate mana ability".to_owned();
        };
        let Some(cost) = &ability.activation else {
            return "Activate mana ability".to_owned();
        };
        let variable_counter = ability.activation_time_source_counter_payment();
        if variable_counter.is_none()
            && cost.source_counter_cost.is_none()
            && !cost.source_disposition.leaves_battlefield()
            && !cost.untaps_source
        {
            return "Activate mana ability".to_owned();
        }
        let mut parts = Vec::new();
        if let Some(tapped) = cost.source_symbol_tap_state() {
            parts.push(if tapped { "{T}" } else { "{Q}" }.to_owned());
        }
        if let Some((counter, _)) = variable_counter {
            parts.push(format!(
                "Remove any number of {} counters",
                counter.source_name()
            ));
        }
        if let Some(removal) = cost.source_counter_cost {
            let counter = removal.counter.source_name();
            parts.push(if removal.count == 1 {
                format!(
                    "Remove {}{counter} counter",
                    removal.counter.source_article()
                )
            } else {
                format!("Remove {} {counter} counters", removal.count)
            });
        }
        if let Some(disposition) = match cost.source_disposition {
            ActivationSourceDisposition::None => None,
            ActivationSourceDisposition::Sacrifice => Some("Sacrifice this permanent"),
            ActivationSourceDisposition::Exile => Some("Exile this permanent"),
            ActivationSourceDisposition::Discard | ActivationSourceDisposition::Cycle => {
                Some("Discard this card")
            }
        } {
            parts.push(disposition.to_owned());
        }
        format!("Activate mana ability — {}", parts.join(", "))
    }

    fn project_mana_production_labels(
        &self,
        units: &[crate::state::ManaUnit],
    ) -> Option<(String, String)> {
        let restrictions = units
            .iter()
            .map(|unit| {
                unit.restrictions
                    .iter()
                    .map(|restriction| restriction.definition())
                    .collect::<Option<Vec<_>>>()
            })
            .collect::<Option<Vec<_>>>()?;
        let outputs = units
            .iter()
            .map(|unit| mana_output_label(unit.kind, unit.amount.get()))
            .collect::<Vec<_>>();
        let first = restrictions.first()?;
        let restriction = if restrictions.iter().all(|group| group == first) {
            crate::game::mana::restriction_label(self.pack.catalog(), first)
        } else {
            restrictions
                .iter()
                .zip(&outputs)
                .filter(|(group, _)| !group.is_empty())
                .map(|(group, output)| {
                    format!(
                        "{output}: {}",
                        crate::game::mana::restriction_label(self.pack.catalog(), group)
                    )
                })
                .collect::<Vec<_>>()
                .join("; ")
        };
        Some((outputs.join(" + "), restriction))
    }
}
