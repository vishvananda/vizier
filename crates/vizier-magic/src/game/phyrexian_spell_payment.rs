use vizier_core::{ObjectId, PlayerId};

use super::MagicEngine;
use super::mana::{ManaPayment, ManaSpendPermissions, spend_mana_with_assignments};
use super::payment_requirement::{scale_requirement, target_count};
use crate::state::{ManaRequirement, StackChoices, ZoneKind};

impl MagicEngine {
    #[inline(never)]
    pub(super) fn select_spell_payment(
        &self,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        player: PlayerId,
        (pool, permissions, assignments): (
            &[crate::state::ManaUnit],
            &ManaSpendPermissions,
            &[(usize, usize)],
        ),
        prefer_life: super::phyrexian_payment::LifePayment,
        assist: Option<&super::AssistProgress>,
    ) -> Option<(
        Vec<ManaRequirement>,
        super::cost_increase::AppliedStaticCostModifiers,
        u32,
        ManaPayment,
    )> {
        let mut options = self.spell_payment_options_with_static_modifiers(subject, choices)?;
        if prefer_life.prefers_life() {
            options.reverse();
            // At the same life, the fewer Phyrexian symbols stay first.
            options.sort_by_key(|(_, modifiers, life)| {
                (std::cmp::Reverse(*life), modifiers.phyrexian_life_symbols)
            });
        }
        options
            .into_iter()
            .find_map(|(requirements, modifiers, life)| {
                if !prefer_life.accepts(life)
                    || !self.can_pay_subject_life(player, u64::from(life), subject)
                {
                    return None;
                }
                let payment = spend_mana_with_assignments(
                    pool,
                    &super::payment::assist::residual(&requirements, assist)?,
                    &self.mana_spend_kind_as_elected(subject, choices),
                    permissions,
                    self.unlimited_mana_for(player),
                    assignments,
                )?;
                Some((requirements, modifiers, life, payment))
            })
    }

    /// Whether a spell is payable when life stands for some of its symbols
    /// (rules 107.4f and 601.2h). The mana-only options leave these out, so a
    /// value of X that only a life payment reaches is read here. It runs only
    /// after the mana-only options have failed.
    pub(super) fn payable_with_spell_life(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        covered: &dyn Fn(&[ManaRequirement]) -> bool,
    ) -> bool {
        matches!(
            subject,
            super::in_flight::InFlightSubject::Cast(_)
                | super::in_flight::InFlightSubject::CastBack(_)
        ) && self
            .spell_payment_options_with_static_modifiers(subject, choices)
            .is_some_and(|options| {
                options.iter().any(|(requirements, _, life)| {
                    *life > 0
                        && self.can_pay_subject_life(player, u64::from(*life), subject)
                        && covered(requirements)
                })
            })
    }

