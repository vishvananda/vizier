#[path = "ability_references_related_object_filters.rs"]
pub(crate) mod related_object_filters;
#[path = "ability_selected_references.rs"]
mod selected;
#[path = "ability_supertype_references.rs"]
mod supertype_references;
use selected::selected_effect_subtypes;
use vizier_content_text::effect::CountBasis;
#[path = "ability_cost_references.rs"]
mod costs;
use crate::ability_spec::ResolutionPaymentCostSpec;
use crate::{
    AbilitySpec, BasicLandType, CharacteristicCount, CharacteristicExpression, EffectSpec,
    GrantedKeyword, ObjectSetSelector, PermanentSelector, PermanentType, TargetSpecPredicate,
    TextWordDomain, UntapRestrictionSubject,
};
impl AbilitySpec {
    pub(crate) fn changes_text_words(&self, domain: TextWordDomain) -> bool {
        self.effects
            .iter()
            .chain(
                self.mode_choice
                    .iter()
                    .flat_map(|choice| choice.modes.iter().flat_map(|mode| &mode.effects)),
            )
            .any(|effect| matches!(effect, EffectSpec::ChangeTextWords(value) if *value == domain))
    }
    pub(crate) fn referenced_permanent_types(&self) -> impl Iterator<Item = PermanentType> + '_ {
        self.activation
            .iter()
            .flat_map(|activation| &activation.mana_spend_restrictions)
            .filter_map(|restriction| match restriction {
                crate::ManaSpendRestrictionSpec::CastSpellWithPermanentType(permanent_type)
                | crate::ManaSpendRestrictionSpec::CastSpellWithPermanentTypeOrNonSpellCosts(permanent_type)
                | crate::ManaSpendRestrictionSpec::ActivateAbilityOfPermanentType(permanent_type) => {
                    Some(*permanent_type)
                }
                crate::ManaSpendRestrictionSpec::PayCumulativeUpkeep
                | crate::ManaSpendRestrictionSpec::CastEquipmentOrActivateEquip
                | crate::ManaSpendRestrictionSpec::NotForGenericCosts
                | crate::ManaSpendRestrictionSpec::CastAnySpell
                | crate::ManaSpendRestrictionSpec::ActivateAbility => None,
            })
            .chain(
                self.resolution_mana_spend_restrictions.iter().filter_map(
                    |restriction| match restriction {
                        crate::ManaSpendRestrictionSpec::CastSpellWithPermanentType(
                            permanent_type,
                        )
                        | crate::ManaSpendRestrictionSpec::CastSpellWithPermanentTypeOrNonSpellCosts(permanent_type)
                        | crate::ManaSpendRestrictionSpec::ActivateAbilityOfPermanentType(
                            permanent_type,
                        ) => Some(*permanent_type),
                        crate::ManaSpendRestrictionSpec::PayCumulativeUpkeep
                | crate::ManaSpendRestrictionSpec::CastEquipmentOrActivateEquip
                | crate::ManaSpendRestrictionSpec::NotForGenericCosts
                | crate::ManaSpendRestrictionSpec::CastAnySpell
                | crate::ManaSpendRestrictionSpec::ActivateAbility => None,
                    },
                ),
            )
            .chain(
                self.targets
                    .iter()
                    .flat_map(|target| target.predicate.permanent_types()),
            )
            .chain(self.trigger.iter().flat_map(|trigger| {
                trigger
                    .object_filter
                    .iter()
                    .flat_map(TargetSpecPredicate::permanent_types)
                    .chain(trigger.intervening_condition.iter().flat_map(
                        |condition| match condition {
                            crate::TriggerConditionSpec::NoPermanents { permanent_types } => {
                                permanent_types.clone()
                            }
                            crate::TriggerConditionSpec::AttachedObjectHasKeyword { .. }
                            | crate::TriggerConditionSpec::AttachedObjectIsTapped
                            | crate::TriggerConditionSpec::SourceControllerPermanentLeftBattlefieldThisTurn
                            | crate::TriggerConditionSpec::SourceControllerCelebration
                            | crate::TriggerConditionSpec::SourceControllerAttackedThisTurn
                            | crate::TriggerConditionSpec::SourceControllerDidNotAttackThisTurn
                            | crate::TriggerConditionSpec::NoSpellsCastLastTurn
                            | crate::TriggerConditionSpec::PlayerCastTwoOrMoreSpellsLastTurn
                            | crate::TriggerConditionSpec::SourceHasNoCounter { .. }
                            | crate::TriggerConditionSpec::SpellManaSpentGreaterThanSourcePowerOrToughness
                            | crate::TriggerConditionSpec::SourceToughnessAtMost(_)
                            | crate::TriggerConditionSpec::DepartedObjectHadCounters
                            | crate::TriggerConditionSpec::EnteringCreatureGreaterPowerOrToughness
                            | crate::TriggerConditionSpec::SourceWasCast
                            | crate::TriggerConditionSpec::SourceWasEvoked
                            | crate::TriggerConditionSpec::SourceWasWebSlung
                            | crate::TriggerConditionSpec::SourceSpectaclePaid
                            | crate::TriggerConditionSpec::SourceProwlPaid
                            | crate::TriggerConditionSpec::SourceGiftPromised
                            | crate::TriggerConditionSpec::SourceWasBargained
                            | crate::TriggerConditionSpec::SourceCasualtyVariablePaid
                            | crate::TriggerConditionSpec::SourceCasualtyPaid(_)
                            | crate::TriggerConditionSpec::SourceOffspringPaid(_)
                            | crate::TriggerConditionSpec::SourceManaSpentAtLeast { .. }
                            | crate::TriggerConditionSpec::SourceChosenXAtLeast { .. }
                            | crate::TriggerConditionSpec::SourceWasKicked
                            | crate::TriggerConditionSpec::SourceControlledSincePreviousUpkeep
                            | crate::TriggerConditionSpec::SoulbondAvailable
                            | crate::TriggerConditionSpec::SourceNotRenowned
                            | crate::TriggerConditionSpec::SourceTributeNotPaid
                            | crate::TriggerConditionSpec::CaseUnsolved(_)
                            | crate::TriggerConditionSpec::SourceAttackedOrBlockedThisCombat
                            | crate::TriggerConditionSpec::UniqueGreatestLifePlayerExists
                            | crate::TriggerConditionSpec::PermanentCountParity { .. }
                            | crate::TriggerConditionSpec::OpponentControlsMoreLands
                            | crate::TriggerConditionSpec::All(_)
                            | crate::TriggerConditionSpec::AttachedObjectHasRelatedPermanent { .. } => Vec::new(),
                            crate::TriggerConditionSpec::MeldPartners => vec![PermanentType::Creature],
                            crate::TriggerConditionSpec::MatchingPermanentsExist { selector } => {
                                selector.permanent_types.clone()
                            }
                        },
                    ))
            }))
            .chain(
                self.resolution_payment
                    .iter()
                    .flat_map(|payment| match &payment.cost {
                        ResolutionPaymentCostSpec::PerSelectedPermanent { selection, .. }
                        | ResolutionPaymentCostSpec::MoveSelectedPermanents { selection, .. } => {
                            selection.permanent_types.clone()
                        }
                        ResolutionPaymentCostSpec::Fixed(_)
                        | ResolutionPaymentCostSpec::FixedReflexive { .. }
                        | ResolutionPaymentCostSpec::AnyAmount
                        | ResolutionPaymentCostSpec::DynamicGeneric(_)
                        | ResolutionPaymentCostSpec::PerSourceCounter { .. }
                        | ResolutionPaymentCostSpec::PerSourceCounterLife { .. }
                        | ResolutionPaymentCostSpec::PerSourceCounterPlacement { .. }
                        | ResolutionPaymentCostSpec::PerSourceCounterAndLife { .. }
                        | ResolutionPaymentCostSpec::DiscardCards { .. }
                        | ResolutionPaymentCostSpec::MillCards { .. }
                        | ResolutionPaymentCostSpec::Life { .. }
                        | ResolutionPaymentCostSpec::SourceCounters { .. }
                        | ResolutionPaymentCostSpec::PlayerCounters { .. }
                        | ResolutionPaymentCostSpec::CollectEvidence { .. }
                        | ResolutionPaymentCostSpec::AnteTopCardOfLibrary => Vec::new(),
                    }),
            )
            .chain(
                self.resolution_sacrifice
                    .iter()
                    .flat_map(|sacrifice| sacrifice.predicate.permanent_types()),
            )
            .chain(
                self.resolution_object_choice
                    .iter()
                    .flat_map(|choice| choice.predicate.permanent_types()),
            )
            .chain(self.effects.iter().flat_map(EffectSpec::permanent_types))
            .chain(self.trigger.iter().filter_map(|trigger| match trigger.observation_condition.as_ref().and_then(crate::TriggerObservationCondition::observation) {
                Some(crate::TriggerObservationCondition::SpellTargetsPermanentTypes(types)) => Some(types),
                _ => None,
            }).flatten().copied())
            .chain(
                self.trigger
                    .iter()
                    .filter_map(|trigger| trigger.observation_condition.as_ref())
                    .filter_map(crate::TriggerObservationCondition::object_set)
                    .flat_map(|selector| selector.permanent_types.iter().copied()),
            )
            .chain(self.mode_choice.iter().flat_map(|choice| {
                choice.modes.iter().flat_map(|mode| {
                    mode.targets
                        .iter()
                        .flat_map(|target| target.predicate.permanent_types())
                        .chain(mode.effects.iter().flat_map(EffectSpec::permanent_types))
                })
            }))
            .chain(self.mode_choice.iter().filter(|choice| choice.extension.awaken.is_some()).flat_map(|_| [PermanentType::Land, PermanentType::Creature]))
            .chain(self.additional_costs.iter().chain(self.mode_choice.iter().flat_map(|choice| [choice.extension.entwine.as_ref(), choice.extension.escalate.as_ref()].into_iter().flatten()).flat_map(|cost| &cost.additional_costs)).flat_map(costs::permanent_types))
    }

    pub(crate) fn referenced_card_type_names(&self) -> impl Iterator<Item = &str> {
        self.targets
            .iter()
            .flat_map(|target| target.predicate.card_type_names())
            .chain(self.trigger.iter().flat_map(|trigger| {
                trigger
                    .object_filter
                    .iter()
                    .flat_map(TargetSpecPredicate::card_type_names)
            }))
            .chain(
                self.resolution_sacrifice
                    .iter()
                    .flat_map(|sacrifice| sacrifice.predicate.card_type_names()),
            )
            .chain(
                self.resolution_object_choice
                    .iter()
                    .flat_map(|choice| choice.predicate.card_type_names()),
            )
            .chain(self.mode_choice.iter().flat_map(|choice| {
                choice.modes.iter().flat_map(|mode| {
                    mode.targets
                        .iter()
                        .flat_map(|target| target.predicate.card_type_names())
                })
            }))
    }

    pub(crate) fn referenced_card_names(&self) -> impl Iterator<Item = &str> {
        let targets = self.targets.iter().chain(
            self.mode_choice
                .iter()
                .flat_map(|choice| choice.modes.iter().flat_map(|mode| mode.targets.iter())),
        );
        let names = targets.filter_map(|target| target.predicate.excluded_targeting_source_name());
        let effects = self
            .effects
            .iter()
            .chain(
                self.mode_choice
                    .iter()
                    .flat_map(|choice| choice.modes.iter().flat_map(|mode| mode.effects.iter())),
            )
            .flat_map(|effect| match effect {
                EffectSpec::StaticSelectedPermanentEffects { effects, .. } => effects
                    .iter()
                    .filter_map(|effect| match effect {
                        crate::StaticPermanentEffect::SetCardName(name) => Some(name.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>(),
                EffectSpec::SelectedLibraryEffects {
                    selection: crate::ability_spec::LibrarySelection::Instruction { filter, .. },
                    ..
                } => filter
                    .names
                    .iter()
                    .flat_map(|filter| filter.names.iter().map(String::as_str))
                    .collect(),
                EffectSpec::CountedObjects { amount, consumer } => {
                    let mut names = Vec::new();
                    amount.collect_card_names(&mut names);
                    if let crate::ability_spec::ObjectCountConsumer::ModifyPowerToughness {
                        toughness,
                        ..
                    } = consumer
                    {
                        toughness.collect_card_names(&mut names);
                    }
                    names
                }
                _ => Vec::new(),
            });
        names.chain(effects)
    }

    pub(crate) fn referenced_subtypes(&self) -> impl Iterator<Item = &str> {
        self.targets
            .iter()
            .map(|target| &target.predicate)
            .chain(
                self.trigger
                    .iter()
                    .flat_map(|trigger| trigger.object_filter.iter()),
            )
            .chain(
                self.resolution_sacrifice
                    .iter()
                    .map(|sacrifice| &sacrifice.predicate),
            )
            .chain(
                self.resolution_object_choice
                    .iter()
                    .map(|choice| &choice.predicate),
            )
            .flat_map(TargetSpecPredicate::subtypes)
            .chain(
                self.trigger
                    .iter()
                    .filter_map(|trigger| match &trigger.observation_condition {
                        Some(
                            crate::TriggerObservationCondition::ControlledCombatDamageSourceSubtype(
                                name,
                            ),
                        ) => Some(name.as_str()),
                        _ => None,
                    }),
            )
            .chain(
                self.activation
                    .iter()
                    .filter_map(|activation| activation.graveyard_subtype.as_deref()),
            )
            .chain(
                self.resolution_payment
                    .iter()
                    .filter_map(|payment| match &payment.cost {
                        ResolutionPaymentCostSpec::PerSelectedPermanent { selection, .. }
                        | ResolutionPaymentCostSpec::MoveSelectedPermanents { selection, .. } => {
                            Some(selection.required_subtypes.as_slice())
                        }
                        ResolutionPaymentCostSpec::Fixed(_)
                        | ResolutionPaymentCostSpec::FixedReflexive { .. }
                        | ResolutionPaymentCostSpec::AnyAmount
                        | ResolutionPaymentCostSpec::DynamicGeneric(_)
                        | ResolutionPaymentCostSpec::PerSourceCounter { .. }
                        | ResolutionPaymentCostSpec::PerSourceCounterLife { .. }
                        | ResolutionPaymentCostSpec::PerSourceCounterPlacement { .. }
                        | ResolutionPaymentCostSpec::PerSourceCounterAndLife { .. }
                        | ResolutionPaymentCostSpec::DiscardCards { .. }
                        | ResolutionPaymentCostSpec::MillCards { .. }
                        | ResolutionPaymentCostSpec::Life { .. }
                        | ResolutionPaymentCostSpec::SourceCounters { .. }
                        | ResolutionPaymentCostSpec::PlayerCounters { .. }
                        | ResolutionPaymentCostSpec::CollectEvidence { .. }
                        | ResolutionPaymentCostSpec::AnteTopCardOfLibrary => None,
                    })
                    .flat_map(|subtypes| subtypes.iter().map(String::as_str)),
            )
            .chain(
                self.mode_choice
                    .iter()
                    .filter(|choice| choice.extension.awaken.is_some())
                    .map(|_| "Elemental"),
            )
            .chain(self.effects.iter().flat_map(EffectSpec::subtypes))
            .chain(self.resolution_payment.iter().flat_map(|payment| {
                match &payment.cost {
                    ResolutionPaymentCostSpec::PerSelectedPermanent { selection, .. }
                    | ResolutionPaymentCostSpec::MoveSelectedPermanents { selection, .. } => {
                        selection
                            .required_subtypes
                            .iter()
                            .map(String::as_str)
                            .collect()
                    }
                    ResolutionPaymentCostSpec::Fixed(_)
                    | ResolutionPaymentCostSpec::FixedReflexive { .. }
                    | ResolutionPaymentCostSpec::AnyAmount
                    | ResolutionPaymentCostSpec::DynamicGeneric(_)
                    | ResolutionPaymentCostSpec::PerSourceCounter { .. }
                    | ResolutionPaymentCostSpec::PerSourceCounterLife { .. }
                    | ResolutionPaymentCostSpec::PerSourceCounterPlacement { .. }
                    | ResolutionPaymentCostSpec::PerSourceCounterAndLife { .. }
                    | ResolutionPaymentCostSpec::DiscardCards { .. }
                    | ResolutionPaymentCostSpec::MillCards { .. }
                    | ResolutionPaymentCostSpec::Life { .. }
                    | ResolutionPaymentCostSpec::PlayerCounters { .. }
                    | ResolutionPaymentCostSpec::CollectEvidence { .. }
                    | ResolutionPaymentCostSpec::AnteTopCardOfLibrary
                    | ResolutionPaymentCostSpec::SourceCounters { .. } => Vec::new(),
                }
            }))
            .chain(
                self.trigger
                    .iter()
                    .filter_map(|trigger| trigger.observation_condition.as_ref())
                    .filter_map(crate::TriggerObservationCondition::object_set)
                    .flat_map(|selector| {
                        selector
                            .required_subtypes
                            .iter()
                            .chain(&selector.excluded_subtypes)
                            .map(String::as_str)
                    }),
            )
            .chain(
                self.additional_costs
                    .iter()
                    .chain(
                        self.mode_choice
                            .iter()
                            .flat_map(|choice| {
                                [
                                    choice.extension.entwine.as_ref(),
                                    choice.extension.escalate.as_ref(),
                                ]
                                .into_iter()
                                .flatten()
                            })
                            .flat_map(|cost| &cost.additional_costs),
                    )
                    .filter_map(costs::token_subtype),
            )
            .chain(self.mode_choice.iter().flat_map(|choice| {
                choice.modes.iter().flat_map(|mode| {
                    mode.targets
                        .iter()
                        .flat_map(|target| target.predicate.subtypes())
                        .chain(mode.effects.iter().flat_map(EffectSpec::subtypes))
                })
            }))
            .chain(
                self.additional_costs
                    .iter()
                    .chain(
                        self.mode_choice
                            .iter()
                            .flat_map(|choice| {
                                [
                                    choice.extension.entwine.as_ref(),
                                    choice.extension.escalate.as_ref(),
                                ]
                                .into_iter()
                                .flatten()
                            })
                            .flat_map(|cost| &cost.additional_costs),
                    )
                    .flat_map(costs::subtypes),
            )
    }

    pub(crate) fn referenced_supertypes(&self) -> impl Iterator<Item = &str> {
        self.targets
            .iter()
            .map(|target| &target.predicate)
            .chain(
                self.trigger
                    .iter()
                    .flat_map(|trigger| trigger.object_filter.iter()),
            )
            .chain(
                self.resolution_sacrifice
                    .iter()
                    .map(|sacrifice| &sacrifice.predicate),
            )
            .chain(
                self.resolution_object_choice
                    .iter()
                    .map(|choice| &choice.predicate),
            )
            .flat_map(TargetSpecPredicate::supertypes)
            .chain(self.mode_choice.iter().flat_map(|choice| {
                choice.modes.iter().flat_map(|mode| {
                    mode.targets
                        .iter()
                        .flat_map(|target| target.predicate.supertypes())
                })
            }))
            .chain(
                self.additional_costs
                    .iter()
                    .chain(
                        self.mode_choice
                            .iter()
                            .flat_map(|choice| {
                                [
                                    choice.extension.entwine.as_ref(),
                                    choice.extension.escalate.as_ref(),
                                ]
                                .into_iter()
                                .flatten()
                            })
                            .flat_map(|cost| &cost.additional_costs),
                    )
                    .flat_map(costs::supertypes),
            )
            .chain(
                self.effects
                    .iter()
                    .chain(
                        self.mode_choice
                            .iter()
                            .flat_map(|choice| choice.modes.iter().flat_map(|mode| &mode.effects)),
                    )
                    .flat_map(EffectSpec::supertypes),
            )
    }

    pub(crate) fn referenced_keywords(&self) -> impl Iterator<Item = GrantedKeyword> + '_ {
        self.targets
            .iter()
            .flat_map(|target| target.predicate.keywords())
            .chain(self.trigger.iter().flat_map(|trigger| {
                trigger
                    .object_filter
                    .iter()
                    .flat_map(TargetSpecPredicate::keywords)
            }))
            .chain(
                self.resolution_sacrifice
                    .iter()
                    .flat_map(|sacrifice| sacrifice.predicate.keywords()),
            )
            .chain(
                self.resolution_object_choice
                    .iter()
                    .flat_map(|choice| choice.predicate.keywords()),
            )
            .chain(
                self.resolution_payment
                    .iter()
                    .flat_map(|payment| match &payment.cost {
                        ResolutionPaymentCostSpec::PerSelectedPermanent { selection, .. }
                        | ResolutionPaymentCostSpec::MoveSelectedPermanents { selection, .. } => {
                            selection.excluded_keywords.clone()
                        }
                        ResolutionPaymentCostSpec::Fixed(_)
                        | ResolutionPaymentCostSpec::FixedReflexive { .. }
                        | ResolutionPaymentCostSpec::AnyAmount
                        | ResolutionPaymentCostSpec::DynamicGeneric(_)
                        | ResolutionPaymentCostSpec::PerSourceCounter { .. }
                        | ResolutionPaymentCostSpec::PerSourceCounterLife { .. }
                        | ResolutionPaymentCostSpec::PerSourceCounterPlacement { .. }
                        | ResolutionPaymentCostSpec::PerSourceCounterAndLife { .. }
                        | ResolutionPaymentCostSpec::DiscardCards { .. }
                        | ResolutionPaymentCostSpec::MillCards { .. }
                        | ResolutionPaymentCostSpec::Life { .. }
                        | ResolutionPaymentCostSpec::PlayerCounters { .. }
                        | ResolutionPaymentCostSpec::CollectEvidence { .. }
                        | ResolutionPaymentCostSpec::AnteTopCardOfLibrary
                        | ResolutionPaymentCostSpec::SourceCounters { .. } => Vec::new(),
                    }),
            )
            .chain(
                self.mode_choice
                    .iter()
                    .filter(|choice| choice.extension.awaken.is_some())
                    .map(|_| GrantedKeyword::Haste),
            )
            .chain(
                self.effects
                    .iter()
                    .chain(self.mode_choice.iter().flat_map(|choice| {
                        choice.modes.iter().flat_map(|mode| mode.effects.iter())
                    }))
                    .flat_map(EffectSpec::keywords),
            )
            .chain(self.mode_choice.iter().flat_map(|choice| {
                choice.modes.iter().flat_map(|mode| {
                    mode.targets
                        .iter()
                        .flat_map(|target| target.predicate.keywords())
                })
            }))
            .chain(
                self.additional_costs
                    .iter()
                    .chain(
                        self.mode_choice
                            .iter()
                            .flat_map(|choice| [choice.extension.entwine.as_ref(), choice.extension.escalate.as_ref()].into_iter().flatten())
                            .flat_map(|cost| &cost.additional_costs),
                    )
                    .flat_map(costs::keywords),
            )
            .chain(
                self.trigger
                    .iter()
                    .filter_map(|trigger| match trigger.intervening_condition {
                        Some(crate::TriggerConditionSpec::AttachedObjectHasKeyword { keyword }) => {
                            Some(keyword)
                        }
                        Some(
                            crate::TriggerConditionSpec::AttachedObjectIsTapped
                            | crate::TriggerConditionSpec::NoPermanents { .. }
                            | crate::TriggerConditionSpec::SourceControllerPermanentLeftBattlefieldThisTurn
                            | crate::TriggerConditionSpec::SourceControllerCelebration
                            | crate::TriggerConditionSpec::SourceControllerAttackedThisTurn
                            | crate::TriggerConditionSpec::SourceControllerDidNotAttackThisTurn
                            | crate::TriggerConditionSpec::NoSpellsCastLastTurn
                            | crate::TriggerConditionSpec::PlayerCastTwoOrMoreSpellsLastTurn
                            | crate::TriggerConditionSpec::SourceHasNoCounter { .. }
                            | crate::TriggerConditionSpec::SpellManaSpentGreaterThanSourcePowerOrToughness
                            | crate::TriggerConditionSpec::SourceToughnessAtMost(_)
                            | crate::TriggerConditionSpec::DepartedObjectHadCounters
                            | crate::TriggerConditionSpec::EnteringCreatureGreaterPowerOrToughness
                            | crate::TriggerConditionSpec::SourceWasCast
                            | crate::TriggerConditionSpec::SourceWasEvoked
                            | crate::TriggerConditionSpec::SourceWasWebSlung
                            | crate::TriggerConditionSpec::SourceSpectaclePaid
                            | crate::TriggerConditionSpec::SourceProwlPaid
                            | crate::TriggerConditionSpec::SourceGiftPromised
                            | crate::TriggerConditionSpec::SourceWasBargained
                            | crate::TriggerConditionSpec::SourceCasualtyVariablePaid
                            | crate::TriggerConditionSpec::SourceCasualtyPaid(_)
                            | crate::TriggerConditionSpec::SourceOffspringPaid(_)
                            | crate::TriggerConditionSpec::SourceManaSpentAtLeast { .. }
                            | crate::TriggerConditionSpec::SourceChosenXAtLeast { .. }
                            | crate::TriggerConditionSpec::SourceWasKicked
                            | crate::TriggerConditionSpec::SourceControlledSincePreviousUpkeep
                            | crate::TriggerConditionSpec::SoulbondAvailable
                            | crate::TriggerConditionSpec::SourceNotRenowned
                            | crate::TriggerConditionSpec::SourceTributeNotPaid
                            | crate::TriggerConditionSpec::CaseUnsolved(_)
                            | crate::TriggerConditionSpec::SourceAttackedOrBlockedThisCombat
                            | crate::TriggerConditionSpec::UniqueGreatestLifePlayerExists
                            | crate::TriggerConditionSpec::PermanentCountParity { .. }
                            | crate::TriggerConditionSpec::OpponentControlsMoreLands
                            | crate::TriggerConditionSpec::All(_)
                            | crate::TriggerConditionSpec::MatchingPermanentsExist { .. }
                            | crate::TriggerConditionSpec::AttachedObjectHasRelatedPermanent { .. }
                            | crate::TriggerConditionSpec::MeldPartners,
                        )
                        | None => None,
                    }),
            )
            .chain(
                self.trigger
                    .iter()
                    .filter_map(|trigger| match trigger.observation_condition.as_ref().and_then(crate::TriggerObservationCondition::observation) {
                        Some(crate::TriggerObservationCondition::SourceHasKeyword(keyword)) => {
                            Some(*keyword)
                        }
                        _ => None,
                    }),
            )
    }

    pub(crate) fn referenced_tokens(&self) -> impl Iterator<Item = &crate::TokenSpec> {
        self.effects
            .iter()
            .chain(
                self.mode_choice
                    .iter()
                    .flat_map(|choice| choice.modes.iter().flat_map(|mode| mode.effects.iter())),
            )
            .flat_map(EffectSpec::tokens)
    }
}

impl EffectSpec {
    fn keywords(&self) -> Vec<GrantedKeyword> {
        let mut keywords = Vec::new();
        crate::effect_structure::walk_effects(self, &mut |effect| {
            keywords.extend(effect.local_keywords());
        });
        keywords
    }

    fn local_keywords(&self) -> Vec<GrantedKeyword> {
        match self {
            Self::CombatTargetPayment { unpaid_blockers_gain_first_strike: true, .. } => {
                vec![GrantedKeyword::Flying, GrantedKeyword::FirstStrike]
            }
            Self::LibraryTop(crate::LibraryTopAction::RevealCreatureWithCountersAndHexproof { .. }) => vec![GrantedKeyword::Hexproof],
            Self::ReplacementEffect(crate::ReplacementEffectSpec::AuraSacrificeForIndestructible) => vec![GrantedKeyword::Indestructible],
            Self::ReplacementEffect(crate::ReplacementEffectSpec::Riot) | Self::Earthbend { .. } => vec![GrantedKeyword::Haste],
            EffectSpec::Primitive(crate::EffectPrimitive::AssignDesignation { designation: crate::ObjectDesignation::Suspected, .. } | crate::EffectPrimitive::RemoveDesignation { designation: crate::ObjectDesignation::Suspected, .. }) => vec![GrantedKeyword::Menace],
            EffectSpec::ChangeSourceCounters { counter, .. }
            | EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters { counter: Some(counter), .. }) => {
                GrantedKeyword::COUNTERS.iter().find_map(|(kind, keyword)|
                    (kind == counter).then_some(*keyword)).into_iter().collect()
            }
            EffectSpec::StaticUntapRestriction(
                UntapRestrictionSubject::CreatureWithoutKeyword { keyword }
                | UntapRestrictionSubject::PermanentTypeAndKeyword { keyword, .. },
            )
            | EffectSpec::ExploitPayoff(crate::ExploitPayoff::SourceKeywordOnExploitedDeath { keyword })
            | EffectSpec::GrantKeyword { keyword, .. }
            | EffectSpec::RelatedObjectsGainKeyword { keyword, .. }
            | EffectSpec::RemoveKeywordFromAttachedWhileSource { keyword }
            | EffectSpec::RemoveKeyword { keyword, .. }
            | EffectSpec::StaticCantBeBlockedByPermanentTypes {
                restriction: crate::BlockerRestrictionSpec::Keyword(keyword),
            }
            | EffectSpec::StaticPowerToughness {
                keyword: Some(keyword),
                ..
            } => {
                vec![*keyword]
            }
            EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { rider: Some(keyword), .. }) => vec![*keyword],
            EffectSpec::StaticSelectedPermanentEffects { effects, .. } => effects
                .iter()
                .filter_map(|effect| match effect {
                    crate::StaticPermanentEffect::ChangeCardTypes { .. }
                    | crate::StaticPermanentEffect::ControlByMonarch
                    | crate::StaticPermanentEffect::RequireAttackEachCombatIfAble
                    | crate::StaticPermanentEffect::RestrictAttackOfSourceController
                    | crate::StaticPermanentEffect::RemoveAllAbilities
                    | crate::StaticPermanentEffect::SetCardName(_)
                    | crate::StaticPermanentEffect::SetColors(_)
                    | crate::StaticPermanentEffect::AddColor(_)
                     | crate::StaticPermanentEffect::ProtectionFromMulticolored { .. }
                    | crate::StaticPermanentEffect::GrantActivatedAbilitiesFromLandCardsInGraveyards
                    | crate::StaticPermanentEffect::SetSourceChosenColor
                    | crate::StaticPermanentEffect::AddSourceChosenColorToAllObjects => {
                        None
                    }
                    crate::StaticPermanentEffect::GrantKeyword(keyword)
                    | crate::StaticPermanentEffect::RemoveKeyword(keyword) => Some(*keyword),
                    crate::StaticPermanentEffect::RestrictAuraAttachment { .. }
                    | crate::StaticPermanentEffect::RestrictControllerChangeToOtherPlayers
                    | crate::StaticPermanentEffect::RestrictBlockersByPermanentTypes(_)
                    | crate::StaticPermanentEffect::RestrictBlockersByPermanentTypesOrColor { .. }
                    | crate::StaticPermanentEffect::RestrictAttackUnlessControllerSacrificesLand
                    | crate::StaticPermanentEffect::RestrictAttackUnlessControllerSacrificesBasicLands { .. }
                    | crate::StaticPermanentEffect::RestrictTargetingByPermanentTypes { .. }
                    | crate::StaticPermanentEffect::RestrictTargetingUnlessAttackedOrBlocked
                    | crate::StaticPermanentEffect::RestrictBlockUnlessControllerPays { .. }
                    | crate::StaticPermanentEffect::RestrictAttackUnlessControllerPays { .. }
                    | crate::StaticPermanentEffect::RestrictTargetingByColor { .. }
                    | crate::StaticPermanentEffect::SetBasePowerToughness { .. }
                    | crate::StaticPermanentEffect::ModifyPowerToughness { .. }
                                        | crate::StaticPermanentEffect::ModifyPowerToughnessSnowLands
                    | crate::StaticPermanentEffect::RestrictAttackersToAlone
                    | crate::StaticPermanentEffect::RestrictBlockersByColor(_)
                    | crate::StaticPermanentEffect::RestrictBlockersByPowerAtLeast { .. }
                    | crate::StaticPermanentEffect::RestrictBlockersByPowerAtLeastIfDefenderControlsSnowLand { .. }
                    | crate::StaticPermanentEffect::RestrictBlockersUnlessAttackingOwnerOrOwnersPermanent
                    | crate::StaticPermanentEffect::CombatParticipationRequirement { .. }
                    | crate::StaticPermanentEffect::BlockableOnlyByWalls
                    | crate::StaticPermanentEffect::CanBlockAnyNumber
                    | crate::StaticPermanentEffect::ReplaceLandManaWith(_)
                    | crate::StaticPermanentEffect::RestrictAttacking
                    | crate::StaticPermanentEffect::AssignCombatDamageEqualToToughness
                    | crate::StaticPermanentEffect::RequireAttackAttachedControllerEachCombatIfAble
                    | crate::StaticPermanentEffect::RestrictBlocking
                    | crate::StaticPermanentEffect::RestrictToAtMostOneBlocker
                    | crate::StaticPermanentEffect::AllowControllerIgnoreAttachedRestrictions { .. }
                    | crate::StaticPermanentEffect::RestrictActivatedAbilities
                    | crate::StaticPermanentEffect::RestrictAttackIfAttackedDuringControllersLastTurn
                    | crate::StaticPermanentEffect::RestrictControllerSpellCastingByPermanentType(
                        _,
                    )
                    | crate::StaticPermanentEffect::GrantChosenLandTypeLandwalk
                    | crate::StaticPermanentEffect::GrantSupertype(_)
                    | crate::StaticPermanentEffect::RemoveSupertype(_)
                    | crate::StaticPermanentEffect::GrantChosenSnowLandTypeLandwalk => None,
                })
                .collect(),
            EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {
                keyword: Some(constraint),
                ..
            }) => vec![constraint.keyword()],
            EffectSpec::AttackingTokenBatchWithDelayedSacrifice { token, .. } | EffectSpec::ConvertThenCreateToken { token } | EffectSpec::CreateToken { token, .. } | EffectSpec::CreateTokenWithAttachmentCounters { token } | EffectSpec::Primitive(crate::EffectPrimitive::TokenCreationAttached { token, .. } | crate::EffectPrimitive::TokenCreationWithSourceAttachment { token }) | EffectSpec::JobSelect(token) => token.keywords.clone(),
            EffectSpec::EntersChooseValues { choices: crate::ability_spec::EntryChoiceSpec::Characteristics(options) } => options
                .iter()
                .flat_map(|option| option.keywords.iter().copied())
                .collect(),
            _ => Vec::new(),
        }
    }

    pub(crate) fn tokens(&self) -> Vec<&crate::TokenSpec> {
        let mut tokens = Vec::new();
        crate::effect_structure::walk_effects(self, &mut |effect| {
            tokens.extend(effect.local_tokens());
        });
        tokens
    }

    fn local_tokens(&self) -> Vec<&crate::TokenSpec> {
        match self {
            Self::Primitive(crate::EffectPrimitive::Copy { copy, .. }) => vec![&copy.token],
            Self::Gift { token, .. } => token.iter().collect(),
            Self::TriggerPlayerChange {
                effect: crate::TriggerEffect::CreateTokenEqualToCapturedDamage { token, .. },
            }
            | Self::AttackingTokenBatchWithDelayedSacrifice { token, .. }
            | Self::Fabricate { token, .. }
            | Self::ConvertThenCreateToken { token }
            | Self::CreateToken { token, .. }
            | Self::CreateTokenWithAttachmentCounters { token }
            | Self::OfferAttackingCopiesForOtherOpponents { token }
            | Self::TokenCopyWithKeywordException { token, .. }
            | Self::JobSelect(token)
            | Self::Primitive(
                crate::EffectPrimitive::TokenCreationAttached { token, .. }
                | crate::EffectPrimitive::TokenCreationWithSourceAttachment { token }
                | crate::EffectPrimitive::CountersOrToken { token, .. },
            )
            | Self::Incubate { token, .. }
            | Self::Recruit { token }
            | Self::Amass { token, .. } => vec![token],
            Self::CountedObjects {
                consumer: crate::ability_spec::ObjectCountConsumer::CreateTokens { token },
                ..
            }
            | Self::Primitive(crate::EffectPrimitive::CountedTopReveal {
                reward: crate::compiler_parley::RevealReward::Token(token),
                ..
            }) => vec![token.as_ref()],
            _ => Vec::new(),
        }
    }
}

