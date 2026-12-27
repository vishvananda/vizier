use super::{
    ActionStatus, ComplianceError, Driver, MagicCommand, MagicEngine, MagicOutcome,
    ManaPaymentChoice, PlayerId, acts_for, proto, taken_over,
};
use vizier_magic::state::{MagicEventKind, ManaPick};

#[path = "execute_assist_order.rs"]
mod assist_order;
#[path = "execute_payment_settlement.rs"]
mod settlement;

impl Driver {
    /// Keeps the parts `selection` names for `payment`, which stays open.
    fn stage(
        &mut self,
        payment: &vizier_magic::PendingManaPaymentDecision,
        selection: vizier_magic::PaymentSelection,
    ) {
        self.staged_payment = Some((payment.id, selection));
    }

    /// Pays what a combat declaration costs as the payer's auto-tapper
    /// would, unless the case pays it by hand, so the declaration commits
    /// and combat goes on as the case expects.
    pub(super) fn pay_declaration(
        &mut self,
        engine: &mut MagicEngine,
        status: ActionStatus,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let Some(payer) = engine
            .pending_payment()
            .filter(|payment| {
                matches!(status, ActionStatus::Suspended)
                    && payment.subject == vizier_magic::PaymentSubject::CombatDeclaration
                    && !self.hands_over(engine, payment, false)
            })
            .map(|payment| payment.authority)
        else {
            return Ok(status);
        };
        let auto = proto::ChoosePaymentAction {
            choice: Some(proto::choose_payment_action::Choice::AutoPay(true)),
        };
        self.choose_payment(engine, payer, &auto, next)
    }

