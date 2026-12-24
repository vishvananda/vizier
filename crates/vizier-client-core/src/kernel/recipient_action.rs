//! Bind recipient search answers to the same public prompts as UI intentions.

use prost::Message;
use vizier_protocol::vizier::{analysis::v8 as action, mtg::v2 as mtg};

use super::{ClientKernel, KernelError, KernelOutput, ViewTransport};
use crate::intent::{BlockInput, CombatDamageInput, TargetInput, UiIntent};

mod choice;
mod payment;

const MAXIMUM_ACTION_BYTES: usize = 64 * 1024;
const MAXIMUM_ACTION_ITEMS: usize = 1_024;
const INVALID: KernelError = KernelError::InvalidRecipientAction;

#[derive(Clone)]
pub(super) struct ActionBinding {
    pub(super) delivery: u64,
    pub(super) viewer: u32,
    pub(super) offers: Vec<mtg::ActionOffer>,
    pub(super) decision: Option<mtg::TypedDecision>,
}

impl ClientKernel {
    /// Maps one canonical recipient-semantic action to the accepted view's
    /// public offer or prompt, then uses the ordinary client command path.
    ///
    /// `delivery` is the actual `AcceptedPlayerView` delivery, not a graph epoch.
    /// Search-only payment staging operations cannot become public commands;
    /// the caller must submit the complete `Pay` selection instead.
    ///
    /// # Errors
    /// Rejects legacy, expired, foreign, ambiguous, unoffered or noncanonical
    /// actions without advancing command IDs or protocol state.
    pub fn apply_recipient_action(
        &mut self,
        delivery: u64,
        bytes: &[u8],
    ) -> Result<KernelOutput, KernelError> {
        let binding = self.recipient_actions.as_ref().ok_or(INVALID)?;
        if self.view_transport != ViewTransport::PlayerView
            || binding.delivery != delivery
            || self.player_view_delivery()? != Some(delivery)
            || bytes.is_empty()
            || bytes.len() > MAXIMUM_ACTION_BYTES
        {
            return Err(INVALID);
        }
        let action = action::SimulationAction::decode(bytes).map_err(|_| INVALID)?;
        // Reject unknown/duplicate fields rather than silently changing a newer
        // action's meaning. Native search emits this canonical protobuf form.
        if action.player != binding.viewer || action.encode_to_vec() != bytes {
            return Err(INVALID);
        }
        let intent = binding.intent(action.kind.ok_or(INVALID)?, &self.model.battlefield)?;
        self.apply_intent(intent)
    }
}

impl ActionBinding {
    fn intent(
        &self,
        kind: action::simulation_action::Kind,
        battlefield: &[crate::model::RenderPermanent],
    ) -> Result<UiIntent, KernelError> {
        use action::simulation_action::Kind;
        use mtg::VisibleActionKind as Offer;
        match kind {
            Kind::PlayLand(source) => self.offered(Offer::PlayLand, |o| source_is(o, source)),
            Kind::Cast(source) => self.offered(Offer::CastSpell, |o| source_is(o, source)),
            Kind::PlayBackFace(source) => {
                self.offered(Offer::PlayBackFace, |o| source_is(o, source))
            }
            Kind::ActivateAbility(a) => self.offered(Offer::ActivateAbility, |o| {
                source_is(o, a.source) && o.ability_ordinal == Some(a.ordinal)
            }),
            Kind::ActivateMana(a) => self.offered(Offer::ActivateManaAbility, |o| {
                source_is(o, a.source)
                    && o.ability_ordinal == Some(a.ordinal)
                    && o.mana_kind == a.mana
                    && o.mana_combination == a.mana_combination
            }),
            Kind::ActivateSpecialMana(effect) => self.offered(Offer::TakeSpecialAction, |o| {
                effect != 0 && o.effect_handle == Some(effect)
            }),
            Kind::Pass(_) => self.offered(Offer::PassPriority, |_| true),
            Kind::ChooseStartingPlayer(on_play) => self.offered(
                if on_play {
                    Offer::PlayFirst
                } else {
                    Offer::DrawFirst
                },
                |_| true,
            ),
            Kind::Keep(_) => self.offered(Offer::KeepOpeningHand, |_| true),
            Kind::Mulligan(_) => self.offered(Offer::Mulligan, |_| true),
            Kind::Attack(a) => self.attack(a),
            Kind::Block(a) => self.block(a),
            Kind::Damage(a) => self.damage(a),
            other => self.choice(other, battlefield),
        }
    }