    pub(super) fn spell_payment_options_with_static_modifiers(
        &self,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Option<
        Vec<(
            Vec<ManaRequirement>,
            super::cost_increase::AppliedStaticCostModifiers,
            u32,
        )>,
    > {
        let mut options = self
            .spell_payment_options(subject, choices)?
            .into_iter()
            .map(|mut option| {
                let mut modifiers =
                    self.apply_static_cost_modifiers(subject, choices, &mut option.requirements)?;
                modifiers.phyrexian_life_symbols = option.phyrexian;
                let life = option.life.saturating_add(modifiers.additional_life);
                Some((option.requirements, modifiers, life))
            })
            .collect::<Option<Vec<_>>>()?;
        add_life_for_color(&mut options);
        Some(options)
    }

    pub(super) fn spell_requirements(
        &self,
        object: ObjectId,
        choices: &StackChoices,
    ) -> Option<Vec<ManaRequirement>> {
        self.spell_requirements_options_for_subject(
            super::in_flight::InFlightSubject::Cast(object),
            object,
            choices,
        )?
        .into_iter()
        .next()
    }

    pub(super) fn spell_requirements_options_for_subject(
        &self,
        subject: super::in_flight::InFlightSubject,
        _object: ObjectId,
        choices: &StackChoices,
    ) -> Option<Vec<Vec<ManaRequirement>>> {
        let mandatory_life = if choices.warped == crate::state::WarpCost::Paid {
            super::warp::cost(self, subject.object())?.1
        } else {
            super::play_grant::life_price(self, subject).unwrap_or(0)
        };
        // An offered cost has one way to pay, and its life is part of it
        // (rule 118.9).
        let offered = super::offered_cost::cost_of(&self.pack, choices).is_some();
        Some(
            self.spell_payment_options(subject, choices)?
                .into_iter()
                .filter(|option| offered || option.life == mandatory_life)
                .map(|option| option.requirements)
                .collect(),
        )
    }

    pub(super) fn spell_payment_options(
        &self,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Option<Vec<crate::cardpack::CostPaymentOption>> {
        let object = subject.object();
        let query = self.rules_query();
        let card = query.object(object)?;
        let card_like = card.representation.card_like()?;
        let definition = card_like.card_definition()?;
        let card_owner = query.owner(object)?;
        if matches!(subject, super::in_flight::InFlightSubject::Cast(_))
            && query.has_static_free_battlefield()
            && self.active_flow().stack.resolving.is_none()
            && card.location == query.location(ZoneKind::Hand, Some(card_owner))
            && card_like.copy.is_none()
            && card_like.face.face_down.is_none()
            && card
                .designations
                .iter()
                .all(|d| self.characteristic_rules.history_only(d.kind))
            && choices.has_no_cost_elections()
            && self.in_flight.as_ref().is_none_or(|cursor| {
                cursor.evaluation.is_none()
                    && match &cursor.stage {
                        super::in_flight::InFlightStage::Payment(stored)
                        | super::in_flight::InFlightStage::Targets {
                            choices: stored, ..
                        }
                        | super::in_flight::InFlightStage::Variables {
                            choices: stored, ..
                        } => stored.has_no_cost_elections(),
                        _ => true,
                    }
            })
            && self
                .pack
                .face_spell_info(card_like.face.face)
                .is_some_and(|info| info.has_simple_mana_cost)
        {
            return self
                .pack
                .locked_card_cost_payment_options(definition, &choices.variables);
        }
        self.spell_payment_options_slow(subject, choices, object, card, definition, card_owner)
    }

    #[cold]
    #[inline(never)]
    fn spell_payment_options_slow(
        &self,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        object: ObjectId,
        card: &crate::state::ObjectState,
        definition: vizier_content_magic::CardDefId,
        card_owner: PlayerId,
    ) -> Option<Vec<crate::cardpack::CostPaymentOption>> {
        let query = self.rules_query();
        // Gate permission lookups on the zone shared by all of their candidates.
        // A cast that an instruction offers uses no permission of the card.
        let offered =
            super::resolution_evaluation::draw_cast::request_player(self).is_some_and(|player| {
                super::resolution_evaluation::draw_cast::cast_context(self, object, player)
                    .is_some()
            });
        let in_graveyard =
            !offered && card.location == query.location(ZoneKind::Graveyard, Some(card_owner));
        let in_exile =
            !offered && query.optional_location(ZoneKind::Exile, None) == Some(card.location);
        if in_graveyard
            && super::warp::graveyard_allowed(self, object, card_owner)
            && choices.warped == crate::state::WarpCost::Unpaid
        {
            return None;
        }
        if in_graveyard
            && super::blitz::graveyard_allowed(self, object, card_owner)
            && choices.blitzed == crate::state::BlitzCost::Unpaid
            && !super::blitz::selected(self, object)
        {
            return None;
        }
        let overload = super::casting_form::selected_cost(self, subject, choices);
        if overload.is_some() && !super::casting_form::available(self, subject) {
            return None;
        }
        let options: Vec<_> = if let Some(offered) =
            super::play_grant::offered_price(self, object, &choices.variables)
        {
            offered?
        } else if in_exile
            && card.representation.card_like()?.face.face_down
                == Some(super::foretell::FORETOLD_LESS_TWO)
        {
            if !super::foretell::can_cast(self, object, card_owner) {
                return None;
            }
            // Reduce only the chosen face's locked mana cost. No unused
            // reduction carries into additional costs or later increases.
            let back = matches!(subject, super::in_flight::InFlightSubject::CastBack(_));
            let face = super::play_permission::announced_face(self, object, back)?;
            if self.pack.is_land_face(face) {
                return None;
            }
            let mut options = self
                .pack
                .locked_face_cost_payment_options(face, &choices.variables)?;
            for option in &mut options {
                super::cost_increase::reduce_generic_cost(&mut option.requirements, 2, 0)?;
            }
            options
        } else if let Some(life) = super::play_grant::life_price(self, subject) {
            vec![crate::cardpack::CostPaymentOption {
                requirements: Vec::new(),
                life,
                phyrexian: 0,
            }]
        } else if super::delayed_free_cast::waives_mana_cost(self, object, card_owner)
            || super::cascade::is_free_cast(self, object)
            || (in_exile && super::plot::can_cast(self, card_owner, object))
            || super::play_grant::free_subject(self, subject)
            || choices.collect_evidence().is_some()
        {
            vec![crate::cardpack::CostPaymentOption {
                requirements: Vec::new(),
                life: 0,
                phyrexian: 0,
            }]
        } else if choices.blitzed == crate::state::BlitzCost::Paid
            || super::blitz::selected(self, object)
        {
            super::blitz::can_elect(self, object, card_owner).then_some(())?;
            self.pack.locked_cost_payment_options(
                super::blitz::ability(self, object)?
                    .activation
                    .as_ref()?
                    .mana_cost?,
                &choices.variables,
            )?
        } else if in_exile && super::airbend::can_cast(self, object, card_owner) {
            vec![crate::cardpack::CostPaymentOption {
                requirements: vec![ManaRequirement::Generic(vizier_core::CheckedI64::new(2))],
                life: 0,
                phyrexian: 0,
            }]
        } else if super::offered_cost::cost_of(&self.pack, choices).is_some() {
            super::offered_cost::payment_options(self, card_owner, subject, choices)?
        } else if let Some(mana) = super::play_permission::price(
            self,
            object,
            matches!(subject, super::in_flight::InFlightSubject::CastBack(_)),
            choices,
        ) {
            vec![crate::cardpack::CostPaymentOption {
                requirements: super::offered_cost::requirements(mana),
                life: 0,
                phyrexian: 0,
            }]
        } else if super::web_slinging::elected(self, object, choices) {
            super::web_slinging::payment_options(self, object, choices)?
        } else if super::surge::elected(self, object, choices) {
            super::surge::payment_options(self, object, choices)?
        } else if super::prowl::elected(self, object, choices) {
            super::prowl::payment_options(self, object, choices)?
        } else if super::freerunning::elected(self, object, choices) {
            super::freerunning::payment_options(self, object, choices)?
        } else if super::spectacle::elected(self, object, choices) {
            super::spectacle::payment_options(self, object, choices)?
        } else if choices.dashed == crate::state::DashCost::Paid {
            if !super::dash::can_elect(self, object, card_owner) {
                return None;
            }
            self.pack.locked_cost_payment_options(
                super::dash::cost(self, object)?.0,
                &choices.variables,
            )?
        } else if choices.warped == crate::state::WarpCost::Paid {
            super::warp::payment_options(self, object, choices)?
        } else if let Some(cost) = overload {
            self.pack
                .locked_cost_payment_options(cost, &choices.variables)?
        } else if choices.sneak.is_some() || super::sneak::selected(self, object) {
            self.pack.locked_cost_payment_options(
                super::sneak::cost_id(self, object)?,
                &choices.variables,
            )?
        } else if choices.emerged.is_paid() {
            super::emerge::payment_options(self, object, choices)?
        } else if choices.evoked {
            self.pack.locked_cost_payment_options(
                super::evoke::cost_id(self, object)?,
                &choices.variables,
            )?
        } else if super::bestow::selected(self, object) {
            self.pack.locked_cost_payment_options(
                super::bestow::cost_id(self, object)?,
                &choices.variables,
            )?
        } else if matches!(subject, super::in_flight::InFlightSubject::CastBack(_))
            && super::disturb::can_cast(self, object, card_owner)
        {
            self.pack.locked_cost_payment_options(
                super::disturb::cost_id(self, object, card_owner)?,
                &choices.variables,
            )?
        } else if matches!(subject, super::in_flight::InFlightSubject::CastBack(_))
            && let Some(cost) = super::converted_cast::cost_id(self, object)
        {
            self.pack
                .locked_cost_payment_options(cost, &choices.variables)?
        } else if matches!(subject, super::in_flight::InFlightSubject::CastBack(_)) {
            self.pack.locked_face_cost_payment_options(
                self.pack.cast_back_face(definition)?,
                &choices.variables,
            )?
        } else if self.pack.has_mutate()
            && let Some(cost) = super::mutate::chosen_cost(self, object, choices)
        {
            self.pack
                .locked_cost_payment_options(cost, &choices.variables)?
        } else if let Some(cost) = self
            .pack
            .has_madness()
            .then(|| super::madness::cost_id(self, object, card_owner))
            .flatten()
            .or_else(|| {
                self.pack
                    .has_miracle()
                    .then(|| super::miracle::cost_id(self, object, card_owner))
                    .flatten()
            })
            .or_else(|| {
                // Jump-start, a discard permission and retrace pay the
                // mana cost, and a cast takes them first.
                if in_graveyard
                    && !super::graveyard_discard::any_discard_permission(self, object, card_owner)
                {
                    super::escape::cost_id(self, object, card_owner)
                        .or_else(|| super::mayhem::cost_id(self, object, card_owner))
                        .or_else(|| super::flashback::cost_id(self, object, card_owner))
                        .or_else(|| super::graveyard_power_cast::cost_id(self, object, card_owner))
                } else if in_exile {
                    super::foretell::cost_id(self, object, card_owner)
                } else {
                    None
                }
            })
        {
            self.pack
                .locked_cost_payment_options(cost, &choices.variables)?
        } else if self.chose_adventure_face(object) {
            let face = super::adventure_layout::spell_face(&self.pack, definition)?;
            self.pack
                .locked_face_cost_payment_options(face, &choices.variables)?
        } else if self.state.has_objects_with_designations()
            && let Some(face) = super::prepared::cast_face(query, object)
        {
            self.pack
                .locked_face_cost_payment_options(face, &choices.variables)?
        } else if self.pack.split_halves(definition).is_some() {
            self.pack.locked_face_cost_payment_options(
                self.selected_spell_face(object)?,
                &choices.variables,
            )?
        } else {
            self.pack
                .locked_card_cost_payment_options(definition, &choices.variables)?
        };
        self.add_elected_spell_surcharges(subject, object, definition, choices, options)
    }

    fn add_elected_spell_surcharges(
        &self,
        subject: super::in_flight::InFlightSubject,
        object: ObjectId,
        definition: vizier_content_magic::CardDefId,
        choices: &StackChoices,
        mut options: Vec<crate::cardpack::CostPaymentOption>,
    ) -> Option<Vec<crate::cardpack::CostPaymentOption>> {
        if let Some(cost) = super::entwine::selected_cost(self, subject, choices)
            .or_else(|| super::casting_branch::selected_cost(self, subject, choices))
        {
            let added = self
                .pack
                .locked_cost_payment_options(cost.mana_cost, &choices.variables)?;
            options = crate::cardpack::CostPaymentOption::combine(options, &added);
        }
        options = super::escalate::add_costs(self, subject, choices, options)?;
        options = super::spree::add_costs(self, subject, choices, options)?;
        if self.pack.has_splice() && choices.extras.is_some() {
            options = super::splice::add_costs(self, choices, options)?;
        }
        let waterbend = if self.pack.has_waterbend() {
            super::payment::waterbend::casting_cost_with(self, subject, Some(choices)).unwrap_or(0)
        } else {
            0
        };
        let surcharge = u32::from(super::additional_cost::behold::surcharge(
            self, subject, choices,
        )) + u32::from(super::additional_cost::sacrifice_or_pay::surcharge(
            self, subject, choices,
        )) + waterbend;
        if surcharge > 0 {
            for option in &mut options {
                option
                    .requirements
                    .push(ManaRequirement::Generic(vizier_core::CheckedI64::new(
                        i64::from(surcharge),
                    )));
            }
        }
        if let Some(mana) =
            super::additional_cost::sacrifice_or_pay::typed_surcharge(self, subject, choices)
        {
            let added = crate::CardPack::mana_expression_payment_options(mana, &choices.variables)?;
            options = crate::cardpack::CostPaymentOption::combine(options, &added);
        }
        options = super::replicate::add_costs(self, subject, choices, options)?;
        if choices.buyback_paid {
            let cost = self.buyback_cost(subject)?.mana_cost;
            let added = self
                .pack
                .locked_cost_payment_options(cost, &choices.variables)?;
            options = crate::cardpack::CostPaymentOption::combine(options, &added);
        }
        if choices.offspring == crate::state::OffspringCost::Paid {
            let added = crate::CardPack::mana_expression_payment_options(
                super::offspring::cost(self, object)?,
                &choices.variables,
            )?;
            options = crate::cardpack::CostPaymentOption::combine(options, &added);
        }
        options = self.add_kicker_costs(definition, choices, options)?;

        self.add_target_count_payment_cost(subject, choices, options)
    }

    /// Add each kicker that the caster elected (rule 702.33).
    fn add_kicker_costs(
        &self,
        definition: vizier_content_magic::CardDefId,
        choices: &StackChoices,
        mut options: Vec<crate::cardpack::CostPaymentOption>,
    ) -> Option<Vec<crate::cardpack::CostPaymentOption>> {
        if choices.second_kicker == crate::state::SecondKickerPayment::Paid {
            let second = self.pack.default_face(definition)?.kicker_cost?.second?;
            let added = self
                .pack
                .locked_cost_payment_options(second, &choices.variables)?;
            options = crate::cardpack::CostPaymentOption::combine(options, &added);
        }
        let first_kicks = choices.first_kicks();
        if first_kicks > 0 {
            let cost = self.pack.default_face(definition)?.kicker_cost?;
            let kicker_options = self
                .pack
                .locked_cost_payment_options(cost.mana_cost, &choices.variables)?;
            if (!cost.repeatable && first_kicks > 1)
                || first_kicks > u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
                || kicker_options
                    .len()
                    .checked_pow(first_kicks)?
                    .checked_mul(options.len())?
                    > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
            {
                return None;
            }
            options =
                crate::cardpack::CostPaymentOption::repeat(options, &kicker_options, first_kicks);
        }
        Some(options)
    }

    fn add_target_count_payment_cost(
        &self,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        mut options: Vec<crate::cardpack::CostPaymentOption>,
    ) -> Option<Vec<crate::cardpack::CostPaymentOption>> {
        let Some(ability) = self.ability_for_subject(subject) else {
            return Some(options);
        };
        let Some(increase) = &ability.target_count_cost_increase else {
            return Some(options);
        };
        let count = target_count(choices)?;
        let multiplier =
            i64::try_from(count.saturating_sub(usize::from(increase.free_targets))).ok()?;
        if multiplier == 0 {
            return Some(options);
        }
        let added = self
            .pack
            .locked_target_count_cost(ability, &choices.variables)?
            .into_iter()
            .map(|requirement| scale_requirement(requirement, multiplier))
            .collect::<Option<Vec<_>>>()?;
        for option in &mut options {
            option.requirements.extend_from_slice(&added);
        }
        Some(options)
    }
}

/// Each offer of life for a colored symbol adds the options that take it
/// (rule 601.2b). The options with less life stay first. An offer that finds
/// no symbol of its color adds nothing.
fn add_life_for_color(
    options: &mut Vec<(
        Vec<ManaRequirement>,
        super::cost_increase::AppliedStaticCostModifiers,
        u32,
    )>,
) {
    if options
        .first()
        .is_none_or(|(_, modifiers, _)| modifiers.life_for_color.is_empty())
    {
        return;
    }
    add_life_for_color_slow(options);
}

#[cold]
#[inline(never)]
fn add_life_for_color_slow(
    options: &mut Vec<(
        Vec<ManaRequirement>,
        super::cost_increase::AppliedStaticCostModifiers,
        u32,
    )>,
) {
    let Some(offers) = options
        .first()
        .map(|(_, modifiers, _)| modifiers.life_for_color.clone())
    else {
        return;
    };
    for (color, life) in offers {
        let mut taken = Vec::new();
        for (requirements, modifiers, paid) in options.iter() {
            for place in 0..requirements.len() {
                let Some(requirements) = without_unit(requirements, place, color) else {
                    continue;
                };
                let candidate = (requirements, modifiers.clone(), paid.saturating_add(life));
                let same = |option: &(Vec<ManaRequirement>, _, u32)| {
                    option.0 == candidate.0 && option.2 == candidate.2
                };
                // Of two ways to pay the same, the one that pays life for
                // fewer Phyrexian symbols is kept beside the other, so that
                // it comes first (rule 702.150a).
                if !taken.iter().any(same)
                    && !options.iter().any(|option| {
                        same(option)
                            && option.1.phyrexian_life_symbols <= candidate.1.phyrexian_life_symbols
                    })
                {
                    taken.push(candidate);
                }
            }
        }
        options.extend(taken);
    }
    options.sort_by_key(|option| (option.2, option.1.phyrexian_life_symbols));
}

/// The requirements with one unit less at `place`, when `color` can pay that
/// unit. The caster chooses `color` for a hybrid symbol before the reduction
/// (rules 601.2b and 118.7). A monocolored hybrid symbol is already a colored
/// requirement in the options that choose its color.
fn without_unit(
    requirements: &[ManaRequirement],
    place: usize,
    color: crate::state::Color,
) -> Option<Vec<ManaRequirement>> {
    let one_less = |amount: vizier_core::CheckedI64| {
        (amount.get() > 0).then(|| vizier_core::CheckedI64::new(amount.get() - 1))
    };
    let rest = match *requirements.get(place)? {
        ManaRequirement::Colored(found, amount) if found == color => {
            ManaRequirement::Colored(found, one_less(amount)?)
        }
        ManaRequirement::Hybrid(first, second, amount) if first == color || second == color => {
            ManaRequirement::Hybrid(first, second, one_less(amount)?)
        }
        ManaRequirement::Colored(..)
        | ManaRequirement::Hybrid(..)
        | ManaRequirement::Generic(_)
        | ManaRequirement::Colorless(_)
        | ManaRequirement::Snow(_) => return None,
    };
    let mut requirements = requirements.to_vec();
    if matches!(rest, ManaRequirement::Colored(_, amount) | ManaRequirement::Hybrid(_, _, amount) if amount.get() == 0)
    {
        requirements.remove(place);
    } else {
        requirements[place] = rest;
    }
    Some(requirements)
}