    pub(super) fn choose_payment(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::ChoosePaymentAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let no_payment = || ComplianceError::invalid("payment action has no pending payment");
        let Some(payment) = engine.pending_payment() else {
            let pending = engine
                .pending_object_choice_decision()
                .ok_or_else(no_payment)?;
            return self.choose_resolution_payment(engine, actor, action, &pending);
        };
        let settles_spell = self.settle_after_payment;
        if !acts_for(engine, payment.authority, actor) {
            return Ok(ActionStatus::Rejected(
                "payment actor is not the decision authority".to_owned(),
            ));
        }
        // A case names a payment's sources and floating mana one line at a
        // time; the runner sends them as one payment when the case commits.
        let mut selection = match self.staged_payment.take() {
            Some((decision, selection)) if decision == payment.id => selection,
            _ => vizier_magic::PaymentSelection::default(),
        };
        let choice = match action.choice.as_ref() {
            Some(proto::choose_payment_action::Choice::Assist(player)) => {
                ManaPaymentChoice::Assist {
                    player: *self
                        .players
                        .get(player)
                        .ok_or_else(|| ComplianceError::invalid("unknown assist player"))?,
                }
            }
            Some(proto::choose_payment_action::Choice::Contribute(amount)) => {
                ManaPaymentChoice::Contribute {
                    amount: *amount,
                    payment: selection,
                }
            }
            Some(proto::choose_payment_action::Choice::Splice(splice)) => {
                ManaPaymentChoice::Splice {
                    source: self.object(engine, &splice.source)?,
                    ability_ordinal: splice.ability_ordinal,
                }
            }
            Some(proto::choose_payment_action::Choice::AutoPay(true)) => {
                // Automatic payment plans every source itself. It would drop
                // the sources and mana that the case named.
                if !selection.sources.is_empty()
                    || !selection.special_sources.is_empty()
                    || !selection.floating.is_empty()
                    || !selection.counters.is_empty()
                {
                    self.stage(&payment, selection);
                    return Err(ComplianceError::invalid(
                        "auto payment does not keep named sources; name them all and commit",
                    ));
                }
                ManaPaymentChoice::AutoPay {
                    sacrifices: selection.sacrifices,
                }
            }
            Some(proto::choose_payment_action::Choice::Commit(true)) => {
                ManaPaymentChoice::Pay(selection)
            }
            Some(proto::choose_payment_action::Choice::Cancel(true)) => ManaPaymentChoice::Cancel,
            Some(proto::choose_payment_action::Choice::RemoveCounter(choice)) => {
                let pick = vizier_magic::state::CounterPick {
                    object: self.object(engine, &choice.permanent)?,
                    kind: crate::fixture::counter_kind(&choice.counter)?,
                };
                selection.counters.push(pick);
                self.stage(&payment, selection);
                return Ok(ActionStatus::Suspended);
            }
            Some(proto::choose_payment_action::Choice::ActivateSource(alias)) => {
                let source = self.object(engine, alias)?;
                return self.stage_source(engine, &payment, selection, source, None);
            }
            Some(proto::choose_payment_action::Choice::ActivateSacrificing(choice)) => {
                let source = self.object(engine, &choice.source)?;
                let sacrifice = self.object(engine, &choice.permanent)?;
                let pick = super::named_mana_pick(choice.choices.as_ref())?;
                let named = Some((sacrifice, pick));
                return self.stage_source(engine, &payment, selection, source, named);
            }
            Some(proto::choose_payment_action::Choice::ActivateSpecial(true)) => {
                // A special source may be named again, as Channel's is for
                // each mana it makes; the payment decides at its commit.
                let mut matches = payment.special_sources.iter().copied();
                let Some(effect) = matches.next() else {
                    self.stage(&payment, selection);
                    return Ok(ActionStatus::Rejected(
                        "no special mana source is available".to_owned(),
                    ));
                };
                if matches.next().is_some() {
                    self.stage(&payment, selection);
                    return Err(ComplianceError::invalid("special mana source is ambiguous"));
                }
                selection.special_sources.push(effect);
                self.stage(&payment, selection);
                return Ok(ActionStatus::Suspended);
            }
            Some(proto::choose_payment_action::Choice::Spend(spend)) => {
                let source = spend
                    .source
                    .as_ref()
                    .map(|alias| self.object(engine, alias))
                    .transpose()?;
                let Some(unit) = floating_unit(
                    engine,
                    payment.player,
                    spend.kind,
                    source,
                    &selection.floating,
                ) else {
                    self.stage(&payment, selection);
                    return Ok(ActionStatus::Rejected(
                        "no floating mana of that kind pays this cost".to_owned(),
                    ));
                };
                if let Some(requirement) = spend.requirement {
                    let pick = u32::try_from(selection.floating.len())
                        .map_err(|_| ComplianceError::invalid("too many floating mana picks"))?;
                    selection
                        .floating_assignments
                        .push(vizier_magic::FloatingManaAssignment {
                            pick,
                            requirement: vizier_magic::state::CostComponentId(requirement),
                        });
                }
                selection.floating.push(unit);
                self.stage(&payment, selection);
                return Ok(ActionStatus::Suspended);
            }
            _ => {
                self.stage(&payment, selection);
                return Err(ComplianceError::invalid("payment action has no choice"));
            }
        };
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("payment lost its suspended command"))?;
        let ordered_sources = if self.payment_audit.ordered_sources
            && let ManaPaymentChoice::Pay(selection) = &choice
        {
            selection
                .sources
                .iter()
                .enumerate()
                .skip(1)
                .find_map(|(index, source)| {
                    engine
                        .can_prepare_prospective_mana_source(*source)
                        .then(|| {
                            let earlier_sources = selection.sources[..index]
                                .iter()
                                .flat_map(|earlier| {
                                    std::iter::once(earlier.source).chain(earlier.sacrifice)
                                })
                                .collect::<std::collections::BTreeSet<_>>();
                            (earlier_sources, source.source)
                        })
                })
        } else {
            None
        };
        let assist_windows = if self.payment_audit.assist_windows {
            assist_order::before_commit(engine, &choice)
        } else {
            None
        };
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, payment.player, command_id),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice,
            },
        )?;
        if let Some((earlier_sources, source)) = ordered_sources {
            let MagicOutcome::Committed(batch) = &outcome else {
                return Err(ComplianceError::fault(
                    "ordered mana payment did not commit",
                ));
            };
            let departed = batch.events.iter().rposition(|event| {
                matches!(&event.kind, MagicEventKind::ZoneChanged(changes)
                    if changes.transitions.iter().any(|change| earlier_sources.contains(&change.old_object)))
            });
            let tapped = batch.events.iter().position(|event| {
                matches!(event.kind, MagicEventKind::PermanentChanged { object, tapped_by: Some(_), .. }
                    if object == source)
            });
            if !matches!((departed, tapped), (Some(departed), Some(tapped)) if departed < tapped) {
                return Err(ComplianceError::fault(
                    "prerequisite mana sacrifice must precede the counted tap",
                ));
            }
            self.payment_audit.ordered_sources = false;
        }
        if let Some(windows) = assist_windows {
            windows.verify(&outcome)?;
            self.payment_audit.assist_windows = false;
        }
        self.finish_payment_action(engine, &outcome, settles_spell, next)
    }

    fn stage_source(
        &mut self,
        engine: &MagicEngine,
        payment: &vizier_magic::PendingManaPaymentDecision,
        mut selection: vizier_magic::PaymentSelection,
        source: vizier_core::ObjectId,
        sacrificing: Option<(vizier_core::ObjectId, Option<ManaPick>)>,
    ) -> Result<ActionStatus, ComplianceError> {
        let sacrifice = sacrificing.map(|(permanent, _)| permanent);
        let pick = sacrificing.and_then(|(_, pick)| pick);
        let mut offers = payment
            .sources
            .iter()
            .copied()
            .filter(|activation| activation.source == source && activation.sacrifice == sacrifice)
            .filter(|activation| pick.is_none_or(|pick| activation.mana_kind == Some(pick)))
            .collect::<Vec<_>>();
        if offers.is_empty() && sacrifice.is_none() && !selection.sources.is_empty() {
            offers = self
                .player_views
                .prospective_payment_sources(engine, payment, &selection, source)?;
        }
        let mut matches = offers.into_iter();
        let Some(activation) = matches.next() else {
            self.stage(payment, selection);
            return Ok(ActionStatus::Rejected(
                "chosen object is not an available mana source".to_owned(),
            ));
        };
        // A source can pay again with another permanent, never with the same.
        if sacrifice.is_some() && selection.sources.contains(&activation) {
            self.stage(payment, selection);
            return Ok(ActionStatus::Rejected(
                "the permanent already pays for this mana".to_owned(),
            ));
        }
        if matches.next().is_some()
            || sacrifice.is_none()
                && selection
                    .sources
                    .iter()
                    .any(|chosen| chosen.source == source)
        {
            self.stage(payment, selection);
            return Err(ComplianceError::invalid(
                "payment source has an ambiguous mana choice",
            ));
        }
        selection.sources.push(activation);
        self.stage(payment, selection);
        Ok(ActionStatus::Suspended)
    }

    fn choose_resolution_payment(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::ChoosePaymentAction,
        pending: &vizier_magic::PendingObjectChoiceDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        let matches_pending = engine
            .pending_resolution_payment_decision()
            .is_some_and(|decision| decision.id == pending.id);
        if !matches_pending {
            return Err(ComplianceError::invalid(
                "payment action has no pending payment",
            ));
        }
        if !acts_for(engine, pending.authority, actor) {
            return Ok(ActionStatus::Rejected(
                "payment actor is not the decision authority".to_owned(),
            ));
        }
        let command = match action.choice.as_ref() {
            Some(proto::choose_payment_action::Choice::AutoPay(true)) => {
                let Some(command) = pending.choose(pending.source) else {
                    return Ok(ActionStatus::Rejected(
                        "resolution payment cannot be paid".to_owned(),
                    ));
                };
                command
            }
            Some(proto::choose_payment_action::Choice::Cancel(true)) => pending.cancel(),
            _ => {
                return Err(ComplianceError::invalid(
                    "resolution payment requires auto or cancel",
                ));
            }
        };
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("payment lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            command,
        )?;
        taken_over(engine, &outcome)
    }
}

