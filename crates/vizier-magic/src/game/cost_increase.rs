use crate::state::MagicCost as _;
use vizier_content_magic::{
    AbilityTrait, ManaKind, ProgramId, StaticActivatedAbilityFilter,
    StaticActivatedAbilityTargetRelation, StaticCostModifier, StaticGenericCostModification,
    StaticObjectRelation, decode_static_cost_modifier,
};
use vizier_core::{ObjectId, PlayerId};

use super::MagicEngine;
use super::additional_cost::land_tax::LandSacrifices;
use super::in_flight::InFlightSubject;
use crate::state::{
    Color, CostAdjustment, GameInt, LockedCost, ManaRequirement, ObjectReference, ObjectRole,
    RulesSource, StackChoices, TargetGroup, TargetOccurrenceId, TargetRef, TargetSpecId,
    derive_characteristics_shared,
};

pub(super) type AppliedCostAdjustment = CostAdjustment;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct AppliedStaticCostModifiers {
    pub increases: Vec<AppliedCostAdjustment>,
    pub reductions: Vec<AppliedCostAdjustment>,
    pub land_sacrifices: LandSacrifices,
    /// Each colored symbol that a payment of life can take, with that life.
    pub life_for_color: Vec<(Color, u32)>,
    /// The Phyrexian symbols that the payment option pays with life.
    pub phyrexian_life_symbols: u32,
    /// The loyalty counters that the cost of a loyalty ability adds.
    pub loyalty_counters: u32,
    /// The life that rules add to the total cost (rule 118.8). Only the
    /// payment of a spell reads it.
    pub additional_life: u32,
}

#[derive(Clone, Copy)]
struct CostModifierChoices<'a> {
    selected: &'a StackChoices,
    targeting: Option<&'a StackChoices>,
}

/// The colored symbols that `modifier` lets a payment of life take, each with
/// that life. `None` is a modifier without such an offer.
fn life_for_colored(modifier: StaticCostModifier) -> Option<impl Iterator<Item = (Color, u32)>> {
    let StaticCostModifier::FilteredSpellAdjustment {
        colored: Some(colored),
        life: Some(life),
        ..
    } = modifier
    else {
        return None;
    };
    Some(
        [
            Color::White,
            Color::Blue,
            Color::Black,
            Color::Red,
            Color::Green,
        ]
        .into_iter()
        .zip(colored.units)
        .filter(|(_, units)| *units > 0)
        .map(move |(color, _)| (color, life)),
    )
}

/// What the matched modifiers do with life in place of mana.
#[derive(Default)]
struct LifeChanges {
    for_color: Vec<(Color, u32)>,
    additional: u32,
}

impl LifeChanges {
    /// Records a modifier that changes what a spell costs in life. Such a
    /// modifier changes no mana (rule 118.8).
    fn take(&mut self, modifier: StaticCostModifier) -> bool {
        if let StaticCostModifier::FilteredSpellAdjustment {
            increase: true,
            life: Some(life),
            ..
        } = modifier
        {
            self.additional = self.additional.saturating_add(life);
            return true;
        }
        let Some(offered) = life_for_colored(modifier) else {
            return false;
        };
        self.for_color.extend(offered);
        true
    }
}

impl AppliedStaticCostModifiers {
    pub(super) fn record_in(self, cost: &mut LockedCost) {
        cost.add_object_costs(self.land_sacrifices.count());
        cost.record_adjustments(vizier_engine::cost_adjustments::AppliedAdjustments {
            increases: self.increases,
            reductions: self.reductions,
        });
    }
}

struct CostAdjustmentHooks<'a> {
    engine: &'a MagicEngine,
    subject: InFlightSubject,
    caster: Option<PlayerId>,
    characteristics: &'a crate::state::CurrentCharacteristics,
    choices: &'a StackChoices,
    turn_up_keyword: Option<crate::state::RuleTag>,
    colored: Vec<(RulesSource, vizier_content_magic::ColoredCostReduction)>,
}
impl vizier_engine::cost_adjustments::AdjustmentHooks<ManaRequirement, RulesSource>
    for CostAdjustmentHooks<'_>
{
    fn before_reductions(
        &self,
        requirements: &mut Vec<ManaRequirement>,
    ) -> Option<Vec<CostAdjustment>> {
        let mut reductions = super::cost_colored::apply(requirements, &self.colored);
        if let InFlightSubject::ActivatedAbility(activation) = self.subject
            && self.turn_up_keyword.is_none()
        {
            let amount = self
                .engine
                .power_up_cost_reduction(activation, requirements)?;
            if amount > GameInt::ZERO {
                reductions.push(CostAdjustment {
                    source: RulesSource::Object(ObjectReference::Live(activation.source)),
                    amount,
                });
            }
        }
        reductions.extend(super::emerge::reduction(
            self.engine,
            self.subject,
            self.choices,
            requirements,
        )?);
        reductions.extend(super::graveyard_power_cast::reduction(
            self.engine,
            self.subject,
            self.choices,
            requirements,
        )?);
        Some(reductions)
    }
    fn after_reductions(
        &self,
        requirements: &mut Vec<ManaRequirement>,
    ) -> Option<Vec<CostAdjustment>> {
        if let InFlightSubject::Cast(spell) | InFlightSubject::CastBack(spell) = self.subject {
            self.engine.affinity_reductions(
                spell,
                self.caster.or(self.characteristics.controller)?,
                self.characteristics,
                requirements,
            )
        } else {
            Some(Vec::new())
        }
    }
}

/// The change of a mana cost. Loyalty counters are no mana.
fn adjustment(
    (source, modification): (RulesSource, StaticGenericCostModification),
) -> Option<vizier_engine::cost_adjustments::Adjustment<ManaRequirement, RulesSource>> {
    use vizier_engine::cost_adjustments::Adjustment;
    Some(match modification {
        StaticGenericCostModification::Increase(generic) => Adjustment::Increase {
            source,
            requirement: ManaRequirement::Generic(GameInt::new(i64::from(generic))),
        },
        StaticGenericCostModification::IncreaseColored { color, amount } => Adjustment::Increase {
            source,
            requirement: ManaRequirement::Colored(
                runtime_color(color),
                GameInt::new(i64::from(amount)),
            ),
        },
        StaticGenericCostModification::Reduce {
            amount,
            minimum_total_mana,
        } => Adjustment::Reduction {
            source,
            amount,
            minimum_total: minimum_total_mana,
        },
        StaticGenericCostModification::LoyaltyCounters(_) => return None,
    })
}

/// The loyalty counters that the changes add to a cost (rule 606.4).
fn added_loyalty_counters(changes: &[(RulesSource, StaticGenericCostModification)]) -> u32 {
    changes
        .iter()
        .filter_map(|(_, modification)| match modification {
            StaticGenericCostModification::LoyaltyCounters(counters) => Some(*counters),
            StaticGenericCostModification::Increase(_)
            | StaticGenericCostModification::IncreaseColored { .. }
            | StaticGenericCostModification::Reduce { .. } => None,
        })
        .fold(0_u32, u32::saturating_add)
}

/// A candidate alone is a complete answer only for this request shape.
fn one_unconstrained_required_target(groups: &[super::PendingTargetGroup]) -> bool {
    matches!(groups, [group]
        if group.minimum == 1 && group.maximum == 1
            && group.candidate_partitions.is_empty() && group.relations.is_empty())
}

impl MagicEngine {
    /// Cheap pre-check before enumerating legal target groups for targeted
    /// cost reductions: false when neither the subject itself nor any live
    /// static cost source can reduce the cost based on chosen targets.
    pub(super) fn may_have_targeted_cost_reduction(&self, subject: InFlightSubject) -> bool {
        !self.static_cost_source_candidates().is_empty()
            || super::cost_condition::has_targeted_reduction(self, subject)
    }

