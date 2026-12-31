//! Phyrexian alternatives share the cost expander for spells and activations.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::in_flight::{InFlightStage, InFlightSubject};
use super::{MagicEngine, PaymentSelection};
use crate::state::{ManaRequirement, StackChoices};
use vizier_core::PlayerId;

type OptionCost = (
    Vec<ManaRequirement>,
    super::cost_increase::AppliedStaticCostModifiers,
    u32,
);

#[derive(Clone, Copy)]
pub(super) enum LifePayment {
    ManaFirst,
    LifeFirst,
    Exact(u32),
}
impl From<bool> for LifePayment {
    fn from(value: bool) -> Self {
        if value {
            Self::LifeFirst
        } else {
            Self::ManaFirst
        }
    }
}
impl From<u32> for LifePayment {
    fn from(value: u32) -> Self {
        Self::Exact(value)
    }
}
impl LifePayment {
    pub(super) const fn accepts(self, life: u32) -> bool {
        match self {
            Self::ManaFirst => true,
            Self::LifeFirst => life > 0,
            Self::Exact(amount) => amount > 0 && life == amount,
        }
    }
    pub(super) const fn prefers_life(self) -> bool {
        matches!(self, Self::LifeFirst | Self::Exact(_))
    }
}

impl MagicEngine {
    pub(super) fn select_activation_payment(
        &self,
        player: PlayerId,
        activation: super::AbilityActivation,
        choices: &StackChoices,
        pool: &[crate::state::ManaUnit],
        preference: LifePayment,
    ) -> Option<(
        Vec<ManaRequirement>,
        super::cost_increase::AppliedStaticCostModifiers,
        u32,
        super::mana::ManaPayment,
    )> {
        let subject = InFlightSubject::ActivatedAbility(activation);
        let options = if preference.prefers_life() {
            self.phyrexian_payment_options(subject, choices)?
                .into_iter()
                .rev()
                .filter(|(_, _, life)| preference.accepts(*life))
                .collect::<Vec<_>>()
        } else {
            self.requirements_options_with_static_modifiers(subject, choices)?
                .into_iter()
                .map(|(requirements, modifiers)| (requirements, modifiers, 0))
                .collect()
        };
        let permissions = self.mana_spend_permissions_for_subject(player, subject);
        options
            .into_iter()
            .find_map(|(requirements, modifiers, life)| {
                if !self.can_pay_subject_life(player, u64::from(life), subject) {
                    return None;
                }
                let payment = super::mana::spend_mana(
                    pool,
                    &requirements,
                    &self.mana_spend_kind_for_subject(subject),
                    &permissions,
                    self.unlimited_mana_for(player),
                )?;
                Some((requirements, modifiers, life, payment))
            })
    }

    /// Whether an activation cost holds a hybrid of generic and colored mana,
    /// as "{3} or {B}" does: two requirement lists, not one.
    pub(super) fn activation_has_generic_hybrid(
        &self,
        activation: super::AbilityActivation,
    ) -> bool {
        self.effective_activated_ability_definition(activation.source, activation.ability_ordinal)
            .and_then(|ability| ability.activation.as_ref()?.mana_cost)
            .and_then(|cost| self.pack.catalog().cost(cost))
            .is_some_and(|cost| {
                cost.symbols.iter().any(|symbol| {
                    matches!(symbol, vizier_content_magic::ManaSymbol::GenericHybrid(..))
                })
            })
    }

    pub(super) fn phyrexian_payment_options(
        &self,
        subject: InFlightSubject,
        choices: &StackChoices,
    ) -> Option<Vec<OptionCost>> {
        match subject {
            InFlightSubject::Cast(_) | InFlightSubject::CastBack(_) => {
                self.spell_payment_options_with_static_modifiers(subject, choices)
            }
            InFlightSubject::ActivatedAbility(activation) => {
                let ability = self.effective_activated_ability_definition(
                    activation.source,
                    activation.ability_ordinal,
                )?;
                let activation_cost = ability.activation.as_ref()?;
                let cost = if activation_cost.dynamic_mana_cost.is_some() {
                    self.activation_dynamic_mana_cost(activation.source, ability)?
                } else {
                    activation_cost.mana_cost?
                };
                let variables = if activation_cost.dynamic_mana_cost.is_some() {
                    std::collections::BTreeMap::from([(
                        crate::state::VariableId(0),
                        crate::state::GameInt::ZERO,
                    )])
                } else {
                    choices.variables.clone()
                };
                self.pack
                    .locked_cost_payment_options(cost, &variables)?
                    .into_iter()
                    .map(|mut option| {
                        let modifiers = self.apply_static_cost_modifiers(
                            subject,
                            choices,
                            &mut option.requirements,
                        )?;
                        Some((option.requirements, modifiers, option.life))
                    })
                    .collect()
            }
            InFlightSubject::SpecialAction(_)
            | InFlightSubject::ResolutionAbility(_)
            | InFlightSubject::ResolutionSpell(_)
            | InFlightSubject::CombatDeclaration
            | InFlightSubject::PlayLand(_)
            | InFlightSubject::TurnUntap(_)
            | InFlightSubject::CombatDamage
            | InFlightSubject::CombatDamageAssignment
            | InFlightSubject::ReturnEntry(_)
            | InFlightSubject::TurnBoundary
            | InFlightSubject::TriggerPlacement(_)
            | InFlightSubject::OpeningHand => None,
        }
    }