/// The first unit of the payer's pool the payment may take one more mana
/// of kind `kind` from, from `source` when one is named, beyond the mana
/// `named` already.
fn floating_unit(
    engine: &MagicEngine,
    payer: vizier_core::PlayerId,
    kind: i32,
    source: Option<vizier_core::ObjectId>,
    named: &[u32],
) -> Option<u32> {
    use vizier_magic::state::ManaKind;
    let kind = match proto::ManaKind::try_from(kind).ok()? {
        proto::ManaKind::White => ManaKind::White,
        proto::ManaKind::Blue => ManaKind::Blue,
        proto::ManaKind::Black => ManaKind::Black,
        proto::ManaKind::Red => ManaKind::Red,
        proto::ManaKind::Green => ManaKind::Green,
        proto::ManaKind::Colorless => ManaKind::Colorless,
        _ => return None,
    };
    let pool = &engine.state().active_instance().players.get(&payer)?.mana;
    (0..pool.len())
        .filter_map(|index| u32::try_from(index).ok())
        .find(|unit| {
            pool.get(*unit as usize).is_some_and(|mana| {
                let taken = named.iter().filter(|chosen| *chosen == unit).count();
                i64::try_from(taken).is_ok_and(|taken| taken < mana.amount.get())
                    && mana.kind == kind
                    && source.is_none_or(|source| {
                        mana.source == vizier_magic::state::ObjectReference::Live(source)
                    })
            })
        })
}

/// Whether `action` is a payment action.
pub(super) fn action_pays(action: &proto::Action) -> bool {
    matches!(action.kind, Some(proto::action::Kind::ChoosePayment(_)))
}