    pub(super) fn has_legal_targeted_cost_reduction(
        &self,
        subject: InFlightSubject,
        groups: &[super::PendingTargetGroup],
    ) -> bool {
        let Some(characteristics) = self.cost_modifier_subject_characteristics(subject) else {
            return false;
        };
        // A spell's own reduction can depend on the targets still to come.
        if super::cost_condition::can_offer(self, subject, self.cost_caster(subject), groups) {
            return true;
        }
        self.static_cost_source_candidates()
            .into_iter()
            .any(|source| {
                groups.iter().any(|group| {
                    group.legal_targets.iter().any(|target| {
                        // Only a single mandatory, unconstrained target is a
                        // complete selection on its own. Preserve the prior
                        // source-target probe for every other request.
                        let complete_single = one_unconstrained_required_target(groups)
                            && matches!(subject, InFlightSubject::ActivatedAbility(activation)
                                if self.effective_activated_ability_definition(
                                    activation.source, activation.ability_ordinal,
                                ).is_some_and(|ability| ability.traits.contains(&AbilityTrait::Equip)));
                        if !complete_single && *target != super::Target::Object(source) {
                            return false;
                        }
                        let choices = StackChoices {
                            target_groups: vec![TargetGroup {
                                occurrence: TargetOccurrenceId(u64::from(group.id)),
                                restriction: TargetSpecId(group.id),
                                targets: vec![super::resolve_targets::target_ref(*target)],
                            }],
                            ..StackChoices::default()
                        };
                        if *target != super::Target::Object(source) {
                            let actor = self.in_flight.as_ref()
                                .filter(|action| action.subject == subject)
                                .map(|action| action.meta.player)
                                .or_else(|| self.priority_holder());
                            let Some(actor) = actor else { return false; };
                            if !self.flagbearer_target_selection_is_legal(
                                subject, actor, actor, groups, &choices,
                            ).unwrap_or(false)
                                || self.validate_in_flight_choices(subject, actor, &choices).is_err()
                            {
                                return false;
                            }
                        }
                        let Ok(source_characteristics) = derive_characteristics_shared(
                            &self.state,
                            self.pack.catalog(),
                            &self.characteristic_rules,
                            source,
                        ) else {
                            return false;
                        };
                        source_characteristics
                            .abilities
                            .iter()
                            .filter_map(|ability| self.pack.catalog().ability(*ability))
                            .flat_map(|ability| ability.programs.continuous.iter())
                            .filter_map(|program| self.pack.catalog().program(*program))
                            .filter_map(|program| decode_static_cost_modifier(program).ok())
                            .any(|modifier| {
                                let targeted_reduction = match (subject, modifier) {
                            (
                                InFlightSubject::ActivatedAbility(_),
                                StaticCostModifier::ActivatedAbility {
                                    selector:
                                        vizier_content_magic::StaticActivatedAbilitySelector {
                                            target_relation:
                                                StaticActivatedAbilityTargetRelation::TargetsSource,
                                            ..
                                        },
                                    modification: StaticGenericCostModification::Reduce { .. },
                                },
                            ) => true,
                            (
                                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_),
                                StaticCostModifier::SpellTargetReduction { generic },
                            ) => generic > 0,
                            // An announced target can satisfy a filter independently
                            // of the source of the reduction.
                            (
                                InFlightSubject::ActivatedAbility(_),
                                StaticCostModifier::ActivationAdjustment {
                                    predicate,
                                    modification: StaticGenericCostModification::Reduce { .. },
                                    ..
                                },
                            )
                            | (
                                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_),
                                StaticCostModifier::FilteredSpellAdjustment {
                                    predicate,
                                    increase: false,
                                    ..
                                },
                            ) => predicate.is_some_and(vizier_content_magic::reads_targets),
                            _ => false,
                        };
                                // The adjustment names its payer.
                                let caster = matches!(
                                    modifier,
                                    StaticCostModifier::FilteredSpellAdjustment { .. }
                                )
                                .then(|| self.cost_caster(subject))
                                .flatten();
                                targeted_reduction
                                    && self.cost_modifier_matches(
                                        subject,
                                        &characteristics,
                                        source,
                                        modifier,
                                        caster,
                                        CostModifierChoices {
                                            selected: &choices,
                                            targeting: Some(&choices),
                                        },
                                    )
                            })
                    })
                })
            })
    }

    pub(super) fn static_sacrifice_count(&self, subject: InFlightSubject) -> usize {
        self.static_land_sacrifices(subject).count()
    }

    pub(super) fn static_land_sacrifices(&self, subject: InFlightSubject) -> LandSacrifices {
        if self.static_cost_source_candidates().is_empty() {
            return LandSacrifices::default();
        }
        let mut requirements = Vec::new();
        self.apply_static_cost_modifiers(subject, &StackChoices::default(), &mut requirements)
            .map_or_else(LandSacrifices::default, |modifiers| {
                modifiers.land_sacrifices
            })
    }

    pub(super) fn apply_static_cost_modifiers(
        &self,
        subject: InFlightSubject,
        choices: &StackChoices,
        requirements: &mut Vec<ManaRequirement>,
    ) -> Option<AppliedStaticCostModifiers> {
        let target_choices = super::cost_increase_targeting::subject_target_choices(
            self.in_flight.as_ref(),
            subject,
        )
        .or(Some(choices));
        self.apply_static_cost_modifiers_with_choices(
            subject,
            choices,
            requirements,
            target_choices,
        )
    }

    pub(super) fn apply_static_cost_modifiers_with_choices(
        &self,
        subject: InFlightSubject,
        choices: &StackChoices,
        requirements: &mut Vec<ManaRequirement>,
        target_choices: Option<&StackChoices>,
    ) -> Option<AppliedStaticCostModifiers> {
        let caster = self.cost_caster(subject);
        let stack_all_plain = self.stack_objects().iter().all(|&obj| {
            self.state.objects().get(obj).is_some_and(|st| {
                matches!(
                    st.role,
                    ObjectRole::StackAbility(_) | ObjectRole::InherentAbility(_)
                ) || st.representation.card_like().is_some_and(|card| {
                    card.copy.is_none()
                        && card.face.face_down.is_none()
                        && self
                            .pack
                            .face_spell_info(card.face.face)
                            .is_some_and(|info| info.is_plain_hand_spell)
                })
            })
        });
        if !self.pack.has_static_cost_modifiers()
            || (!crate::state::verifying_memos()
                && (self.rules_query().has_stable_battlefield()
                    || self.rules_query().has_static_free_battlefield())
                && self
                    .objects_in(self.location(crate::state::ZoneKind::Command, None))
                    .is_empty()
                && stack_all_plain)
        {
            return self.apply_static_cost_modifiers_from_sources_with_choices(
                subject,
                choices,
                requirements,
                &[],
                caster,
                target_choices,
            );
        }
        let sources = self.static_cost_source_candidates();
        self.apply_static_cost_modifiers_from_sources_with_choices(
            subject,
            choices,
            requirements,
            &sources,
            caster,
            target_choices,
        )
    }

    fn cost_caster(&self, subject: InFlightSubject) -> Option<PlayerId> {
        let (InFlightSubject::Cast(object) | InFlightSubject::CastBack(object)) = subject else {
            return None;
        };
        // Explicit casting contexts name the spell's caster even where a
        // different player controls the decision. A split-face preview uses
        // a cursor with its candidate face and caster.
        super::cascade::cast_controller(self, object)
            .or_else(|| super::delayed_free_cast::casting_player(self, subject))
            .or_else(|| {
                super::controlled_play::instruction_context(self, object)
                    .map(|context| context.player)
            })
            .or_else(|| {
                self.in_flight
                    .as_ref()
                    .filter(|action| action.subject == subject)
                    .map(|action| action.meta.player)
            })
            .or_else(|| {
                let state = self.state.objects().get(object)?;
                if matches!(state.role, ObjectRole::Spell(_)) {
                    self.controller(object)
                } else if self.in_flight.is_none() {
                    // A priority offer belongs to the player with priority;
                    // a card's old-zone controller is not its caster.
                    self.priority_holder()
                } else {
                    // A payment plan prices the other spells of a hand: its
                    // player casts them.
                    self.owner(object).filter(|owner| {
                        state.location == self.location(crate::state::ZoneKind::Hand, Some(*owner))
                    })
                }
            })
    }

    pub(super) fn apply_static_cost_modifiers_from_sources(
        &self,
        subject: InFlightSubject,
        choices: &StackChoices,
        requirements: &mut Vec<ManaRequirement>,
        sources: &[ObjectId],
        caster: Option<PlayerId>,
    ) -> Option<AppliedStaticCostModifiers> {
        self.apply_static_cost_modifiers_from_sources_with_choices(
            subject,
            choices,
            requirements,
            sources,
            caster,
            None,
        )
    }

    pub(super) fn apply_static_cost_modifiers_from_sources_with_choices(
        &self,
        subject: InFlightSubject,
        choices: &StackChoices,
        requirements: &mut Vec<ManaRequirement>,
        sources: &[ObjectId],
        caster: Option<PlayerId>,
        target_choices: Option<&StackChoices>,
    ) -> Option<AppliedStaticCostModifiers> {
        if sources.is_empty()
            && let InFlightSubject::Cast(object) = subject
            && caster.is_some()
            && choices.emerged == crate::state::EmergeCost::Unpaid
            && choices.ordered_objects.is_empty()
            && self
                .in_flight
                .as_ref()
                .is_none_or(|action| action.cast_face.is_none())
            && let Some(row) = self.state.objects().get(object)
            && row.game == self.state.active_game_id()
            && row.designations.is_empty()
            && let Some(card) = row.representation.card_like()
            && card.copy.is_none()
            && card.face.face_down.is_none()
            && let Some(face_info) = self.pack.face_spell_info(card.face.face)
            && !face_info.is_split
            && !face_info.has_adventure
            && !face_info.has_self_cost_modifier
            && !face_info.has_affinity_or_undaunted
            && !face_info.has_counted_additional_cost
            && (self.rules_query().has_static_free_battlefield()
                || (!self.rules_query().has_effects()
                    && !self.pack.has_standing_spell_rules()
                    && self
                        .state
                        .has_no_static_characteristic_sources(
                            self.state.active_game_id(),
                            self.pack.catalog(),
                            &self.characteristic_rules,
                        )
                        .is_ok_and(|none| none)))
            && self
                .state
                .active_instance()
                .regions
                .get(row.location.region)
                .is_some_and(|region| region.kind != crate::state::ZoneKind::Command)
        {
            if crate::state::verifying_memos() {
                assert_eq!(
                    self.apply_static_cost_modifiers_slow(
                        subject,
                        choices,
                        &mut requirements.clone(),
                        sources,
                        caster,
                        target_choices,
                    ),
                    Some(AppliedStaticCostModifiers::default()),
                    "a spell that nothing changes keeps its printed cost",
                );
            }
            return Some(AppliedStaticCostModifiers::default());
        }
        if sources.is_empty()
            && let InFlightSubject::ActivatedAbility(activation) = subject
            && choices.ordered_objects.is_empty()
            && self.rules_query().has_static_free_battlefield()
            && let Some((face, _)) = self.rules_query().plain_static_free_face(activation.source)
            && self
                .pack
                .face_spell_info(face.id)
                .is_some_and(|info| info.has_distinct_printed_ordinals)
            && let Some(ability) = self.effective_activated_ability_definition(
                activation.source,
                activation.ability_ordinal,
            )
            && ability.activation.as_ref().is_some_and(|def| {
                def.cost_adjustment.is_none()
                    && def.tracking != vizier_content_magic::ActivationTracking::PowerUp
            })
            && ability.target_count_cost_increase.is_none()
        {
            if crate::state::verifying_memos() {
                assert_eq!(
                    self.apply_static_cost_modifiers_slow(
                        subject,
                        choices,
                        &mut requirements.clone(),
                        sources,
                        caster,
                        target_choices,
                    ),
                    Some(AppliedStaticCostModifiers::default()),
                    "a plain static-free activated ability keeps its printed cost",
                );
            }
            return Some(AppliedStaticCostModifiers::default());
        }
        self.apply_static_cost_modifiers_slow(
            subject,
            choices,
            requirements,
            sources,
            caster,
            target_choices,
        )
    }

    #[cold]
    #[inline(never)]
    fn apply_static_cost_modifiers_slow(
        &self,
        subject: InFlightSubject,
        choices: &StackChoices,
        requirements: &mut Vec<ManaRequirement>,
        sources: &[ObjectId],
        caster: Option<PlayerId>,
        target_choices: Option<&StackChoices>,
    ) -> Option<AppliedStaticCostModifiers> {
        let Some(subject_characteristics) = self.cost_modifier_subject_characteristics(subject)
        else {
            return match subject {
                InFlightSubject::Cast(_)
                | InFlightSubject::CastBack(_)
                | InFlightSubject::ActivatedAbility(_) => None,
                _ => Some(AppliedStaticCostModifiers::default()),
            };
        };
        let self_source = super::cost_raid::source(self, subject, &subject_characteristics);
        let mut matched = Vec::new();
        let mut colored_reductions = Vec::new();
        let mut life = LifeChanges::default();
        let mut nonmana_activation_floor = false;
        let mut land_sacrifices = LandSacrifices::default();
        let turn_up_keyword = match subject {
            InFlightSubject::ActivatedAbility(activation) => {
                super::morph::turn_up_keyword(self, activation)
            }
            _ => None,
        };
        for source in sources
            .iter()
            .copied()
            .chain(self_source.filter(|source| !sources.contains(source)))
        {
            let derived;
            let emblem_abilities = self.emblem_abilities(source);
            let (ability_ids, text_substitutions): (
                &[vizier_content_magic::AbilityDefId],
                &[crate::state::TextWordSubstitution],
            ) = if let Some(emblem_abilities) = emblem_abilities {
                (emblem_abilities, &[])
            } else {
                let Ok(characteristics) = derive_characteristics_shared(
                    &self.state,
                    self.pack.catalog(),
                    &self.characteristic_rules,
                    source,
                ) else {
                    continue;
                };
                derived = characteristics;
                (&derived.abilities, &derived.text_substitutions)
            };
            let Some(instances) =
                self.cost_modifier_instances(source, ability_ids, emblem_abilities.is_some())
            else {
                continue;
            };
            for (modifier, condition) in instances
                .into_iter()
                .flat_map(|ability| {
                    ability
                        .programs
                        .continuous
                        .iter()
                        .map(|program| (*program, ability.programs.condition))
                })
                .filter_map(|(program, condition)| {
                    let program = self.pack.catalog().program(program)?;
                    Some((decode_static_cost_modifier(program).ok()?, condition))
                })
                .map(|(modifier, condition)| {
                    (
                        super::text_words::static_cost_modifier(modifier, text_substitutions),
                        condition,
                    )
                })
            {
                if (sources.contains(&source)
                    || matches!(
                        modifier,
                        StaticCostModifier::SelfSpellReductionByCount { .. }
                            | StaticCostModifier::SelfSpellReductionIfBargained { .. }
                            | StaticCostModifier::SelfSpellReductionIfControllerAttacked { .. }
                            | StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature { .. }
                            | StaticCostModifier::SelfSpellReductionIfControlsSubtype { .. }
                            | StaticCostModifier::SelfSpellReductionIfOpponentCounters { .. }
                            | StaticCostModifier::SelfSpellReductionIfCondition { .. }
                            | StaticCostModifier::SelfSpellReductionIfTargetMatches { .. }
                            | StaticCostModifier::SelfSpellIncreaseIfTargetMatches { .. }
                    ))
                    && match turn_up_keyword {
                        Some(super::morph::MORPH_FACE_DOWN) => {
                            matches!(modifier, StaticCostModifier::MorphCostIncrease { .. })
                        }
                        Some(_) => false,
                        // A condition program that faults prices nothing.
                        None if super::cost_condition::is_conditional(modifier) => {
                            super::cost_condition::matches(
                                self, subject, source, modifier, condition, caster, choices,
                            )?
                        }
                        None => {
                            self.cost_modifier_matches(
                                subject,
                                &subject_characteristics,
                                source,
                                modifier,
                                caster,
                                CostModifierChoices {
                                    selected: choices,
                                    targeting: target_choices,
                                },
                            ) && (counted_adjustment(modifier)
                                // Its condition program is the count.
                                || self
                                    .rules_query()
                                    .static_guard_holds(source, condition)
                                    .ok()?)
                        }
                    }
                {
                    if life.take(modifier) {
                        continue;
                    }
                    if let Some(colored) = super::cost_count::colored_units(
                        self,
                        modifier,
                        condition,
                        caster,
                        subject.object_opt(),
                    )? {
                        colored_reductions
                            .push((RulesSource::Object(ObjectReference::Live(source)), colored));
                    }
                    nonmana_activation_floor |= matches!(
                        modifier,
                        StaticCostModifier::ControllerNonmanaActivationReduction { .. }
                    );
                    match modifier {
                        StaticCostModifier::SpellChosenColorReduction { generic } => {
                            // The selected face supplies its own colors. Lock the
                            // reduction before paying any costs (rule 601.2f).
                            let count = super::chosen_color_mana::matching(
                                self.rules_query(),
                                &ObjectReference::Live(source),
                                subject_characteristics.colors,
                            )?;
                            if count > 0 {
                                matched.push((
                                    RulesSource::Object(ObjectReference::Live(source)),
                                    StaticGenericCostModification::Reduce {
                                        amount: generic.saturating_mul(count),
                                        minimum_total_mana: 0,
                                    },
                                ));
                            }
                        }
                        StaticCostModifier::SpellSacrificeSwampPerBlackManaSymbol
                        | StaticCostModifier::ActivatedAbilitySacrificeSwampPerBlackManaSymbol => {
                            let (land, color) =
                                super::additional_cost::land_tax::words(text_substitutions);
                            let count = self.cost_mana_symbol_count(subject, color)?;
                            land_sacrifices.add(land, count)?;
                        }
                        _ => matched.push((
                            RulesSource::Object(ObjectReference::Live(source)),
                            self.generic_modification(
                                modifier, condition, caster, source, subject,
                            )?,
                        )),
                    }
                }
            }
        }

        if let InFlightSubject::ActivatedAbility(activation) = subject
            && turn_up_keyword.is_none()
        {
            let (changes, colored) = self.activation_cost_adjustment(activation, choices)?;
            matched.extend(changes);
            colored_reductions.extend(colored);
        }

        super::spell_change::cost_modifications(
            self,
            subject,
            &subject_characteristics,
            caster,
            choices,
            &mut matched,
        )?;

        let loyalty_counters = added_loyalty_counters(&matched);
        let mut adjustments = matched
            .into_iter()
            .filter_map(adjustment)
            .collect::<Vec<_>>();
        let commander_tax = super::commander_cast::tax(self, subject, caster);
        if commander_tax > GameInt::ZERO {
            adjustments.insert(
                0,
                vizier_engine::cost_adjustments::Adjustment::Increase {
                    source: RulesSource::Rule(crate::state::commander::COMMANDER_TAX_RULE),
                    requirement: ManaRequirement::Generic(commander_tax),
                },
            );
        }
        adjustments.extend(self.perpetual_cost_adjustment(subject));
        adjustments.extend(self.counted_cost_reduction(subject, choices));
        let hooks = CostAdjustmentHooks {
            engine: self,
            subject,
            caster,
            characteristics: &subject_characteristics,
            choices,
            turn_up_keyword,
            colored: colored_reductions,
        };
        let applied = if nonmana_activation_floor {
            vizier_engine::cost_adjustments::apply_with_floor_first(
                requirements,
                &adjustments,
                &hooks,
            )
        } else {
            vizier_engine::cost_adjustments::apply(requirements, &adjustments, &hooks)
        }?;
        Some(AppliedStaticCostModifiers {
            land_sacrifices,
            life_for_color: life.for_color,
            phyrexian_life_symbols: 0,
            loyalty_counters,
            additional_life: life.additional,
            increases: applied.increases,
            reductions: applied.reductions,
        })
    }

    /// The generic mana that one matched modifier adds or takes off, with
    /// the number that it counts.
    fn generic_modification(
        &self,
        modifier: StaticCostModifier<'_>,
        condition: Option<ProgramId>,
        caster: Option<PlayerId>,
        source: ObjectId,
        subject: InFlightSubject,
    ) -> Option<StaticGenericCostModification> {
        if let StaticCostModifier::SpellGraveyardNameReduction { generic } = modifier {
            let (InFlightSubject::Cast(spell) | InFlightSubject::CastBack(spell)) = subject else {
                return None;
            };
            return Some(StaticGenericCostModification::Reduce {
                amount: self.graveyard_name_reduction(subject, spell, caster?, generic)?,
                minimum_total_mana: 0,
            });
        }
        if modifier == StaticCostModifier::CommanderSpellReductionPerCast {
            return Some(StaticGenericCostModification::Reduce {
                amount: super::commander_cast::casts(self, subject.object_opt()?)?,
                minimum_total_mana: 0,
            });
        }
        if let StaticCostModifier::SelfSpellReductionByCount {
            generic, register, ..
        } = modifier
        {
            return super::cost_count::modification(
                self, generic, register, condition?, caster?, source,
            );
        }
        if let StaticCostModifier::FilteredSpellAdjustment {
            generic,
            increase,
            count: Some(register),
            ..
        } = modifier
        {
            return super::cost_count::adjustment(
                self,
                generic,
                increase,
                register,
                condition?,
                source,
                subject.object_opt()?,
            );
        }
        if let StaticCostModifier::ActivationAdjustment {
            modification: StaticGenericCostModification::Reduce { amount, .. },
            count: Some(register),
            ..
        } = modifier
        {
            return super::cost_count::activation_reduction(
                self, amount, register, condition?, source,
            );
        }
        Some(cost_modification(modifier))
    }

    /// Count each matching graveyard card once. A preview can price a card
    /// before the zone move, but the card being cast is already on the stack
    /// for purposes of determining the cost (rule 601.2a).
    fn graveyard_name_reduction(
        &self,
        subject: InFlightSubject,
        spell: ObjectId,
        caster: PlayerId,
        generic: u32,
    ) -> Option<u32> {
        let query = self.rules_query();
        let chosen = super::cost_spell_filter::chosen_face(self, subject, spell);
        let state = self.state.objects().get(spell)?;
        let names = if let Some(face) = chosen {
            let definition = self.card_definition(spell)?;
            if self.pack.fused_face(definition) == Some(face) {
                let halves = self.pack.split_halves(definition)?;
                [
                    Some(self.pack.catalog().face(halves[0])?.name),
                    Some(self.pack.catalog().face(halves[1])?.name),
                ]
            } else {
                [Some(self.pack.catalog().face(face)?.name), None]
            }
        } else {
            // Before a split face is selected, its two names are not the
            // name of either individual spell. Do not quote a guessed price.
            if matches!(state.role, ObjectRole::ZoneCard)
                && self
                    .card_definition(spell)
                    .is_some_and(|id| self.pack.split_halves(id).is_some())
            {
                return None;
            }
            query.object_card_names(&ObjectReference::Live(spell))?
        };
        let location = self.location(crate::state::ZoneKind::Graveyard, Some(caster));
        let mut count = 0_u32;
        for object in self.objects_in(location).iter().copied() {
            if object == spell {
                continue;
            }
            let card = self.state.objects().get(object)?;
            if !matches!(card.role, ObjectRole::ZoneCard) {
                continue;
            }
            let other = query.object_card_names(&ObjectReference::Live(object))?;
            if shares_name(&names, &other) {
                count = count.saturating_add(1);
            }
        }
        Some(generic.saturating_mul(count))
    }

    /// What the objects of a counted additional cost take off the total cost
    /// of their spell, once their number is announced.
    fn counted_cost_reduction(
        &self,
        subject: InFlightSubject,
        choices: &StackChoices,
    ) -> Option<vizier_engine::cost_adjustments::Adjustment<ManaRequirement, RulesSource>> {
        let (InFlightSubject::Cast(object) | InFlightSubject::CastBack(object)) = subject else {
            return None;
        };
        Some(vizier_engine::cost_adjustments::Adjustment::Reduction {
            source: RulesSource::Object(ObjectReference::Live(object)),
            amount: super::additional_cost::counted::reduction(self, subject, choices)?,
            minimum_total: 0,
        })
    }

    /// What the card of a spell costs more or less by its own perpetual
    /// record. It is one row of one object. The source is the record's rule:
    /// the card that was cast is a hidden incarnation to other players, and
    /// a locked cost must not name it.
    fn perpetual_cost_adjustment(
        &self,
        subject: InFlightSubject,
    ) -> Option<vizier_engine::cost_adjustments::Adjustment<ManaRequirement, RulesSource>> {
        use vizier_engine::cost_adjustments::Adjustment;
        let (InFlightSubject::Cast(object) | InFlightSubject::CastBack(object)) = subject else {
            return None;
        };
        let amount =
            crate::state::perpetual::generic_cost(&self.state.objects().get(object)?.designations);
        let source = RulesSource::Rule(crate::state::perpetual::RULE);
        if amount > GameInt::ZERO {
            return Some(Adjustment::Increase {
                source,
                requirement: ManaRequirement::Generic(amount),
            });
        }
        (amount < GameInt::ZERO).then(|| Adjustment::Reduction {
            source,
            amount: u32::try_from(amount.get().unsigned_abs()).unwrap_or(u32::MAX),
            minimum_total: 0,
        })
    }

    fn cost_modifier_subject_characteristics(
        &self,
        subject: InFlightSubject,
    ) -> Option<std::sync::Arc<crate::state::CurrentCharacteristics>> {
        Some(match subject {
            InFlightSubject::Cast(object) | InFlightSubject::CastBack(object) => {
                let card = derive_characteristics_shared(
                    &self.state,
                    self.pack.catalog(),
                    &self.characteristic_rules,
                    object,
                )
                .ok()?;
                // A half, an Adventure and a back face have their own
                // characteristics (rules 709.3b, 715.3b and 712.8c).
                let Some(face_id) = super::cost_spell_filter::chosen_face(self, subject, object)
                else {
                    return (!matches!(subject, InFlightSubject::CastBack(_))).then_some(card);
                };
                let mut current = (*card).clone();
                let face = self.pack.catalog().face(face_id)?;
                current.name = face.name;
                current.colors = face.colors;
                current.type_line = face.type_line.clone();
                current.abilities.clear();
                current.abilities.extend_from_slice(&face.abilities);
                current.keywords.clear();
                current.keywords.extend_from_slice(&face.keywords);
                // The other face can have a different type-defining ability.
                vizier_content_magic::apply_changeling(
                    self.pack.catalog(),
                    &mut current.type_line,
                    &current.keywords,
                );
                vizier_content_magic::apply_defined_subtypes(
                    self.pack.catalog(),
                    &face.abilities,
                    &mut current.type_line,
                );
                std::sync::Arc::new(current)
            }
            // An emblem has its abilities and no characteristic.
            InFlightSubject::ActivatedAbility(activation) => {
                match self.emblem_source(activation.source) {
                    Some(emblem) => std::sync::Arc::new(emblem),
                    None => derive_characteristics_shared(
                        &self.state,
                        self.pack.catalog(),
                        &self.characteristic_rules,
                        activation.source,
                    )
                    .ok()?,
                }
            }
            _ => return None,
        })
    }

    pub(super) fn static_cost_source_candidates(&self) -> Vec<ObjectId> {
        if let Some(sources) = super::payment_memo::static_cost_sources(&self.state) {
            if crate::state::verifying_memos() {
                crate::state::check_memo(
                    "static cost sources",
                    &sources,
                    &self.static_cost_source_candidates_uncached(),
                );
            }
            return sources;
        }
        let sources = self.static_cost_source_candidates_uncached();
        super::payment_memo::remember_static_cost_sources(&self.state, &sources);
        sources
    }

    fn static_cost_source_candidates_uncached(&self) -> Vec<ObjectId> {
        if !self.pack.has_static_cost_modifiers() {
            return Vec::new();
        }
        let mut command_sources = self.command_static_cost_sources();
        command_sources.extend(super::cost_stack_sources::sources(self));
        // These two speak for the battlefield. A card in the command zone or a
        // spell on the stack can still change a cost.
        if !crate::state::verifying_memos()
            && (self.rules_query().has_static_free_battlefield()
                || self.rules_query().has_stable_battlefield())
        {
            return command_sources;
        }
        let mut candidates = self.static_ability_source_candidates(|ability| {
            ability
                .programs
                .continuous
                .iter()
                .filter_map(|program| self.pack.catalog().program(*program))
                .any(|program| decode_static_cost_modifier(program).is_ok())
        });
        // A face-up plane or scheme is a candidate of both scans, and each
        // source changes a cost once (rule 601.2f). The command zone holds
        // few sources.
        candidates
            .sources
            .retain(|source| !command_sources.contains(source));
        candidates.sources.extend(command_sources);
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_static_cost_source_query(
            candidates.objects_scanned,
            candidates.sources.len(),
            candidates.grant_fallback,
        );
        candidates.sources
    }

    fn cost_modifier_instances(
        &self,
        source: ObjectId,
        ability_ids: &[vizier_content_magic::AbilityDefId],
        emblem: bool,
    ) -> Option<Vec<&vizier_content_magic::AbilityDefinition>> {
        // Each instance of a granted cost rule changes the cost once more.
        // An emblem's abilities never change (rule 114.5).
        let in_command_zone = self.state.objects().get(source).is_some_and(|object| {
            matches!(object.role, ObjectRole::ZoneCard)
                && object.location == self.location(crate::state::ZoneKind::Command, None)
        });
        let on_stack = super::cost_stack_sources::is_on_stack(self, source);
        let has_modifier = |ability: &vizier_content_magic::AbilityDefinition| {
            (!in_command_zone
                || ability
                    .active_zones
                    .zones
                    .contains(&vizier_content_magic::AbilityZone::Command))
                && super::cost_stack_sources::functions(ability, on_stack)
                && ability
                    .programs
                    .continuous
                    .iter()
                    .filter_map(|program| self.pack.catalog().program(*program))
                    .any(|program| decode_static_cost_modifier(program).is_ok())
        };
        if emblem || in_command_zone {
            Some(
                ability_ids
                    .iter()
                    .filter_map(|id| self.pack.catalog().ability(*id))
                    .filter(|ability| has_modifier(ability))
                    .collect(),
            )
        } else {
            self.rules_query()
                .ability_instances(source, ability_ids, has_modifier)
                .ok()
        }
    }

    fn emblem_abilities(&self, source: ObjectId) -> Option<&[vizier_content_magic::AbilityDefId]> {
        let object = self.state.objects().get(source)?;
        let crate::state::Representation::Emblem { definition, .. } = &object.representation else {
            return None;
        };
        crate::state::emblem::ability_face(self.pack.catalog(), *definition)
            .map(|face| face.abilities.as_slice())
    }

    /// The player who controls a cost-modifier source, or the owner of a card
    /// whose ability functions in the command zone (rule 109.4a).
    pub(super) fn cost_source_controller(&self, source: ObjectId) -> Option<PlayerId> {
        let object = self.state.objects().get(source)?;
        if matches!(object.role, ObjectRole::ZoneCard)
            && object.location == self.location(crate::state::ZoneKind::Command, None)
        {
            return self.owner(source);
        }
        self.controller(source)
    }

    fn command_static_cost_sources(&self) -> Vec<ObjectId> {
        let command = self.location(crate::state::ZoneKind::Command, None);
        let mut sources = Vec::new();
        for source in self.objects_in(command).iter().copied() {
            if let Some(abilities) = self.emblem_abilities(source) {
                if abilities
                    .iter()
                    .filter_map(|ability| self.pack.catalog().ability(*ability))
                    .flat_map(|ability| ability.programs.continuous.iter())
                    .filter_map(|program| self.pack.catalog().program(*program))
                    .any(|program| decode_static_cost_modifier(program).is_ok())
                {
                    sources.push(source);
                }
                continue;
            }
            let Some(object) = self.state.objects().get(source) else {
                continue;
            };
            if !matches!(object.role, ObjectRole::ZoneCard) {
                continue;
            }
            let Ok(characteristics) = derive_characteristics_shared(
                &self.state,
                self.pack.catalog(),
                &self.characteristic_rules,
                source,
            ) else {
                continue;
            };
            if characteristics
                .abilities
                .iter()
                .filter_map(|ability| self.pack.catalog().ability(*ability))
                .filter(|ability| {
                    ability
                        .active_zones
                        .zones
                        .contains(&vizier_content_magic::AbilityZone::Command)
                })
                .flat_map(|ability| ability.programs.continuous.iter())
                .filter_map(|program| self.pack.catalog().program(*program))
                .any(|program| decode_static_cost_modifier(program).is_ok())
            {
                sources.push(source);
            }
        }
        sources
    }

    /// Evaluate a type union once on the face being cast (CR 601.2f).
    pub(super) fn spell_types_match(
        &self,
        type_line: &vizier_content_magic::TypeLine,
        card_types: u8,
    ) -> bool {
        card_types == 0
            || vizier_content_magic::RegionCardType::ALL
                .into_iter()
                .any(|kind| {
                    card_types & kind.runtime_bit() != 0
                        && self
                            .pack
                            .catalog()
                            .registries
                            .card_types
                            .id_for(kind.oracle_name())
                            .is_some_and(|id| type_line.card_types.contains(&id))
                })
    }

    /// CR 601.2f. Check the caster's current permanents once when locking
    /// the total cost. A kindred permanent can also qualify.
    fn self_reduction_controls_subtype(
        &self,
        subject: InFlightSubject,
        modifier_source: ObjectId,
        subtype: &str,
        caster: Option<PlayerId>,
    ) -> bool {
        let (Some(player), Some(id)) = (
            caster,
            self.pack.catalog().registries.subtypes.id_for(subtype),
        ) else {
            return false;
        };
        matches!(subject, InFlightSubject::Cast(object) | InFlightSubject::CastBack(object) if object == modifier_source)
            && self
                .objects_in(self.location(crate::state::ZoneKind::Battlefield, None))
                .iter()
                .any(|object| {
                    self.current_characteristics_shared(*object)
                        .is_ok_and(|current| {
                            current.controller == Some(player)
                                && current.type_line.subtypes.contains(&id)
                        })
                })
    }

    fn cost_modifier_matches(
        &self,
        subject: InFlightSubject,
        characteristics: &crate::state::CurrentCharacteristics,
        modifier_source: ObjectId,
        modifier: StaticCostModifier<'_>,
        caster: Option<PlayerId>,
        choices: CostModifierChoices<'_>,
    ) -> bool {
        // A change of activation costs says nothing about a special action.
        // Only a change that names the action applies to it.
        if let InFlightSubject::ActivatedAbility(activation) = subject
            && super::cost_activation_filter::special_action(self, activation).is_some()
            && !matches!(modifier, StaticCostModifier::ActivationAdjustment { .. })
        {
            return false;
        }
        if let StaticCostModifier::SelfSpellReductionIfControlsSubtype { subtype, .. } = modifier {
            return self.self_reduction_controls_subtype(subject, modifier_source, subtype, caster);
        }
        if let StaticCostModifier::SelfSpellReductionIfOpponentCounters { condition, .. } = modifier
        {
            return matches!(subject, InFlightSubject::Cast(object) | InFlightSubject::CastBack(object) if object == modifier_source)
                && caster.is_some_and(|player| {
                    crate::state::opponent_counter_condition::holds(
                        self.rules_query().active_game(),
                        player,
                        condition,
                    )
                });
        }
        if let StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature { .. } = modifier {
            return super::cost_tapped_target::matches(
                self,
                subject,
                modifier_source,
                caster,
                choices.selected,
            );
        }
        if let StaticCostModifier::SelfSpellReductionIfBargained { .. } = modifier {
            return matches!(subject, InFlightSubject::Cast(object) | InFlightSubject::CastBack(object) if object == modifier_source)
                && choices.selected.bargained.is_paid();
        }
        if let StaticCostModifier::SelfSpellReductionIfControllerAttacked { .. } = modifier {
            return super::cost_raid::matches(self, subject, modifier_source, caster);
        }
        if let StaticCostModifier::SpellSubtypeReduction { first, second, .. } = modifier {
            return matches!(
                subject,
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
            ) && caster
                .or(characteristics.controller)
                .is_some_and(|caster| self.controller(modifier_source) == Some(caster))
                && std::iter::once(first).chain(second).any(|name| {
                    self.pack
                        .catalog()
                        .registries
                        .subtypes
                        .id_for(name)
                        .is_some_and(|id| characteristics.type_line.subtypes.contains(&id))
                });
        }
        if let StaticCostModifier::FilteredSpellIncrease {
            payer,
            card_types,
            exclude,
            ..
        } = modifier
        {
            use vizier_content_magic::SpellCostPayer;
            if !matches!(
                subject,
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
            ) {
                return false;
            }
            let caster = caster.or(characteristics.controller);
            let applies = match payer {
                SpellCostPayer::Any => true,
                SpellCostPayer::SourceController => {
                    caster.is_some_and(|player| self.controller(modifier_source) == Some(player))
                }
                SpellCostPayer::Opponent => caster
                    .zip(self.controller(modifier_source))
                    .is_some_and(|(player, controller)| {
                        self.rules_query().players_are_opponents(controller, player)
                    }),
                SpellCostPayer::Nonactive => {
                    caster.is_some_and(|player| self.active_player() != Some(player))
                }
                SpellCostPayer::SourceAttachedPlayer => {
                    caster.is_some()
                        && self.rules_query().attached_player(modifier_source) == caster
                }
            };
            return applies
                && self.spell_types_match(&characteristics.type_line, card_types) != exclude;
        }
        if let StaticCostModifier::FilteredSpellReduction {
            card_types, colors, ..
        } = modifier
        {
            // Use the face being cast, including the back of a modal double-faced card.
            return matches!(
                subject,
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
            ) && caster
                .or(characteristics.controller)
                .is_some_and(|caster| self.controller(modifier_source) == Some(caster))
                && colors.is_none_or(|colors| {
                    if colors.bits() == 0 {
                        characteristics.colors.bits() == 0
                    } else {
                        colors.bits() & characteristics.colors.bits() != 0
                    }
                })
                && self.spell_types_match(&characteristics.type_line, card_types);
        }
        if let StaticCostModifier::InstantSorcerySpellReduction { .. } = modifier {
            return matches!(
                subject,
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
            ) && caster
                .or(characteristics.controller)
                .is_some_and(|caster| self.controller(modifier_source) == Some(caster))
                && [
                    self.pack.instant_type(),
                    self.pack.catalog().registries.card_types.id_for("Sorcery"),
                ]
                .into_iter()
                .flatten()
                .any(|kind| characteristics.type_line.card_types.contains(&kind));
        }
        if let StaticCostModifier::FilteredSpellAdjustment {
            payer,
            predicate,
            words,
            bound,
            ..
        } = modifier
        {
            return super::cost_spell_filter::matches(
                self,
                subject,
                characteristics,
                &super::cost_spell_filter::Filter {
                    source: modifier_source,
                    payer,
                    predicate,
                    words,
                    bound,
                    number: None,
                },
                caster,
                choices.selected,
            );
        }
        if let StaticCostModifier::SpellChosenCardTypeReduction { .. } = modifier {
            return matches!(
                subject,
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
            ) && super::cost_chosen_card_type::matches(
                self,
                modifier_source,
                &characteristics.type_line,
                caster.or(characteristics.controller),
            );
        }
        match (subject, modifier) {
            (
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_),
                StaticCostModifier::Spell { color, .. },
            ) => characteristics.colors.contains(color),
            (
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_),
                StaticCostModifier::SpellColored { spell_color, .. },
            ) => {
                characteristics.colors.contains(spell_color)
                    && caster.is_some_and(|caster| self.controller(modifier_source) == Some(caster))
            }
            (
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_),
                StaticCostModifier::SpellReduction { .. }
                | StaticCostModifier::SpellChosenColorReduction { .. },
            ) => caster
                .or(characteristics.controller)
                .is_some_and(|caster| self.controller(modifier_source) == Some(caster)),
            (
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_),
                StaticCostModifier::SpellGraveyardNameReduction { .. },
            ) => caster.is_some_and(|caster| self.controller(modifier_source) == Some(caster)),
            (
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_),
                StaticCostModifier::SpellTargetReduction { .. },
            ) => choices
                .selected
                .targets()
                .any(|target| target == &TargetRef::Object(modifier_source)),
            (
                InFlightSubject::Cast(id) | InFlightSubject::CastBack(id),
                StaticCostModifier::CommanderSpellReductionPerCast,
            ) => self.controller(modifier_source).is_some_and(|controller| {
                crate::state::commander::commanders(&self.state, id).contains(&controller)
            }),
            (
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_),
                StaticCostModifier::SpellSacrificeSwampPerBlackManaSymbol,
            )
            | (
                InFlightSubject::ActivatedAbility(_),
                StaticCostModifier::ActivatedAbilitySacrificeSwampPerBlackManaSymbol,
            ) => true,
            (
                InFlightSubject::ActivatedAbility(activation),
                StaticCostModifier::ControllerNonmanaActivationReduction { .. },
            ) => {
                // Before announcement, only the priority holder can begin a
                // nonmana activation. Once announced, keep its actual actor
                // even across a suspended decision. Source controller is not
                // the activator (and there need not be a permanent source).
                let actor = self
                    .in_flight
                    .as_ref()
                    .filter(|action| action.subject == subject)
                    .map(|action| action.meta.player)
                    .or_else(|| self.priority_holder());
                actor.is_some_and(|actor| self.controller(modifier_source) == Some(actor))
                    && self
                        .effective_activated_ability_definition(
                            activation.source,
                            activation.ability_ordinal,
                        )
                        .and_then(|ability| ability.activation.as_ref())
                        .is_some_and(|activation| !activation.is_mana_ability)
            }
            (
                InFlightSubject::ActivatedAbility(activation),
                StaticCostModifier::ActivationAdjustment {
                    payer,
                    predicate,
                    words,
                    bound,
                    control,
                    class,
                    ..
                },
            ) => super::cost_activation_filter::matches(
                self,
                subject,
                activation,
                choices.targeting,
                &super::cost_activation_filter::Filter {
                    source: modifier_source,
                    payer,
                    predicate,
                    words,
                    bound,
                    control,
                    class,
                },
            ),
            (
                InFlightSubject::ActivatedAbility(activation),
                StaticCostModifier::ActivatedAbility { selector, .. },
            ) => {
                if !self.state.objects().get(activation.source).is_some_and(
                    |source| matches!(&source.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
                ) {
                    return false;
                }
                let Some(card_type) = self
                    .pack
                    .catalog()
                    .registries
                    .card_types
                    .id_for(selector.permanent_type.oracle_name())
                else {
                    return false;
                };
                let color_matches = selector
                    .color
                    .is_none_or(|color| characteristics.colors.contains(color));
                let relation_matches = match selector.object_relation {
                    StaticObjectRelation::Any => true,
                    StaticObjectRelation::AttachedToSource => {
                        super::query::attached_object_in(&self.state, modifier_source)
                            == Some(activation.source)
                    }
                    StaticObjectRelation::Source
                    | StaticObjectRelation::OtherThanSource
                    | StaticObjectRelation::Token
                    | StaticObjectRelation::OtherTokenThanSource
                    | StaticObjectRelation::Nontoken
                    | StaticObjectRelation::OtherNontokenThanSource
                    | StaticObjectRelation::CardsInSourceControllerGraveyard
                    | StaticObjectRelation::ChosenCreatureType
                    | StaticObjectRelation::ChosenColor
                    | StaticObjectRelation::PairedWithSource
                    | StaticObjectRelation::ChosenObject
                    | StaticObjectRelation::EnchantedByAnyAura
                    | StaticObjectRelation::EquippedByAnyEquipment
                    | StaticObjectRelation::SpellsCastBySourceController(_)
                    | StaticObjectRelation::InZones(_) => false,
                };
                let target_matches = match selector.target_relation {
                    StaticActivatedAbilityTargetRelation::Any => true,
                    StaticActivatedAbilityTargetRelation::TargetsSource => {
                        super::cost_increase_targeting::choices_target_source(
                            choices.targeting,
                            modifier_source,
                        )
                    }
                };
                let ability_matches = match selector.ability_filter {
                    StaticActivatedAbilityFilter::Any => true,
                    StaticActivatedAbilityFilter::Equip => {
                        let activating_player = self
                            .in_flight
                            .as_ref()
                            .filter(|action| action.subject == subject)
                            .map(|action| action.meta.player)
                            .or_else(|| self.controller(activation.source));
                        activating_player
                            .is_some_and(|player| self.controller(modifier_source) == Some(player))
                            && self
                                .effective_activated_ability_definition(
                                    activation.source,
                                    activation.ability_ordinal,
                                )
                                .is_some_and(|ability| {
                                    ability.traits.contains(&AbilityTrait::Equip)
                                })
                    }
                };
                color_matches
                    && characteristics.type_line.card_types.contains(&card_type)
                    && relation_matches
                    && target_matches
                    && ability_matches
            }
            _ => false,
        }
    }

    fn cost_mana_symbol_count(&self, subject: InFlightSubject, color: ManaKind) -> Option<i64> {
        let cost = match subject {
            InFlightSubject::Cast(object) => {
                let definition = self.card_definition(object)?;
                let face = self.pack.default_face(definition)?;
                self.pack.catalog().cost(face.mana_cost)?
            }
            InFlightSubject::CastBack(object) => {
                let definition = self.card_definition(object)?;
                let face = self
                    .pack
                    .catalog()
                    .face(self.pack.cast_back_face(definition)?)?;
                self.pack.catalog().cost(face.mana_cost)?
            }
            InFlightSubject::ActivatedAbility(activation) => {
                let ability = self
                    .effective_activated_ability_definition(
                        activation.source,
                        activation.ability_ordinal,
                    )
                    .or_else(|| {
                        self.effective_mana_ability_definition(
                            activation.source,
                            activation.ability_ordinal,
                        )
                    })?;
                let Some(cost) = ability.activation.as_ref()?.mana_cost else {
                    return Some(0);
                };
                self.pack.catalog().cost(cost)?
            }
            _ => return Some(0),
        };
        vizier_content_magic::mana_symbol_count::count(&cost.symbols, color)
    }
}