    /// A whole life payment with explicit mana bindings. Called on the independent
    /// recipient engine as well as on the host; it retains no host state.
    pub(super) fn phyrexian_payment_selections(
        &self,
        viewer: PlayerId,
    ) -> Option<Vec<PaymentSelection>> {
        if !self.pack.has_phyrexian_costs {
            return None;
        }
        let cursor = self.in_flight.as_ref()?;
        let InFlightStage::Payment(choices) = &cursor.stage else {
            return None;
        };
        if self.decision_authority(cursor.decision_player)? != viewer
            || !self.additional_costs_satisfied(cursor.decision_player, cursor.subject, choices)
        {
            return None;
        }
        // Reject subjects with zero life-payable options before expanding
        // static cost modifiers or scanning protected sources.
        let life_options = self.phyrexian_life_only_options(cursor.subject, choices)?;
        if life_options.is_empty() {
            return Some(Vec::new());
        }
        let protected = super::payment::payment_protected_sources(choices);
        let mut selections = Vec::new();
        for (requirements, _, life) in life_options.into_iter().rev() {
            if life == 0 || i64::from(life) > self.player(cursor.decision_player)?.life.get() {
                continue;
            }
            let Some(sources) = self.auto_pay_plan_for_subject_with_payment_selected_and_protected(
                cursor.decision_player,
                cursor.subject,
                &requirements,
                &cursor.activated_mana_abilities,
                &cursor.activated_special_mana,
                &protected,
            ) else {
                continue;
            };
            if self
                .life_after_mana_sources(cursor.decision_player, &sources)
                .is_none_or(|remaining| remaining < i64::from(life))
            {
                continue;
            }
            let mut quote = self.clone();
            if quote
                .choose_floating_for_auto_pay_cost(&sources, &requirements)
                .is_none()
            {
                continue;
            }
            let floating = quote.in_flight.as_ref()?.spent_floating.clone();
            selections.push(PaymentSelection {
                floating_assignments: Vec::new(),
                triggered_mana: cursor.source_mana_rewards.clone(),
                phyrexian_life: life,
                sources,
                special_sources: cursor.activated_special_mana.clone(),
                floating,
                sacrifices: Vec::new(),
                counters: Vec::new(),
            });
        }
        Some(selections)
    }

    /// Only the Phyrexian options that actually pay life (`life > 0`),
    /// avoiding static cost modifier evaluation for ordinary non-Phyrexian
    /// spells and abilities.
    pub(super) fn phyrexian_life_only_options(
        &self,
        subject: InFlightSubject,
        choices: &StackChoices,
    ) -> Option<Vec<OptionCost>> {
        match subject {
            InFlightSubject::Cast(_) | InFlightSubject::CastBack(_) => {
                let raw = self.spell_payment_options(subject, choices)?;
                if !raw.iter().any(|option| option.life > 0) {
                    return Some(Vec::new());
                }
                raw.into_iter()
                    .filter(|option| option.life > 0)
                    .map(|mut option| {
                        let modifiers = self.apply_static_cost_modifiers(
                            subject,
                            choices,
                            &mut option.requirements,
                        )?;
                        Some((option.requirements, modifiers, option.life))
                    })
                    .collect()
            }
            InFlightSubject::ActivatedAbility(activation) => {
                let ability = self.effective_activated_ability_definition(
                    activation.source,
                    activation.ability_ordinal,
                )?;
                let activation_cost = ability.activation.as_ref()?;
                let cost = if activation_cost.dynamic_mana_cost.is_some() {
                    self.activation_dynamic_mana_cost(activation.source, ability)?
                } else {
                    activation_cost.mana_cost?
                };
                if !self
                    .pack
                    .catalog()
                    .cost(cost)?
                    .symbols
                    .iter()
                    .any(|symbol| matches!(symbol, vizier_content_magic::ManaSymbol::Phyrexian(_)))
                {
                    return Some(Vec::new());
                }
                let variables = if activation_cost.dynamic_mana_cost.is_some() {
                    std::collections::BTreeMap::from([(
                        crate::state::VariableId(0),
                        crate::state::GameInt::ZERO,
                    )])
                } else {
                    choices.variables.clone()
                };
                self.pack
                    .locked_cost_payment_options(cost, &variables)?
                    .into_iter()
                    .filter(|option| option.life > 0)
                    .map(|mut option| {
                        let modifiers = self.apply_static_cost_modifiers(
                            subject,
                            choices,
                            &mut option.requirements,
                        )?;
                        Some((option.requirements, modifiers, option.life))
                    })
                    .collect()
            }
            InFlightSubject::SpecialAction(_)
            | InFlightSubject::ResolutionAbility(_)
            | InFlightSubject::ResolutionSpell(_)
            | InFlightSubject::CombatDeclaration
            | InFlightSubject::PlayLand(_)
            | InFlightSubject::TurnUntap(_)
            | InFlightSubject::CombatDamage
            | InFlightSubject::CombatDamageAssignment
            | InFlightSubject::ReturnEntry(_)
            | InFlightSubject::TurnBoundary
            | InFlightSubject::TriggerPlacement(_)
            | InFlightSubject::OpeningHand => None,
        }
    }
    pub(super) fn phyrexian_payment_selection(&self, viewer: PlayerId) -> Option<PaymentSelection> {
        self.phyrexian_payment_selections(viewer)?
            .into_iter()
            .next()
    }
}