impl TargetSpecPredicate {
    fn excluded_targeting_source_name(&self) -> Option<&str> {
        match self {
            Self::SameController(inner) => inner.excluded_targeting_source_name(),
            Self::SpellCharacteristics {
                excluding_abilities_from_other_sources: Some((_, name)),
                ..
            } => Some(name),
            _ => None,
        }
    }

    fn permanent_types(&self) -> Vec<PermanentType> {
        match self {
            Self::FaceDownCreature | Self::NonCommanderCreature => vec![PermanentType::Creature],
            Self::ActivatedAbilityFromSourceTypes(types)
            | Self::OpponentPermanentTypes(types)
            | Self::PermanentTypes(types)
            | Self::PermanentEnteredThisTurn { types, .. }
            | Self::PermanentTypesOtherThanTarget {
                card_types: types, ..
            }
            | Self::SourceControllerPermanentTypes(types)
            | Self::SourceControllerZoneCards {
                card_types: types, ..
            }
            | Self::SourceControllerZoneCardsWithColors {
                card_types: types, ..
            }
            | Self::ZoneCards {
                card_types: types, ..
            }
            | Self::TargetPlayerZoneCards {
                card_types: types, ..
            }
            | Self::DefendingPlayerPermanentTypes(types)
            | Self::TeamworkConditionalManaValue { types, .. } => types.clone(),
            Self::PermanentTypeColors { card_types, .. }
            | Self::PermanentTypesOrSubtypes { card_types, .. } => card_types.clone(),
            Self::PermanentAttachedToTypes {
                attached_to_types, ..
            }
            | Self::PermanentAttachedToTypesByController {
                attached_to_types, ..
            } => attached_to_types.clone(),
            Self::PermanentTypesMatchingTarget { matching_types, .. } => matching_types.clone(),
            Self::SourceControllerZoneCardsWithTypesAndManaValue { card_types, .. } => {
                card_types.clone()
            }
            Self::ObjectNumericComparison(comparison) => comparison.required_types.clone(),
            Self::SpellType(card_type) => vec![*card_type],
            Self::SpellCharacteristics {
                required_types,
                excluding_abilities_from_other_sources,
                ..
            } => required_types
                .iter()
                .copied()
                .chain(
                    excluding_abilities_from_other_sources
                        .as_ref()
                        .map(|(kind, _)| *kind),
                )
                .collect(),
            Self::PermanentCharacteristics {
                required_types,
                excluded_types,
                ..
            } => required_types
                .iter()
                .chain(excluded_types)
                .copied()
                .collect(),
            Self::BlockingCreature
            | Self::CreatureWithoutSharedTypesWithTarget { .. }
            | Self::PermanentOtherThanTarget { .. }
            | Self::SourceControllerZoneCreatureCardsWithAnySubtype { .. }
            | Self::SourceControllerZoneCardsWithAnySubtype { .. }
            | Self::CreatureBlockedBySource
            | Self::CreatureBlockingOrBlockedBySource
            | Self::DefendingPlayerCreature
            | Self::AttackingSourceControllerCreature { .. }
            | Self::TappedCreature
            | Self::CreaturePowerAtMost(_)
            | Self::CreaturePowerToughness { .. }
            | Self::CreatureToughnessAtMost { .. }
            | Self::ActivePlayerContinuousCreatureWithoutSubtype(_) => {
                vec![PermanentType::Creature]
            }
            _ => Vec::new(),
        }
    }