/// Whether the ability's condition program counts for this adjustment, so
/// that it is no guard.
const fn counted_adjustment(modifier: StaticCostModifier<'_>) -> bool {
    matches!(
        modifier,
        StaticCostModifier::FilteredSpellAdjustment { count: Some(_), .. }
            | StaticCostModifier::ActivationAdjustment { count: Some(_), .. }
    )
}

const fn cost_modification(modifier: StaticCostModifier<'_>) -> StaticGenericCostModification {
    match modifier {
        StaticCostModifier::Spell { generic, .. }
        | StaticCostModifier::FilteredSpellIncrease { generic, .. }
        | StaticCostModifier::MorphCostIncrease { generic }
        | StaticCostModifier::SelfSpellIncreaseIfTargetMatches { generic, .. } => {
            StaticGenericCostModification::Increase(generic)
        }
        StaticCostModifier::SpellColored { color, amount, .. } => {
            StaticGenericCostModification::IncreaseColored { color, amount }
        }
        StaticCostModifier::InstantSorcerySpellReduction { generic }
        | StaticCostModifier::FilteredSpellReduction { generic, .. }
        | StaticCostModifier::SpellSubtypeReduction { generic, .. }
        | StaticCostModifier::SpellReduction { generic }
        | StaticCostModifier::SpellChosenCardTypeReduction { generic }
        | StaticCostModifier::SelfSpellReductionIfBargained { generic }
        | StaticCostModifier::SelfSpellReductionIfControllerAttacked { generic }
        | StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature { generic }
        | StaticCostModifier::SelfSpellReductionIfControlsSubtype { generic, .. }
        | StaticCostModifier::SelfSpellReductionIfOpponentCounters { generic, .. }
        | StaticCostModifier::SelfSpellReductionIfCondition { generic, .. }
        | StaticCostModifier::SelfSpellReductionIfTargetMatches { generic, .. }
        | StaticCostModifier::SpellTargetReduction { generic } => {
            StaticGenericCostModification::Reduce {
                amount: generic,
                minimum_total_mana: 0,
            }
        }
        StaticCostModifier::FilteredSpellAdjustment {
            generic,
            increase: true,
            ..
        } => StaticGenericCostModification::Increase(generic),
        StaticCostModifier::FilteredSpellAdjustment {
            generic,
            increase: false,
            ..
        } => StaticGenericCostModification::Reduce {
            amount: generic,
            minimum_total_mana: 0,
        },
        StaticCostModifier::ActivatedAbility { modification, .. }
        | StaticCostModifier::ActivationAdjustment { modification, .. } => modification,
        StaticCostModifier::ControllerNonmanaActivationReduction { generic } => {
            StaticGenericCostModification::Reduce {
                amount: generic,
                minimum_total_mana: 1,
            }
        }
        StaticCostModifier::SelfSpellReductionByCount { .. }
        | StaticCostModifier::SpellGraveyardNameReduction { .. }
        | StaticCostModifier::SpellChosenColorReduction { .. }
        | StaticCostModifier::SpellSacrificeSwampPerBlackManaSymbol
        | StaticCostModifier::ActivatedAbilitySacrificeSwampPerBlackManaSymbol
        | StaticCostModifier::CommanderSpellReductionPerCast => {
            unreachable!()
        }
    }
}

