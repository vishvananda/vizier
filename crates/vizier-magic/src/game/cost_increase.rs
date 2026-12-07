use crate::state::MagicCost as _;
use vizier_content_magic::{
    AbilityTrait, ManaKind, StaticActivatedAbilityFilter, StaticActivatedAbilityTargetRelation,
    StaticCostModifier, StaticGenericCostModification, StaticObjectRelation,
    decode_static_cost_modifier,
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
}

#[derive(Clone, Copy)]
struct CostModifierChoices<'a> {
    selected: &'a StackChoices,
    targeting: Option<&'a StackChoices>,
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
}
impl vizier_engine::cost_adjustments::AdjustmentHooks<ManaRequirement, RulesSource>
    for CostAdjustmentHooks<'_>
{
    fn before_reductions(
        &self,
        requirements: &mut Vec<ManaRequirement>,
    ) -> Option<Vec<CostAdjustment>> {
        let mut reductions = Vec::new();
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

fn adjustment(
    (source, modification): (RulesSource, StaticGenericCostModification),
) -> vizier_engine::cost_adjustments::Adjustment<ManaRequirement, RulesSource> {
    use vizier_engine::cost_adjustments::Adjustment;
    match modification {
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
    }
}

impl MagicEngine {
    pub(super) fn has_legal_targeted_cost_reduction(
        &self,
        subject: InFlightSubject,
        groups: &[super::PendingTargetGroup],
    ) -> bool {
        let Some(characteristics) = self.cost_modifier_subject_characteristics(subject) else {
            return false;
        };
        self.static_cost_source_candidates()
            .into_iter()
            .any(|source| {
                let legal_group = groups
                    .iter()
                    .find(|group| group.legal_targets.contains(&super::Target::Object(source)));
                let Some(group) = legal_group else {
                    return false;
                };
                let choices = StackChoices {
                    target_groups: vec![TargetGroup {
                        occurrence: TargetOccurrenceId(u64::from(group.id)),
                        restriction: TargetSpecId(group.id),
                        targets: vec![TargetRef::Object(source)],
                    }],
                    ..StackChoices::default()
                };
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
                            _ => false,
                        };
                        targeted_reduction
                            && self.cost_modifier_matches(
                                subject,
                                &characteristics,
                                source,
                                modifier,
                                None,
                                CostModifierChoices {
                                    selected: &choices,
                                    targeting: Some(&choices),
                                },
                            )
                    })
            })
    }

    pub(super) fn static_sacrifice_count(&self, subject: InFlightSubject) -> usize {
        self.static_land_sacrifices(subject).count()
    }

    pub(super) fn static_land_sacrifices(&self, subject: InFlightSubject) -> LandSacrifices {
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
        let sources = self.static_cost_source_candidates();
        let caster = match subject {
            InFlightSubject::Cast(object) | InFlightSubject::CastBack(object) => {
                super::cascade::cast_controller(self, object)
                    .or_else(|| super::delayed_free_cast::casting_player(self, subject))
                    .or_else(|| {
                        self.in_flight
                            .as_ref()
                            .filter(|action| action.subject == subject)
                            .map(|action| action.meta.player)
                    })
                    .or_else(|| self.controller(object))
                    .or_else(|| self.priority_holder())
            }
            _ => None,
        };
        self.apply_static_cost_modifiers_from_sources_with_choices(
            subject,
            choices,
            requirements,
            &sources,
            caster,
            target_choices,
        )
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
        let self_source = super::cost_raid::source(self, subject);
        let Some(subject_characteristics) = self.cost_modifier_subject_characteristics(subject)
        else {
            return match subject {
                InFlightSubject::Cast(_)
                | InFlightSubject::CastBack(_)
                | InFlightSubject::ActivatedAbility(_) => None,
                _ => Some(AppliedStaticCostModifiers::default()),
            };
        };
        let mut matched = Vec::new();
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
            let Ok(source_characteristics) = derive_characteristics_shared(
                &self.state,
                self.pack.catalog(),
                &self.characteristic_rules,
                source,
            ) else {
                continue;
            };
            for modifier in source_characteristics
                .abilities
                .iter()
                .filter_map(|ability| self.pack.catalog().ability(*ability))
                .flat_map(|ability| ability.programs.continuous.iter())
                .filter_map(|program| self.pack.catalog().program(*program))
                .filter_map(|program| decode_static_cost_modifier(program).ok())
                .map(|modifier| {
                    super::text_words::static_cost_modifier(
                        modifier,
                        &source_characteristics.text_substitutions,
                    )
                })
            {
                if (sources.contains(&source)
                    || matches!(
                        modifier,
                        StaticCostModifier::SelfSpellReductionPerGraveyardCreature { .. }
                            | StaticCostModifier::SelfSpellReductionPerPartyCreature { .. }
                            | StaticCostModifier::SelfSpellReductionPerControlledColor { .. }
                            | StaticCostModifier::SelfSpellReductionIfBargained { .. }
                            | StaticCostModifier::SelfSpellReductionIfControllerAttacked { .. }
                            | StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature { .. }
                            | StaticCostModifier::SelfSpellReductionIfOpponentCounters { .. }
                    ))
                    && match turn_up_keyword {
                        Some(super::morph::MORPH_FACE_DOWN) => {
                            matches!(modifier, StaticCostModifier::MorphCostIncrease { .. })
                        }
                        Some(_) => false,
                        None => self.cost_modifier_matches(
                            subject,
                            &subject_characteristics,
                            source,
                            modifier,
                            caster,
                            CostModifierChoices {
                                selected: choices,
                                targeting: target_choices,
                            },
                        ),
                    }
                {
                    nonmana_activation_floor |= matches!(
                        modifier,
                        StaticCostModifier::ControllerNonmanaActivationReduction { .. }
                    );
                    match modifier {
                        StaticCostModifier::SpellSacrificeSwampPerBlackManaSymbol
                        | StaticCostModifier::ActivatedAbilitySacrificeSwampPerBlackManaSymbol => {
                            let (land, color) = super::additional_cost::land_tax::words(
                                &source_characteristics.text_substitutions,
                            );
                            let count = self.cost_mana_symbol_count(subject, color)?;
                            land_sacrifices.add(land, count)?;
                        }
                        _ => matched.push((
                            RulesSource::Object(ObjectReference::Live(source)),
                            if let StaticCostModifier::SelfSpellReductionPerControlledColor {
                                generic,
                            } = modifier
                            {
                                super::cost_vivid::modification(self, generic, caster?)?
                            } else if let StaticCostModifier::SelfSpellReductionPerPartyCreature {
                                generic,
                            } = modifier
                            {
                                super::cost_party::modification(self, generic, caster?)?
                            } else if let StaticCostModifier::SelfSpellReductionPerGraveyardCreature { generic } = modifier {
                                super::cost_graveyard::modification(self, generic, caster?, source)?
                            } else {
                                cost_modification(modifier)
                            },
                        )),
                    }
                }
            }
        }

        let mut adjustments = matched.into_iter().map(adjustment).collect::<Vec<_>>();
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
        let hooks = CostAdjustmentHooks {
            engine: self,
            subject,
            caster,
            characteristics: &subject_characteristics,
            choices,
            turn_up_keyword,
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
            increases: applied.increases,
            reductions: applied.reductions,
        })
    }

    fn cost_modifier_subject_characteristics(
        &self,
        subject: InFlightSubject,
    ) -> Option<std::sync::Arc<crate::state::CurrentCharacteristics>> {
        Some(match subject {
            InFlightSubject::Cast(object) => derive_characteristics_shared(
                &self.state,
                self.pack.catalog(),
                &self.characteristic_rules,
                object,
            )
            .ok()?,
            InFlightSubject::CastBack(object) => {
                let mut current = (*derive_characteristics_shared(
                    &self.state,
                    self.pack.catalog(),
                    &self.characteristic_rules,
                    object,
                )
                .ok()?)
                .clone();
                let definition = self.card_definition(object)?;
                let face = self
                    .pack
                    .catalog()
                    .face(self.pack.cast_back_face(definition)?)?;
                current.name = face.name;
                current.colors = face.colors;
                current.type_line = face.type_line.clone();
                current.abilities.clear();
                current.abilities.extend_from_slice(&face.abilities);
                current.keywords.clear();
                current.keywords.extend_from_slice(&face.keywords);
                std::sync::Arc::new(current)
            }
            InFlightSubject::ActivatedAbility(activation) => derive_characteristics_shared(
                &self.state,
                self.pack.catalog(),
                &self.characteristic_rules,
                activation.source,
            )
            .ok()?,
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
        let candidates = self.static_ability_source_candidates(|ability| {
            ability
                .programs
                .continuous
                .iter()
                .filter_map(|program| self.pack.catalog().program(*program))
                .any(|program| decode_static_cost_modifier(program).is_ok())
        });
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_static_cost_source_query(
            candidates.objects_scanned,
            candidates.sources.len(),
            candidates.grant_fallback,
        );
        candidates.sources
    }

    fn cost_modifier_matches(
        &self,
        subject: InFlightSubject,
        characteristics: &crate::state::CurrentCharacteristics,
        modifier_source: ObjectId,
        modifier: StaticCostModifier,
        caster: Option<PlayerId>,
        choices: CostModifierChoices<'_>,
    ) -> bool {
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
        if let StaticCostModifier::SelfSpellReductionPerGraveyardCreature { .. }
        | StaticCostModifier::SelfSpellReductionPerPartyCreature { .. }
        | StaticCostModifier::SelfSpellReductionPerControlledColor { .. } = modifier
        {
            return matches!(subject, InFlightSubject::Cast(object) | InFlightSubject::CastBack(object) if object == modifier_source);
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
        if let StaticCostModifier::SpellChosenCardTypeReduction { .. } = modifier {
            return matches!(
                subject,
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
            ) && super::cost_chosen_card_type::matches(
                self,
                modifier_source,
                characteristics,
                caster,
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
                StaticCostModifier::SpellReduction { .. },
            ) => caster
                .or(characteristics.controller)
                .is_some_and(|caster| self.controller(modifier_source) == Some(caster)),
            (
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_),
                StaticCostModifier::SpellTargetReduction { .. },
            ) => choices
                .selected
                .targets()
                .any(|target| target == &TargetRef::Object(modifier_source)),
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
                    | StaticObjectRelation::Nontoken
                    | StaticObjectRelation::OtherNontokenThanSource
                    | StaticObjectRelation::CardsInSourceControllerGraveyard
                    | StaticObjectRelation::ChosenCreatureType
                    | StaticObjectRelation::PairedWithSource
                    | StaticObjectRelation::EnchantedByAnyAura
                    | StaticObjectRelation::SpellsCastBySourceController(_) => false,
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

const fn cost_modification(modifier: StaticCostModifier) -> StaticGenericCostModification {
    match modifier {
        StaticCostModifier::Spell { generic, .. }
        | StaticCostModifier::MorphCostIncrease { generic } => {
            StaticGenericCostModification::Increase(generic)
        }
        StaticCostModifier::SpellColored { color, amount, .. } => {
            StaticGenericCostModification::IncreaseColored { color, amount }
        }
        StaticCostModifier::InstantSorcerySpellReduction { generic }
        | StaticCostModifier::SpellReduction { generic }
        | StaticCostModifier::SpellChosenCardTypeReduction { generic }
        | StaticCostModifier::SelfSpellReductionIfBargained { generic }
        | StaticCostModifier::SelfSpellReductionIfControllerAttacked { generic }
        | StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature { generic }
        | StaticCostModifier::SelfSpellReductionIfOpponentCounters { generic, .. }
        | StaticCostModifier::SpellTargetReduction { generic } => {
            StaticGenericCostModification::Reduce {
                amount: generic,
                minimum_total_mana: 0,
            }
        }
        StaticCostModifier::ActivatedAbility { modification, .. } => modification,
        StaticCostModifier::ControllerNonmanaActivationReduction { generic } => {
            StaticGenericCostModification::Reduce {
                amount: generic,
                minimum_total_mana: 1,
            }
        }
        StaticCostModifier::SelfSpellReductionPerGraveyardCreature { .. }
        | StaticCostModifier::SelfSpellReductionPerPartyCreature { .. }
        | StaticCostModifier::SelfSpellReductionPerControlledColor { .. }
        | StaticCostModifier::SpellSacrificeSwampPerBlackManaSymbol
        | StaticCostModifier::ActivatedAbilitySacrificeSwampPerBlackManaSymbol => {
            unreachable!()
        }
    }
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
        crate::game::cost_graveyard::tests::discounts_count_only_casters_graveyard_and_only_reduce_the_subjects_generic_cost();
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