    fn card_type_names(&self) -> Vec<&str> {
        match self {
            Self::ZonePermanentCards { .. } => {
                vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES.to_vec()
            }
            Self::SourceControllerZoneCardsWithSubtypesAndManaValue { card_types, .. } => {
                card_types.names()
            }
            Self::GiftConditionalSpellTypes(card_types)
            | Self::SpellCardTypes(card_types)
            | Self::SpellCardTypesControlledBySourceController(card_types)
            | Self::SourceControllerZoneCardTypes { card_types, .. }
            | Self::SpellTargetingSourceControllerPermanent { card_types, .. }
            | Self::SpellCardTypesTargetingSourceControllerPermanent { card_types, .. } => {
                card_types.iter().map(String::as_str).collect()
            }
            _ => Vec::new(),
        }
    }

    fn subtypes(&self) -> Vec<&str> {
        match self {
            Self::PermanentSubtype(subtype) | Self::PermanentWithoutSubtype(subtype) => {
                vec![subtype]
            }
            Self::SpellSubtypes(subtypes)
            | Self::PermanentSubtypes(subtypes)
            | Self::PermanentTypesOrSubtypes { subtypes, .. }
            | Self::SpellTargetingSourceControllerPermanent { subtypes, .. } => {
                subtypes.iter().map(String::as_str).collect()
            }
            Self::PermanentAttachedToTypes {
                required_subtypes, ..
            }
            | Self::PermanentAttachedToTypesByController {
                required_subtypes, ..
            }
            | Self::SourceControllerZoneCreatureCardsWithAnySubtype {
                subtypes: required_subtypes,
                ..
            }
            | Self::SourceControllerZoneCardsWithAnySubtype {
                subtypes: required_subtypes,
                ..
            }
            | Self::SourceControllerZoneCardsWithSubtypesAndManaValue {
                required_subtypes, ..
            }
            | Self::ZonePermanentCards {
                required_subtypes, ..
            }
            | Self::ZoneCards {
                required_subtypes, ..
            } => required_subtypes.iter().map(String::as_str).collect(),
            Self::ActivePlayerContinuousCreatureWithoutSubtype(subtype) => vec![subtype],
            Self::PermanentCharacteristics {
                required_subtypes,
                excluded_subtypes,
                ..
            } => required_subtypes
                .iter()
                .chain(excluded_subtypes)
                .map(String::as_str)
                .collect(),
            Self::SpellCardTypesTargetingSourceControllerPermanent { aura, .. } => {
                aura.then_some("Aura").into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    fn supertypes(&self) -> Vec<&str> {
        match self {
            Self::PermanentCharacteristics {
                required_supertypes,
                excluded_supertypes,
                ..
            } => required_supertypes
                .iter()
                .chain(excluded_supertypes)
                .map(String::as_str)
                .collect(),
            Self::ZoneCards {
                required_supertypes,
                ..
            } => required_supertypes.iter().map(String::as_str).collect(),
            _ => Vec::new(),
        }
    }

    fn keywords(&self) -> Vec<GrantedKeyword> {
        match self {
            Self::PermanentCharacteristics {
                required_keywords,
                excluded_keywords,
                ..
            } => required_keywords
                .iter()
                .chain(excluded_keywords)
                .copied()
                .collect(),
            Self::AttackingSourceControllerCreature { excluded_keywords } => {
                excluded_keywords.clone()
            }
            _ => Vec::new(),
        }
    }
}

impl EffectSpec {
    fn supertypes(&self) -> Vec<&str> {
        let mut supertypes = Vec::new();
        crate::effect_structure::walk_effects(self, &mut |effect| match effect {
            Self::Primitive(crate::EffectPrimitive::ScaleCharacteristics {
                count: CountBasis::SelectedObjects(count),
                selector,
                ..
            }) => {
                supertypes.extend(selector.supertype.map(crate::Supertype::oracle_name));
                supertypes.extend(count.supertype.map(crate::Supertype::oracle_name));
            }
            Self::StaticPowerToughness { selector, .. }
            | Self::Primitive(crate::EffectPrimitive::ScaleCharacteristicsByCounters {
                selector,
                ..
            })
            | Self::StaticAnimateBasicLand { selector, .. } => {
                supertypes.extend(selector.supertype.map(crate::Supertype::oracle_name));
            }
            Self::StaticSelectedPermanentEffects { selector, effects } => {
                supertypes.extend(supertype_references::selected(selector, effects));
            }
            Self::Conditional { condition, .. } => {
                let mut condition = condition;
                while let crate::EffectCondition::Not(inner) = condition {
                    condition = inner;
                }
                if matches!(
                    condition,
                    crate::EffectCondition::SourceControllerControlsSnowLand
                ) {
                    supertypes.push("Snow");
                }
            }
            _ => {}
        });
        supertypes
    }

    fn permanent_types(&self) -> Vec<PermanentType> {
        let mut types = Vec::new();
        crate::effect_structure::walk_effects(self, &mut |effect| {
            types.extend(effect.local_permanent_types());
        });
        types
    }

    fn local_permanent_types(&self) -> Vec<PermanentType> {
        match self {
            Self::ReversibleAuraForm { .. }
            | Self::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
                followup: Some(crate::SourceMovementFollowup::AttachOrBecomeNonAura { .. }), ..
            })) => vec![PermanentType::Enchantment],
            Self::EntersAsCopy { permanent_type, add_card_type, .. } =>
                std::iter::once(*permanent_type).chain(*add_card_type).collect(),
            Self::Earthbend { .. } => vec![PermanentType::Land, PermanentType::Creature],
            Self::PublicObjectChoice { selection, .. } => selection.filters.iter().filter_map(|filter| {
                use vizier_content_magic::public_object_selection::Filter;
                match filter {
                    Filter::CardType(kind) | Filter::NonCardType(kind) => Some(*kind),
                    Filter::ControlledByChooser | Filter::Color(_) | Filter::OtherThanSource | Filter::Nontoken | Filter::Tapped(_) => None,
                }
            }).collect(),
            Self::Conditional { condition, .. } => condition_permanent_types(condition),
            Self::ControlledBasicLandDamage { .. }
            | Self::TriggerPlayerChange {
                effect: crate::TriggerEffect::DealDamageEqualToControlledBasicLands { .. },
            }
            | Self::TapUntappedBasicLandsAndDealDamage { .. } => vec![PermanentType::Land],
            Self::EvenlyDividedDamage {
                recipients: crate::EvenlyDividedDamageRecipients::TargetControllerCreatures,
                ..
            }
            | Self::StaticDamageInterception {
                source: crate::StaticDamageSource::UnblockedCreature,
                ..
            } => {
                vec![PermanentType::Creature]
            }
            Self::Primitive(crate::EffectPrimitive::MassDamage {
                permanent_types, ..
            })
            | Self::StaticDamageInterception {
                source: crate::StaticDamageSource::PermanentTypes(permanent_types)
                    | crate::StaticDamageSource::BattlefieldTypes(permanent_types),
                ..
            }
            | Self::StaticCantBeBlockedByPermanentTypes {
                restriction: crate::BlockerRestrictionSpec::PermanentTypes(permanent_types),
            } => permanent_types.clone(),
            Self::StaticEffectDiscardMayTopdeck(
                crate::StaticRuleEffect::OpponentsPermanentTypesEnterTapped { permanent_types }
                | crate::StaticRuleEffect::PermanentTypesEnterTapped { permanent_types },
            ) => {
                permanent_types.clone()
            }
            Self::ObjectSetZoneChange {
                selection: crate::ObjectSetZoneChangeSelection::DamageDeathArrivalsThisTurn {
                    permanent_type, ..
                },
                ..
            } => vec![*permanent_type],
            Self::ObjectSetZoneChange {
                selection: crate::ObjectSetZoneChangeSelection::Region(selector), ..
            }
            | Self::SacrificeObjectSet { selector, .. }
            | Self::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { selection: crate::MagicCharacteristicSetSelection { selector: Some(selector), .. }, .. }) => selector.permanent_types.clone(),
            Self::ObjectSetZoneChange {
                selection: crate::ObjectSetZoneChangeSelection::Operand(selector), ..
            }
            | Self::ForEachObjectSet { selector, .. } => selector.region_selector()
                .map_or_else(Vec::new, |selector| selector.permanent_types.clone()),
            Self::AnimateObjectSet { selector, card_types, .. } => selector
                .permanent_types
                .iter()
                .copied()
                .chain(card_types.iter().copied())
                .collect(),
            Self::PaymentProtectedDestruction {
                selection: crate::DestructionPaymentSelection::Set(selector),
                ..
            } => selector.permanent_types.clone(),
            Self::DestroyObjectSet { selector, .. }
            | Self::Primitive(crate::EffectPrimitive::MoveObjectSet { selection: crate::MagicMovementSetSelection { selector, .. }, .. })
            | Self::ChooseAndDestroyOneObject { selector, .. }
            | Self::MayAttachObject { selector, .. }
            | Self::ForEachObjectSetManaAndLife { selector, .. } => {
                selector.permanent_types.clone()
            }
            Self::Incubate {
                amount: crate::ResolutionNumberExpression::SourceCharacteristicCount { count },
                token,
            } => {
                let mut types = token.permanent_types.clone();
                types.extend(characteristic_permanent_types(
                    Some(&CharacteristicExpression::Count(*count)),
                    None,
                ));
                types
            }
            Self::TriggerPlayerChange {
                effect: crate::TriggerEffect::CreateTokenEqualToCapturedDamage { token, .. },
            }
            | Self::AttackingTokenBatchWithDelayedSacrifice { token, .. } | Self::ConvertThenCreateToken { token } | Self::CreateToken { token, .. } | Self::Primitive(crate::EffectPrimitive::TokenCreationAttached { token, .. } | crate::EffectPrimitive::TokenCreationWithSourceAttachment { token }) | Self::CreateTokenWithAttachmentCounters { token } | Self::JobSelect(token) | Self::Recruit { token } | Self::Amass { token, .. } =>
                token.permanent_types.clone(),
            Self::Incubate { token, amount } => {
                let mut types = token.permanent_types.clone();
                if matches!(amount, crate::ResolutionNumberExpression::SourceCharacteristicCount { count: CharacteristicCount::SourceControllerLands }) {
                    types.push(PermanentType::Land);
                }
                types
            }
            Self::DestroyAll {
                selector:
                    PermanentSelector::CardTypes(types)
                    | PermanentSelector::CardTypesAtMostManaValue(types, _)
                    | PermanentSelector::CardTypesWithoutColor(types, _),
                ..
            } => types.clone(),
            Self::StaticSelectedPermanentEffects { selector, effects } => selector
                .permanent_types
                .iter()
                .copied()
                .chain(effects.iter().flat_map(|effect| match effect {
                    crate::StaticPermanentEffect::ChangeCardTypes { card_types: types, .. }
                    | crate::StaticPermanentEffect::RestrictBlockersByPermanentTypes(types)
                    | crate::StaticPermanentEffect::RestrictBlockersByPermanentTypesOrColor {
                        permanent_types: types,
                        ..
                    }
                    | crate::StaticPermanentEffect::RestrictTargetingByPermanentTypes {
                        permanent_types: types,
                        ..
                    } => types.iter().copied(),
                    crate::StaticPermanentEffect::RemoveAllAbilities
                    | crate::StaticPermanentEffect::ControlByMonarch
                    | crate::StaticPermanentEffect::GrantKeyword(_)
                    | crate::StaticPermanentEffect::RequireAttackEachCombatIfAble
                    | crate::StaticPermanentEffect::RestrictAttackOfSourceController
                    | crate::StaticPermanentEffect::SetCardName(_)
                    | crate::StaticPermanentEffect::SetColors(_)
                    | crate::StaticPermanentEffect::AddColor(_)
                     | crate::StaticPermanentEffect::ProtectionFromMulticolored { .. }
                    | crate::StaticPermanentEffect::GrantActivatedAbilitiesFromLandCardsInGraveyards
                    | crate::StaticPermanentEffect::SetSourceChosenColor
                    | crate::StaticPermanentEffect::AddSourceChosenColorToAllObjects
                    | crate::StaticPermanentEffect::CanBlockAnyNumber
                    | crate::StaticPermanentEffect::RemoveKeyword(_)
                    | crate::StaticPermanentEffect::GrantSupertype(_)
                    | crate::StaticPermanentEffect::RemoveSupertype(_)
                    | crate::StaticPermanentEffect::RestrictAuraAttachment { .. }
                    | crate::StaticPermanentEffect::RestrictControllerChangeToOtherPlayers
                    | crate::StaticPermanentEffect::RestrictAttackUnlessControllerSacrificesLand
                    | crate::StaticPermanentEffect::RestrictTargetingUnlessAttackedOrBlocked
                    | crate::StaticPermanentEffect::RestrictBlockUnlessControllerPays { .. }
                    | crate::StaticPermanentEffect::RestrictAttackUnlessControllerPays { .. }
                    | crate::StaticPermanentEffect::RestrictAttackUnlessControllerSacrificesBasicLands { .. }
                    | crate::StaticPermanentEffect::SetBasePowerToughness { .. }
                    | crate::StaticPermanentEffect::ModifyPowerToughness { .. }
                    | crate::StaticPermanentEffect::ModifyPowerToughnessSnowLands
                    | crate::StaticPermanentEffect::RestrictAttackersToAlone
                    | crate::StaticPermanentEffect::RestrictBlockersByColor(_)
                    | crate::StaticPermanentEffect::RestrictBlockersByPowerAtLeast { .. }
                    | crate::StaticPermanentEffect::RestrictBlockersByPowerAtLeastIfDefenderControlsSnowLand { .. }
                    | crate::StaticPermanentEffect::RestrictBlockersUnlessAttackingOwnerOrOwnersPermanent
                    | crate::StaticPermanentEffect::CombatParticipationRequirement { .. }
                    | crate::StaticPermanentEffect::BlockableOnlyByWalls
                    | crate::StaticPermanentEffect::ReplaceLandManaWith(_)
                    | crate::StaticPermanentEffect::RestrictAttacking
                    | crate::StaticPermanentEffect::AssignCombatDamageEqualToToughness
                    | crate::StaticPermanentEffect::RequireAttackAttachedControllerEachCombatIfAble
                    | crate::StaticPermanentEffect::RestrictBlocking
                    | crate::StaticPermanentEffect::RestrictToAtMostOneBlocker
                    | crate::StaticPermanentEffect::AllowControllerIgnoreAttachedRestrictions { .. }
                    | crate::StaticPermanentEffect::RestrictActivatedAbilities
                    | crate::StaticPermanentEffect::RestrictAttackIfAttackedDuringControllersLastTurn
                    | crate::StaticPermanentEffect::RestrictControllerSpellCastingByPermanentType(
                        _,
                    )
                    | crate::StaticPermanentEffect::RestrictTargetingByColor { .. }
                    | crate::StaticPermanentEffect::GrantChosenLandTypeLandwalk
                    | crate::StaticPermanentEffect::GrantChosenSnowLandTypeLandwalk => {
                        [].iter().copied()
                    }
                }))
                .collect(),
            Self::StaticPowerToughness { selector, .. }
            | Self::Primitive(crate::EffectPrimitive::ScaleCharacteristicsByCounters { selector, .. })
            | Self::StaticGrantAbility { selector, .. }
            | Self::StaticControl { selector }
            | Self::StaticBasicLandType { selector, .. }
            | Self::BasicLandManaReplacement { selector, .. }
            | Self::StaticAttachedChosenBasicLandType { selector }
            | Self::StaticRemoveAllAbilities { selector, .. }
            | Self::StaticAttachedProtectionFromColor { selector, .. }
            | Self::StaticAttachedBlockableOnlyByWalls { selector }
            | Self::StaticAttachedMustBeBlockedByAllAble { selector, .. }
            | Self::CanAttackAsThoughNoDefenderUntilEndOfTurn { selector: Some(selector) }
            | Self::StaticAttachedCanAttackAsThoughHaste { selector, .. } => {
                selector.permanent_types.clone()
            }
            Self::StaticAnimateBasicLand { selector, .. }
            | Self::StaticAnimateNoncreatureArtifactManaValue { selector, .. } => selector.permanent_types
                .iter().copied().chain([PermanentType::Creature]).collect(),
            Self::Primitive(crate::EffectPrimitive::ScaleCharacteristics { count: CountBasis::SelectedObjects(count), selector, .. }) => {
                selector.permanent_types.iter().chain(&count.permanent_types).copied().collect()
            }
            Self::Primitive(crate::EffectPrimitive::ScaleCharacteristics { count: CountBasis::Measure(count) | CountBasis::SubjectMeasure(count), selector, .. }) => {
                let mut types = selector.permanent_types.clone();
                types.extend(characteristic_permanent_types(Some(&CharacteristicExpression::Count(*count)), None));
                types
            }
            Self::Primitive(crate::EffectPrimitive::ProduceResources { dynamic_count: Some(crate::ResolutionNumberExpression::SourceCharacteristicCount { count }), .. }) => characteristic_permanent_types(Some(&CharacteristicExpression::Count(*count)), None),
            Self::Primitive(crate::EffectPrimitive::DefineCharacteristics { definitions: crate::CharacteristicValues { values: [power, toughness], keys: std::marker::PhantomData } }) => {
                characteristic_permanent_types(power.as_ref(), toughness.as_ref())
            }
            Self::Cloak(_)
            | Self::Manifest { .. }
            | Self::StaticUntapRestriction(
                UntapRestrictionSubject::CreaturePowerAtLeast { .. }
                | UntapRestrictionSubject::CreatureWithoutKeyword { .. },
            ) => vec![PermanentType::Creature],
            Self::ChangeCardTypes { card_types, .. } => card_types.clone(),
            Self::StaticUntapRestriction(
                UntapRestrictionSubject::PermanentTypeAndColor { permanent_type, .. }
                | UntapRestrictionSubject::PermanentTypeAndBasicLandType { permanent_type, .. }
                | UntapRestrictionSubject::PermanentTypeAndKeyword { permanent_type, .. },
            )
            | Self::StaticUntapMaximum { permanent_type, .. }
            | Self::Primitive(crate::EffectPrimitive::PreventDamage {
                source: crate::DamageSourceSpec::ChosenPermanentType(permanent_type),
                ..
            }
            | crate::EffectPrimitive::ReplaceDamage {
                source: crate::DamageSourceSpec::ChosenPermanentType(permanent_type),
                ..
            }) => {
                vec![*permanent_type]
            }
            Self::StaticActivatedAbilityCostModification { selector, .. } => match selector {
                crate::ActivatedCostScope::Permanent(selector) => vec![selector.permanent_type],
                crate::ActivatedCostScope::ControllerNonmana => Vec::new(),
            }
            Self::SetBasicLandTypeUntilSourceLeaves { .. }
            | Self::StaticAttachedPowerToughnessHalfControllerBasicLands { .. } => {
                vec![PermanentType::Land]
            }
            _ => Vec::new(),
        }
    }

    fn subtypes(&self) -> impl Iterator<Item = &str> {
        let mut subtypes = Vec::new();
        crate::effect_structure::walk_effects(self, &mut |effect| {
            subtypes.extend(effect.local_subtypes());
        });
        subtypes.into_iter()
    }

    fn local_subtypes(&self) -> impl Iterator<Item = &str> {
        if let Some(subtypes) = implicit_effect_subtypes(self) {
            return subtypes;
        }
        let selector = match self {
            Self::SelectedLibraryEffects {
                selection:
                    crate::ability_spec::LibrarySelection::Instruction {
                        count: Some(crate::ability_spec::LibrarySearchCount::Objects(selector)),
                        ..
                    },
                ..
            } => {
                return EitherSubtypeIter::Named(selector.required_subtypes.iter());
            }
            Self::Primitive(crate::EffectPrimitive::MassDamage {
                required_subtypes,
                excluded_subtypes,
                ..
            }) => {
                return EitherSubtypeIter::Many(
                    required_subtypes
                        .iter()
                        .chain(excluded_subtypes)
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .into_iter(),
                );
            }
            Self::HandCreatureCombatEntry { subtypes } => {
                return EitherSubtypeIter::Named(subtypes.iter());
            }
            Self::TargetPumpThenOptionalEquipment { subtype, .. } => {
                return EitherSubtypeIter::Many(vec![subtype.as_str(), "Equipment"].into_iter());
            }
            Self::EntersWithCounters {
                count:
                    crate::EntryCounterAmount::Counted {
                        count: crate::EntryCounterCountSpec::Subtype(subtype),
                        ..
                    },
                ..
            } => return EitherSubtypeIter::One(Some(subtype)),
            Self::DestroyAll {
                selector: PermanentSelector::BasicLandTypes(subtypes),
                ..
            }
            | Self::ResolveLandDestructionPayment {
                selector: PermanentSelector::BasicLandTypes(subtypes),
                ..
            } => {
                return EitherSubtypeIter::Basic(subtypes.iter());
            }
            Self::StaticUntapRestriction(
                UntapRestrictionSubject::PermanentTypeAndBasicLandType { land_type, .. },
            )
            | Self::ControlledBasicLandDamage { land_type, .. }
            | Self::StaticAttackUnlessDefenderControlsBasicLand(land_type)
            | Self::PutCounterSetBasicLandType { land_type, .. }
            | Self::SetBasicLandTypeUntilSourceLeaves { land_type, .. }
            | Self::TapUntappedBasicLandsAndDealDamage { land_type, .. } => {
                return EitherSubtypeIter::One(Some(land_type.oracle_name()));
            }
            Self::StaticBasicLandType {
                land_type,
                selector,
                ..
            }
            | Self::StaticAttachedPowerToughnessHalfControllerBasicLands {
                land_type,
                selector,
            } => {
                return EitherSubtypeIter::Many(
                    std::iter::once(land_type.oracle_name())
                        .chain(selector.subtypes.iter().map(String::as_str))
                        .collect::<Vec<_>>()
                        .into_iter(),
                );
            }
            Self::Primitive(crate::EffectPrimitive::ScaleCharacteristics {
                count: CountBasis::SelectedObjects(count),
                selector,
                ..
            }) => {
                return EitherSubtypeIter::NamedPair(
                    selector.subtypes.iter().chain(&count.subtypes),
                );
            }
            Self::StaticPowerToughness { selector, .. }
            | Self::Primitive(crate::EffectPrimitive::ScaleCharacteristicsByCounters {
                selector,
                ..
            })
            | Self::StaticAnimateBasicLand { selector, .. }
            | Self::StaticGrantAbility { selector, .. }
            | Self::StaticControl { selector }
            | Self::BasicLandManaReplacement { selector, .. }
            | Self::StaticAttachedChosenBasicLandType { selector }
            | Self::StaticAnimateNoncreatureArtifactManaValue { selector, .. }
            | Self::StaticRemoveAllAbilities { selector, .. }
            | Self::StaticAttachedProtectionFromColor { selector, .. }
            | Self::StaticAttachedBlockableOnlyByWalls { selector }
            | Self::StaticAttachedMustBeBlockedByAllAble { selector, .. }
            | Self::CanAttackAsThoughNoDefenderUntilEndOfTurn {
                selector: Some(selector),
            }
            | Self::StaticAttachedCanAttackAsThoughHaste { selector, .. } => selector,
            Self::StaticSelectedPermanentEffects { selector, effects } => {
                return EitherSubtypeIter::Many(
                    selected_effect_subtypes(selector, effects).into_iter(),
                );
            }
            Self::SacrificeObjectSet { selector, .. } => {
                let subtypes = selector
                    .required_subtypes
                    .iter()
                    .chain(&selector.excluded_subtypes)
                    .map(String::as_str)
                    .collect::<Vec<_>>();
                return EitherSubtypeIter::Many(subtypes.into_iter());
            }
            Self::ObjectSetZoneChange {
                selection: crate::ObjectSetZoneChangeSelection::Operand(selector),
                ..
            }
            | Self::ForEachObjectSet { selector, .. } => {
                return selector
                    .region_selector()
                    .map_or(EitherSubtypeIter::One(None), |selector| {
                        object_set_subtypes(selector, None)
                    });
            }
            Self::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                selection:
                    crate::MagicCharacteristicSetSelection {
                        selector: Some(selector),
                        ..
                    },
                ..
            }) => {
                return EitherSubtypeIter::Many(
                    selector
                        .required_subtypes
                        .iter()
                        .chain(&selector.excluded_subtypes)
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .into_iter(),
                );
            }
            Self::AnimateObjectSet {
                selector, subtype, ..
            } => return object_set_subtypes(selector, subtype.as_deref()),
            Self::Primitive(crate::EffectPrimitive::DefineCharacteristics {
                definitions:
                    crate::CharacteristicValues {
                        values: [power, toughness],
                        keys: std::marker::PhantomData,
                    },
            }) => {
                return EitherSubtypeIter::Many(
                    characteristic_subtypes(power.as_ref(), toughness.as_ref()).into_iter(),
                );
            }
            Self::StaticCantBeBlockedByWalls(crate::ability_spec::BlockProhibition::Walls) => {
                return EitherSubtypeIter::One(Some("Wall"));
            }
            Self::StaticLandwalkSubtype { subtype } | Self::SnowLandwalkSubtype { subtype } => {
                return EitherSubtypeIter::One(Some(subtype.as_str()));
            }
            Self::StaticDamageInterception {
                source:
                    crate::StaticDamageSource::Subtype(subtype)
                    | crate::StaticDamageSource::BattlefieldSubtype(subtype),
                ..
            } => return EitherSubtypeIter::One(Some(subtype.as_str())),
            Self::TriggerPlayerChange {
                effect:
                    crate::TriggerEffect::DealDamageEqualToControlledBasicLands { land_type, .. },
            } => return EitherSubtypeIter::One(Some(land_type.oracle_name())),
            Self::TriggerPlayerChange {
                effect: crate::TriggerEffect::CreateTokenEqualToCapturedDamage { token, .. },
            }
            | Self::AttackingTokenBatchWithDelayedSacrifice { token, .. }
            | Self::ConvertThenCreateToken { token }
            | Self::CreateToken { token, .. }
            | Self::CreateTokenWithAttachmentCounters { token }
            | Self::JobSelect(token)
            | Self::Primitive(
                crate::EffectPrimitive::TokenCreationAttached { token, .. }
                | crate::EffectPrimitive::TokenCreationWithSourceAttachment { token }
                | crate::EffectPrimitive::CountersOrToken { token, .. },
            )
            | Self::Incubate { token, .. }
            | Self::Recruit { token }
            | Self::Amass { token, .. } => {
                return EitherSubtypeIter::Named(token.subtypes.iter());
            }
            Self::EntersChooseValues {
                choices: crate::ability_spec::EntryChoiceSpec::Characteristics(options),
            } => {
                return EitherSubtypeIter::Many(
                    options
                        .iter()
                        .filter_map(|option| option.add_subtype.as_deref())
                        .collect::<Vec<_>>()
                        .into_iter(),
                );
            }
            Self::PaymentProtectedDestruction {
                selection: crate::DestructionPaymentSelection::Set(selector),
                ..
            } => {
                return EitherSubtypeIter::NamedPair(
                    selector
                        .required_subtypes
                        .iter()
                        .chain(selector.excluded_subtypes.iter()),
                );
            }
            Self::DestroyRelatedObjects { selector, .. } => {
                return EitherSubtypeIter::Many(
                    related_object_filters::subtypes(selector).into_iter(),
                );
            }
            Self::ObjectSetZoneChange {
                selection: crate::ObjectSetZoneChangeSelection::Region(selector),
                ..
            }
            | Self::DestroyObjectSet { selector, .. }
            | Self::ChooseAndDestroyOneObject { selector, .. }
            | Self::MayAttachObject { selector, .. }
            | Self::ForEachObjectSetManaAndLife { selector, .. } => {
                return EitherSubtypeIter::NamedPair(
                    selector
                        .required_subtypes
                        .iter()
                        .chain(selector.excluded_subtypes.iter()),
                );
            }
            Self::ChangeCardTypes { subtype, .. } => {
                return EitherSubtypeIter::One(subtype.as_deref());
            }
            _ => return EitherSubtypeIter::Empty,
        };
        EitherSubtypeIter::Named(selector.subtypes.iter())
    }
}