/// Compare name sets, counting a multinamed card only once.
fn shares_name<T: Eq>(left: &[Option<T>; 2], right: &[Option<T>; 2]) -> bool {
    left.iter()
        .flatten()
        .any(|name| right.iter().flatten().any(|other| name == other))
}

const fn runtime_color(color: vizier_content_magic::ManaColor) -> Color {
    match color {
        vizier_content_magic::ManaColor::White => Color::White,
        vizier_content_magic::ManaColor::Blue => Color::Blue,
        vizier_content_magic::ManaColor::Black => Color::Black,
        vizier_content_magic::ManaColor::Red => Color::Red,
        vizier_content_magic::ManaColor::Green => Color::Green,
        vizier_content_magic::ManaColor::Colorless => unreachable!(),
    }
}

pub(super) fn reduce_generic_cost(
    requirements: &mut Vec<ManaRequirement>,
    amount: u32,
    minimum_total_mana: u32,
) -> Option<GameInt> {
    vizier_engine::cost::reduce_cost(requirements, amount, minimum_total_mana).ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn equip_offer_probe_requires_one_complete_unconstrained_target() {
        use super::super::{PendingTargetGroup, TargetGroupRelation, TargetGroupRule};
        let base = PendingTargetGroup {
            id: 0,
            minimum: 1,
            maximum: 1,
            ordered: false,
            allow_repeated: false,
            legal_targets: Vec::new(),
            candidate_partitions: Vec::new(),
            relations: Vec::new(),
        };
        assert!(super::one_unconstrained_required_target(
            std::slice::from_ref(&base)
        ));
        let mut optional = base.clone();
        optional.minimum = 0;
        assert!(!super::one_unconstrained_required_target(&[optional]));
        let mut multi = base.clone();
        multi.maximum = 2;
        assert!(!super::one_unconstrained_required_target(&[multi]));
        assert!(!super::one_unconstrained_required_target(&[
            base.clone(),
            base.clone()
        ]));
        let mut partition = base.clone();
        partition.candidate_partitions.push(Vec::new());
        assert!(!super::one_unconstrained_required_target(&[partition]));
        let mut related = base;
        related.relations.push(TargetGroupRelation {
            rule: TargetGroupRule::OtherThanGroup(1),
            members: Vec::new(),
        });
        assert!(!super::one_unconstrained_required_target(&[related]));
    }

    use super::reduce_generic_cost;
    use crate::state::{Color, GameInt, ManaRequirement};

    #[test]
    fn generic_reduction_respects_total_mana_floor() {
        crate::game::cost_tapped_target::tests::reduction_uses_only_selected_tapped_creatures_and_only_its_own_spell();
        let mut requirements = vec![ManaRequirement::Generic(GameInt::new(3))];
        assert_eq!(
            reduce_generic_cost(&mut requirements, 2, 1),
            Some(GameInt::new(2))
        );
        assert_eq!(
            requirements,
            vec![ManaRequirement::Generic(GameInt::new(1))]
        );
    }

    #[test]
    fn generic_reduction_cannot_remove_colored_mana() {
        crate::game::cost_count::tests::discounts_count_only_casters_graveyard_and_only_reduce_the_subjects_generic_cost();
        crate::game::cost_party::tests::maximum_party_assigns_distinct_creatures_and_reassigns_overlaps();
        crate::game::cost_party::tests::maximum_party_agrees_with_exhaustive_distinct_assignments();
        crate::game::cost_tapped_target::tests::excessive_reduction_preserves_colored_mana_and_records_only_generic_paid();
        let mut requirements = vec![
            ManaRequirement::Generic(GameInt::new(1)),
            ManaRequirement::Colored(Color::Blue, GameInt::new(1)),
        ];
        assert_eq!(
            reduce_generic_cost(&mut requirements, 2, 1),
            Some(GameInt::new(1))
        );
        assert_eq!(
            requirements,
            vec![ManaRequirement::Colored(Color::Blue, GameInt::new(1))]
        );
    }
}