    fn offered(
        &self,
        kind: mtg::VisibleActionKind,
        matches: impl Fn(&mtg::ActionOffer) -> bool,
    ) -> Result<UiIntent, KernelError> {
        if self.decision.is_some() {
            return Err(INVALID);
        }
        let offer = unique(
            self.offers
                .iter()
                .filter(|o| o.kind == kind as i32 && matches(o)),
        )?;
        Ok(UiIntent::TakeAction {
            offer_id: offer.offer_id.as_ref().ok_or(INVALID)?.value,
            objects: vec![],
            player: None,
            blocks: vec![],
            bands: vec![],
            damage_assignments: vec![],
        })
    }

    fn attack(&self, action: action::AttackAction) -> Result<UiIntent, KernelError> {
        bounded(action.attackers.len())?;
        let mut intent = self.offered(mtg::VisibleActionKind::DeclareAttackers, |o| {
            action
                .attackers
                .iter()
                .all(|h| o.object_candidates.iter().any(|c| c.value == *h))
                && o.player_candidates
                    .iter()
                    .any(|p| p.value == action.defender)
        })?;
        if let UiIntent::TakeAction {
            objects, player, ..
        } = &mut intent
        {
            *objects = action.attackers;
            *player = Some(action.defender);
        }
        Ok(intent)
    }

    fn block(&self, action: action::BlockAction) -> Result<UiIntent, KernelError> {
        bounded(action.assignments.len())?;
        let mut intent = self.offered(mtg::VisibleActionKind::DeclareBlockers, |o| {
            action.assignments.iter().all(|a| {
                a.attacker != 0 && o.object_candidates.iter().any(|c| c.value == a.blocker)
            })
        })?;
        if let UiIntent::TakeAction { blocks, .. } = &mut intent {
            *blocks = action
                .assignments
                .into_iter()
                .map(|a| BlockInput {
                    blocker: a.blocker,
                    attacker: a.attacker,
                })
                .collect();
        }
        Ok(intent)
    }

    fn damage(&self, action: action::DamageAction) -> Result<UiIntent, KernelError> {
        bounded(action.assignments.len())?;
        // Each offered damage action belongs to one source. Do not accidentally
        // dispatch a rollout's aggregate division through the first offer.
        let mut intent = self.offered(mtg::VisibleActionKind::AssignCombatDamage, |o| {
            !action.assignments.is_empty()
                && action.assignments.iter().all(|a| source_is(o, a.source))
        })?;
        let assignments = action
            .assignments
            .into_iter()
            .map(|a| {
                if a.amount < 0 {
                    return Err(INVALID);
                }
                let recipient = match a.target.ok_or(INVALID)? {
                    action::damage_assignment::Target::Card(h) if h != 0 => TargetInput::Object(h),
                    action::damage_assignment::Target::Player(p) if p != 0 => {
                        TargetInput::Player(p)
                    }
                    _ => return Err(INVALID),
                };
                Ok(CombatDamageInput {
                    source: a.source,
                    recipient,
                    amount: a.amount,
                })
            })
            .collect::<Result<_, _>>()?;
        if let UiIntent::TakeAction {
            damage_assignments, ..
        } = &mut intent
        {
            *damage_assignments = assignments;
        }
        Ok(intent)
    }
}

fn source_is(offer: &mtg::ActionOffer, source: u64) -> bool {
    source != 0 && offer.source.as_ref().is_some_and(|s| s.value == source)
}

fn unique<T>(mut values: impl Iterator<Item = T>) -> Result<T, KernelError> {
    let first = values.next().ok_or(INVALID)?;
    if values.next().is_some() {
        Err(INVALID)
    } else {
        Ok(first)
    }
}

fn bounded(items: usize) -> Result<(), KernelError> {
    if items > MAXIMUM_ACTION_ITEMS {
        Err(INVALID)
    } else {
        Ok(())
    }
}