fn condition_subtypes(condition: &crate::EffectCondition) -> Vec<&str> {
    let mut subtypes = Vec::new();
    subtypes.extend(condition.referenced_subtype());
    if let Some(selector) = condition.object_set() {
        subtypes.extend(
            selector
                .required_subtypes
                .iter()
                .chain(&selector.excluded_subtypes)
                .map(String::as_str),
        );
    }
    let mut condition = condition;
    while let crate::EffectCondition::Not(inner) = condition {
        condition = inner;
    }
    if let crate::EffectCondition::AttachedObjectIsBasicLand(land_type) = condition {
        subtypes.push(land_type.oracle_name());
    }
    subtypes
}

fn object_set_subtypes<'a>(
    selector: &'a ObjectSetSelector,
    subtype: Option<&'a str>,
) -> EitherSubtypeIter<'a> {
    let mut subtypes = selector
        .required_subtypes
        .iter()
        .chain(&selector.excluded_subtypes)
        .map(String::as_str)
        .collect::<Vec<_>>();
    if let Some(subtype) = subtype {
        subtypes.push(subtype);
    }
    EitherSubtypeIter::Many(subtypes.into_iter())
}

include!("ability_characteristic_references.rs");

fn condition_permanent_types(condition: &crate::EffectCondition) -> Vec<PermanentType> {
    let mut types = Vec::new();
    if let Some(selector) = condition.object_set() {
        types.extend(&selector.permanent_types);
    }
    let mut condition = condition;
    while let crate::EffectCondition::Not(inner) = condition {
        condition = inner;
    }
    if matches!(
        condition,
        crate::EffectCondition::AttachedObjectIsBasicLand(_)
            | crate::EffectCondition::SourceControllerControlsSnowLand
    ) {
        types.push(PermanentType::Land);
    }
    types
}

fn implicit_effect_subtypes(effect: &EffectSpec) -> Option<EitherSubtypeIter<'_>> {
    Some(match effect {
        EffectSpec::StaticEffectDiscardMayTopdeck(
            crate::StaticRuleEffect::OpponentsMustChooseFlagbearer,
        ) => EitherSubtypeIter::Many(vec!["Flagbearer"].into_iter()),
        EffectSpec::AuraAttachment | EffectSpec::ReversibleAuraForm { .. } => {
            EitherSubtypeIter::Many(vec!["Aura"].into_iter())
        }
        EffectSpec::Conditional { condition, .. } => {
            EitherSubtypeIter::Many(condition_subtypes(condition).into_iter())
        }
        _ => return None,
    })
}