#[cfg(test)]
mod graveyard_name_tests {
    use super::*;
    use crate::state::ZoneKind;
    use crate::{CardPack, PuzzleCard, PuzzleSetup};
    use vizier_core::MatchId;

    #[test]
    fn shared_names_require_a_real_common_name() {
        assert!(shares_name(&[Some(1), Some(2)], &[Some(2), Some(1)]));
        assert!(shares_name(&[Some(1), None], &[Some(1), Some(2)]));
        assert!(!shares_name(&[Some(1), None], &[Some(2), None]));
        assert!(!shares_name::<u8>(&[None, None], &[None, None]));
    }

    #[test]
    fn count_uses_only_other_cards_in_casters_graveyard() {
        let source = [
            serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000008601", "name":"Name Probe", "layout":"normal", "type_line":"Sorcery", "mana_cost":"{3}{U}", "oracle_text":"Draw a card."}),
            serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000008602", "name":"Different Probe", "layout":"normal", "type_line":"Sorcery", "mana_cost":"{1}", "oracle_text":"Draw a card."}),
        ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
        let pack = CardPack::from_json_lines(&source).unwrap();
        let name = pack.id_for_name("Name Probe").unwrap();
        let other = pack.id_for_name("Different Probe").unwrap();
        let cards = [
            (name, ZoneKind::Graveyard, PlayerId(1)),
            (name, ZoneKind::Graveyard, PlayerId(1)),
            (name, ZoneKind::Graveyard, PlayerId(2)),
            (name, ZoneKind::Hand, PlayerId(1)),
            (other, ZoneKind::Graveyard, PlayerId(1)),
        ]
        .into_iter()
        .map(|(definition, zone, owner)| PuzzleCard {
            definition,
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
        let engine = MagicEngine::new_puzzle(
            MatchId([86; 16]),
            [86; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let graveyard = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))));
        let spell = graveyard
            .iter()
            .copied()
            .find(|id| engine.card_definition(*id) == Some(name))
            .unwrap();
        assert_eq!(
            engine.graveyard_name_reduction(InFlightSubject::Cast(spell), spell, PlayerId(1), 2),
            Some(2)
        );
        assert_eq!(
            engine.graveyard_name_reduction(InFlightSubject::Cast(spell), spell, PlayerId(2), 2),
            Some(2)
        );
    }
    #[test]
    fn separate_sources_reduce_only_generic_mana_for_their_controller() {
        let source = [
            serde_json::json!({"oracle_id":"bfbfa8c1-5b03-40bb-8a4c-aedb768cb023", "name":"Locket of Yesterdays", "layout":"normal", "type_line":"Artifact", "mana_cost":"{1}", "oracle_text":"Spells you cast cost {1} less to cast for each card with the same name as that spell in your graveyard."}),
            serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000008601", "name":"Name Probe", "layout":"normal", "type_line":"Sorcery", "mana_cost":"{3}{U}", "oracle_text":"Draw a card."}),
        ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
        let pack = CardPack::from_json_lines(&source).unwrap();
        let locket = pack.id_for_name("Locket of Yesterdays").unwrap();
        let name = pack.id_for_name("Name Probe").unwrap();
        let cards = [
            (locket, ZoneKind::Battlefield, PlayerId(1)),
            (locket, ZoneKind::Battlefield, PlayerId(1)),
            (locket, ZoneKind::Battlefield, PlayerId(2)),
            (name, ZoneKind::Hand, PlayerId(1)),
            (name, ZoneKind::Graveyard, PlayerId(1)),
            (name, ZoneKind::Graveyard, PlayerId(2)),
        ]
        .into_iter()
        .map(|(definition, zone, owner)| PuzzleCard {
            definition,
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
        let engine = MagicEngine::new_puzzle(
            MatchId([87; 16]),
            [87; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
        let sources = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
        let mut requirements = vec![
            ManaRequirement::Generic(GameInt::new(3)),
            ManaRequirement::Colored(Color::Blue, GameInt::new(1)),
        ];
        let applied = engine
            .apply_static_cost_modifiers_from_sources(
                InFlightSubject::Cast(spell),
                &StackChoices::default(),
                &mut requirements,
                sources,
                Some(PlayerId(1)),
            )
            .unwrap();
        assert_eq!(
            requirements,
            vec![
                ManaRequirement::Generic(GameInt::new(1)),
                ManaRequirement::Colored(Color::Blue, GameInt::new(1))
            ]
        );
        assert_eq!(applied.reductions.len(), 2);
        assert!(
            applied
                .reductions
                .iter()
                .all(|reduction| reduction.amount == GameInt::new(1))
        );
    }
    #[test]
    fn cast_pricing_uses_the_actor_not_the_card_owner() {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000008603", "name":"Other Owner Probe", "layout":"normal", "type_line":"Instant", "mana_cost":"{1}", "oracle_text":"Draw a card."}).to_string();
        let pack = CardPack::from_json_lines(&source).unwrap();
        let card = PuzzleCard {
            definition: pack.id_for_name("Other Owner Probe").unwrap(),
            owner: PlayerId(2),
            zone: ZoneKind::Graveyard,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut engine = MagicEngine::new_puzzle(
            MatchId([88; 16]),
            [88; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![card],
            },
        )
        .unwrap();
        let object = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(2))))[0];
        let subject = InFlightSubject::Cast(object);
        let priority = engine.priority_holder().unwrap();
        assert_eq!(priority, PlayerId(1));
        assert_eq!(engine.cost_caster(subject), Some(priority));
        let meta = crate::game::MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: vizier_core::ClientCommandId(0),
            actor: vizier_core::ActorId(2),
            player: PlayerId(2),
            base_revision: engine.state.revision,
            origin: crate::game::CommandOrigin::Player,
        };
        engine.in_flight = Some(
            crate::game::in_flight::InFlightAction::for_payment_cast(
                &engine.state,
                meta,
                object,
                StackChoices::default(),
            )
            .unwrap(),
        );
        assert_eq!(engine.cost_caster(subject), Some(PlayerId(2)));
    }
}

#[cfg(test)]
mod command_source_tests {
    use super::super::test_support::move_to_zone;
    use super::*;
    use crate::state::ObjectRole;
    use crate::state::{Color, ZoneKind};
    use crate::{CardPack, PuzzleCard, PuzzleSetup};
    use vizier_core::MatchId;

    #[test]
    fn a_command_zone_card_reduces_a_spell_beside_an_empty_battlefield() {
        let source = [
            serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000008611", "name":"Eminence Probe", "layout":"normal", "type_line":"Legendary Creature — Dragon", "mana_cost":"{4}{R}", "oracle_text":"Eminence — As long as Eminence Probe is in the command zone or on the battlefield, other Dragon spells you cast cost {1} less to cast.", "power":"4", "toughness":"4"}),
            serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000008612", "name":"Dragon Probe", "layout":"normal", "type_line":"Creature — Dragon", "mana_cost":"{4}{R}", "oracle_text":"", "power":"4", "toughness":"4"}),
        ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
        let pack = CardPack::from_json_lines(&source).unwrap();
        let cards = [
            ("Eminence Probe", ZoneKind::Exile),
            ("Dragon Probe", ZoneKind::Hand),
        ]
        .into_iter()
        .map(|(name, zone)| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
        let mut engine = MagicEngine::new_puzzle(
            MatchId([88; 16]),
            [88; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        // A puzzle places no card in the command zone, so move it there.
        let eminence = engine.objects_in(engine.location(ZoneKind::Exile, None))[0];
        move_to_zone(
            &mut engine,
            eminence,
            ZoneKind::Command,
            None,
            ObjectRole::ZoneCard,
            900,
        );
        assert!(engine.rules_query().has_static_free_battlefield());
        let command = engine.objects_in(engine.location(ZoneKind::Command, None))[0];
        assert_eq!(engine.static_cost_source_candidates(), vec![command]);
        let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
        assert_eq!(
            engine.requirements_for_subject(InFlightSubject::Cast(spell), &StackChoices::default()),
            Some(vec![
                ManaRequirement::Generic(GameInt::new(3)),
                ManaRequirement::Colored(Color::Red, GameInt::new(1)),
            ])
        );
    }
}
