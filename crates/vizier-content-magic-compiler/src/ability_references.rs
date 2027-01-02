#[path = "ability_reference_static_keywords.rs"]
mod static_keywords;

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
    /// The cost parts that the ability and its resolution payment name.
    fn paid_costs(&self) -> impl Iterator<Item = &crate::AdditionalCostSpec> {
        self.additional_costs.iter().chain(
            self.resolution_payment
                .iter()
                .flat_map(|payment| payment.cost.parts()),
        )
    }

    fn object_choices(&self) -> impl Iterator<Item = &crate::ResolutionObjectChoiceSpec> {
        self.resolution_object_choice
            .iter()
            .chain(self.mode_choice.iter().flat_map(|choice| {
                choice
                    .extension
                    .object_choices
                    .iter()
                    .filter_map(Option::as_deref)
            }))
    }
    fn mana_restriction_specs(&self) -> impl Iterator<Item = crate::ManaSpendRestrictionSpec> + '_ {
        self.activation
            .iter()
            .flat_map(|activation| &activation.mana_spend_restrictions)
            .chain(&self.resolution_mana_spend_restrictions)
            .copied()
    }

    /// The qualities of predicate terms and riders, each with the card type
    /// that a rider conjoins.
    fn mana_qualities(
        &self,
    ) -> impl Iterator<Item = (crate::ManaSpendQualitySpec, Option<crate::RegionCardType>)> + '_
    {
        self.mana_restriction_specs()
            .filter_map(|restriction| {
                if let crate::ManaSpendRestrictionSpec::Predicate(predicate) = restriction {
                    Some(predicate)
                } else {
                    None
                }
            })
            .flat_map(|predicate| {
                let terms = predicate.terms.into_iter().flatten().filter_map(|term| {
                    if let crate::ManaSpendAtom::Quality(quality) = term.atom {
                        Some((quality, None))
                    } else {
                        None
                    }
                });
                let riders = predicate
                    .riders
                    .into_iter()
                    .flatten()
                    .filter_map(|rider| rider.spell)
                    .map(|spell| (spell.quality, spell.card_type));
                terms.chain(riders)
            })
    }

    fn mana_restriction_types(&self) -> impl Iterator<Item = crate::RegionCardType> + '_ {
        self.mana_qualities().flat_map(|(quality, card_type)| {
            let quality = if let crate::ManaSpendQualitySpec::CardType(kind) = quality {
                Some(kind)
            } else {
                None
            };
            [quality, card_type].into_iter().flatten()
        })
    }

    pub(crate) fn referenced_permanent_types(&self) -> impl Iterator<Item = PermanentType> + '_ {
        self.mana_restriction_types()
            .filter_map(|kind| match kind {
                crate::RegionCardType::Permanent(permanent) => Some(permanent),
                crate::RegionCardType::Instant | crate::RegionCardType::Sorcery | crate::RegionCardType::Battle => None,
            })
            .chain(
                self.targets
                    .iter()
                    .flat_map(|target| target.predicate.permanent_types()),
            )
            .chain(self.trigger.iter().flat_map(|trigger| {
                trigger
                    .event_filters()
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
                            | crate::TriggerConditionSpec::CastFact(_)
                            | crate::TriggerConditionSpec::SourceWasEvoked
                            | crate::TriggerConditionSpec::SourceImpending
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
                            | crate::TriggerConditionSpec::AttachedObjectHasRelatedPermanent { .. }
                            | crate::TriggerConditionSpec::Program(_) => Vec::new(),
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
                        | ResolutionPaymentCostSpec::MoveSelectedCards { .. }
| ResolutionPaymentCostSpec::CostList { .. }
                        | ResolutionPaymentCostSpec::FixedReflexive { .. }
                        | ResolutionPaymentCostSpec::AnyAmount
                        | ResolutionPaymentCostSpec::AnyLife { .. }
                        | ResolutionPaymentCostSpec::DynamicGeneric(_)
                        | ResolutionPaymentCostSpec::PerSourceCounter { .. }
                        | ResolutionPaymentCostSpec::SourcePowerLife
                        | ResolutionPaymentCostSpec::PerSourceCounterLife { .. }
                        | ResolutionPaymentCostSpec::PerSourceCounterPlacement { .. }
                        | ResolutionPaymentCostSpec::PerSourceCounterAndLife { .. }
                        | ResolutionPaymentCostSpec::DiscardCards { .. }
                        | ResolutionPaymentCostSpec::MillCards { .. }
                        | ResolutionPaymentCostSpec::FixedPlayerCounters { .. }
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
                self.object_choices()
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
            .chain(self.paid_costs().chain(self.mode_choice.iter().flat_map(|choice| choice.extension.optional_costs()).flat_map(|cost| &cost.additional_costs)).flat_map(costs::permanent_types))
    }

    pub(crate) fn referenced_card_type_names<'a>(&'a self) -> impl Iterator<Item = &'a str> {
        self.mana_restriction_types()
            .filter(|kind| !matches!(kind, crate::RegionCardType::Permanent(_)))
            .map(|kind| -> &'a str { kind.oracle_name() })
            .chain(self.effects.iter().flat_map(|effect| {
                let types = match effect {
                    EffectSpec::Conditional { condition, .. } => condition.graveyard_card_types(),
                    _ => &[],
                };
                types.iter().map(|ty| ty.oracle_name())
            }))
            .chain(
                self.targets
                    .iter()
                    .flat_map(|target| target.predicate.card_type_names()),
            )
            .chain(self.trigger.iter().flat_map(|trigger| {
                trigger
                    .event_filters()
                    .flat_map(TargetSpecPredicate::card_type_names)
            }))
            .chain(
                self.resolution_sacrifice
                    .iter()
                    .flat_map(|sacrifice| sacrifice.predicate.card_type_names()),
            )
            .chain(
                self.object_choices()
                    .flat_map(|choice| choice.predicate.card_type_names()),
            )
            .chain(self.mode_choice.iter().flat_map(|choice| {
                choice.modes.iter().flat_map(|mode| {
                    mode.targets
                        .iter()
                        .flat_map(|target| target.predicate.card_type_names())
                })
            }))
            .chain(self.paid_costs().flat_map(paid_card_type_names))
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
                    .flat_map(crate::TriggerSpec::event_filters),
            )
            .chain(
                self.resolution_sacrifice
                    .iter()
                    .map(|sacrifice| &sacrifice.predicate),
            )
            .chain(self.object_choices().map(|choice| &choice.predicate))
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
                            Some(selection)
                        }
                        ResolutionPaymentCostSpec::Fixed(_)
                        | ResolutionPaymentCostSpec::MoveSelectedCards { .. }
                        | ResolutionPaymentCostSpec::CostList { .. }
                        | ResolutionPaymentCostSpec::FixedReflexive { .. }
                        | ResolutionPaymentCostSpec::AnyAmount
                        | ResolutionPaymentCostSpec::AnyLife { .. }
                        | ResolutionPaymentCostSpec::DynamicGeneric(_)
                        | ResolutionPaymentCostSpec::PerSourceCounter { .. }
                        | ResolutionPaymentCostSpec::SourcePowerLife
                        | ResolutionPaymentCostSpec::PerSourceCounterLife { .. }
                        | ResolutionPaymentCostSpec::PerSourceCounterPlacement { .. }
                        | ResolutionPaymentCostSpec::PerSourceCounterAndLife { .. }
                        | ResolutionPaymentCostSpec::DiscardCards { .. }
                        | ResolutionPaymentCostSpec::MillCards { .. }
                        | ResolutionPaymentCostSpec::FixedPlayerCounters { .. }
                        | ResolutionPaymentCostSpec::Life { .. }
                        | ResolutionPaymentCostSpec::SourceCounters { .. }
                        | ResolutionPaymentCostSpec::PlayerCounters { .. }
                        | ResolutionPaymentCostSpec::CollectEvidence { .. }
                        | ResolutionPaymentCostSpec::AnteTopCardOfLibrary => None,
                    })
                    .flat_map(crate::ability_spec::ResolutionPermanentSelectionSpec::subtypes),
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
                        selection.subtypes().collect()
                    }
                    ResolutionPaymentCostSpec::CostList { .. }
                    | ResolutionPaymentCostSpec::Fixed(_)
                    | ResolutionPaymentCostSpec::FixedReflexive { .. }
                    | ResolutionPaymentCostSpec::AnyAmount
                    | ResolutionPaymentCostSpec::AnyLife { .. }
                    | ResolutionPaymentCostSpec::DynamicGeneric(_)
                    | ResolutionPaymentCostSpec::PerSourceCounter { .. }
                    | ResolutionPaymentCostSpec::SourcePowerLife
                    | ResolutionPaymentCostSpec::PerSourceCounterLife { .. }
                    | ResolutionPaymentCostSpec::PerSourceCounterPlacement { .. }
                    | ResolutionPaymentCostSpec::PerSourceCounterAndLife { .. }
                    | ResolutionPaymentCostSpec::DiscardCards { .. }
                    | ResolutionPaymentCostSpec::MillCards { .. }
                    | ResolutionPaymentCostSpec::FixedPlayerCounters { .. }
                    | ResolutionPaymentCostSpec::Life { .. }
                    | ResolutionPaymentCostSpec::PlayerCounters { .. }
                    | ResolutionPaymentCostSpec::CollectEvidence { .. }
                    | ResolutionPaymentCostSpec::AnteTopCardOfLibrary
                    | ResolutionPaymentCostSpec::SourceCounters { .. } => Vec::new(),
                    ResolutionPaymentCostSpec::MoveSelectedCards { object, .. } => object
                        .iter()
                        .flat_map(crate::ability_spec::SelectionPredicateSpec::subtypes)
                        .collect(),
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
                self.paid_costs()
                    .chain(
                        self.mode_choice
                            .iter()
                            .flat_map(|choice| choice.extension.optional_costs())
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
                self.paid_costs()
                    .chain(
                        self.mode_choice
                            .iter()
                            .flat_map(|choice| choice.extension.optional_costs())
                            .flat_map(|cost| &cost.additional_costs),
                    )
                    .flat_map(costs::subtypes),
            )
            .chain(self.mana_qualities().filter_map(|(quality, _)| {
                if let crate::ManaSpendQualitySpec::Subtype(name) = quality {
                    Some(name)
                } else {
                    None
                }
            }))
    }

    pub(crate) fn referenced_supertypes(&self) -> impl Iterator<Item = &str> {
        self.targets
            .iter()
            .map(|target| &target.predicate)
            .chain(
                self.trigger
                    .iter()
                    .flat_map(crate::TriggerSpec::event_filters),
            )
            .chain(
                self.resolution_sacrifice
                    .iter()
                    .map(|sacrifice| &sacrifice.predicate),
            )
            .chain(self.object_choices().map(|choice| &choice.predicate))
            .flat_map(TargetSpecPredicate::supertypes)
            .chain(self.mana_qualities().filter_map(|(quality, _)| {
                if let crate::ManaSpendQualitySpec::Supertype(kind) = quality {
                    Some(kind.oracle_name())
                } else {
                    None
                }
            }))
            .chain(self.mode_choice.iter().flat_map(|choice| {
                choice.modes.iter().flat_map(|mode| {
                    mode.targets
                        .iter()
                        .flat_map(|target| target.predicate.supertypes())
                })
            }))
            .chain(
                self.paid_costs()
                    .chain(
                        self.mode_choice
                            .iter()
                            .flat_map(|choice| choice.extension.optional_costs())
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
                    .event_filters()
                    .flat_map(TargetSpecPredicate::keywords)
            }))
            .chain(
                self.resolution_sacrifice
                    .iter()
                    .flat_map(|sacrifice| sacrifice.predicate.keywords()),
            )
            .chain(
                self.object_choices()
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
                        | ResolutionPaymentCostSpec::MoveSelectedCards { .. }
| ResolutionPaymentCostSpec::CostList { .. }
                        | ResolutionPaymentCostSpec::FixedReflexive { .. }
                        | ResolutionPaymentCostSpec::AnyAmount
                        | ResolutionPaymentCostSpec::AnyLife { .. }
                        | ResolutionPaymentCostSpec::DynamicGeneric(_)
                        | ResolutionPaymentCostSpec::PerSourceCounter { .. }
                        | ResolutionPaymentCostSpec::SourcePowerLife
                        | ResolutionPaymentCostSpec::PerSourceCounterLife { .. }
                        | ResolutionPaymentCostSpec::PerSourceCounterPlacement { .. }
                        | ResolutionPaymentCostSpec::PerSourceCounterAndLife { .. }
                        | ResolutionPaymentCostSpec::DiscardCards { .. }
                        | ResolutionPaymentCostSpec::MillCards { .. }
                        | ResolutionPaymentCostSpec::FixedPlayerCounters { .. }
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
                self.paid_costs()
                    .chain(
                        self.mode_choice
                            .iter()
                            .flat_map(|choice| choice.extension.optional_costs())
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
                            | crate::TriggerConditionSpec::CastFact(_)
                            | crate::TriggerConditionSpec::SourceWasEvoked
                            | crate::TriggerConditionSpec::SourceImpending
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
                            | crate::TriggerConditionSpec::MeldPartners
                            | crate::TriggerConditionSpec::Program(_),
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
            .chain(
                self.mode_choice
                    .iter()
                    .flat_map(|choice| choice.extension.tokens.iter().flatten()),
            )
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
                GrantedKeyword::from_counter(*counter).into_iter().collect()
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
                    | crate::StaticPermanentEffect::RestrictAttackOfSourceControllerOrPlaneswalkers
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
                    | crate::StaticPermanentEffect::RestrictAttackOfSourceControllerUnlessPaid { .. }
                    | crate::StaticPermanentEffect::RestrictTargetingByColor { .. }
                    | crate::StaticPermanentEffect::SetBasePowerToughness { .. }
                    | crate::StaticPermanentEffect::SetBasePower(_)
                    | crate::StaticPermanentEffect::SourceChosenSubtype { .. }
                    | crate::StaticPermanentEffect::SetBaseToughness(_)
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
    /// The predicate of each target, without what the group states about
    /// the targets together. Each name that a catalog resolves is inside it.
    fn individual(&self) -> &Self {
        let mut predicate = self;
        while let Self::SameController(inner)
        | Self::SameOwner(inner)
        | Self::Related { inner, .. }
        | Self::UpToCount { inner, .. } = predicate
        {
            predicate = inner;
        }
        predicate
    }

    fn excluded_targeting_source_name(&self) -> Option<&str> {
        match self.individual() {
            Self::SpellCharacteristics {
                excluding_abilities_from_other_sources: Some((_, name)),
                ..
            } => Some(name),
            _ => None,
        }
    }

    fn permanent_types(&self) -> Vec<PermanentType> {
        match self.individual() {
            Self::FaceDownCreature | Self::NonCommanderCreature => vec![PermanentType::Creature],
            Self::ActivatedAbilityFromSourceTypes(types)
            | Self::OpponentPermanentTypes(types)
            | Self::PermanentTypes(types)
            | Self::PermanentEnteredThisTurn { types, .. }
            | Self::PermanentTypesOtherThanTarget {
                card_types: types, ..
            }
            | Self::PermanentTypesOtherThanAttachedObject(types)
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
        match self.individual() {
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
            // The catalog resolves these names, so the pack must declare them.
            Self::StackObject {
                spell_types,
                source_types,
                ..
            } => spell_types
                .iter()
                .chain(source_types)
                .map(String::as_str)
                .collect(),
            _ => Vec::new(),
        }
    }

    fn subtypes(&self) -> Vec<&str> {
        match self.individual() {
            Self::PermanentSubtype(subtype) | Self::PermanentWithoutSubtype(subtype) => {
                vec![subtype]
            }
            Self::StackObject {
                matching: Some(matching),
                ..
            } => matching.subtypes().collect(),
            Self::ObjectMatching { inputs, .. } | Self::KindsMatching { inputs, .. } => inputs
                .iter()
                .filter_map(|input| match input {
                    crate::TargetSpecPredicateInput::Subtype(subtype) => Some(subtype.as_str()),
                    crate::TargetSpecPredicateInput::Controller
                    | crate::TargetSpecPredicateInput::Source
                    | crate::TargetSpecPredicateInput::ChosenX
                    | crate::TargetSpecPredicateInput::Counted(_)
                    | crate::TargetSpecPredicateInput::EventPlayer
                    | crate::TargetSpecPredicateInput::SourceSuccessor
                    | crate::TargetSpecPredicateInput::EventSuccessor
                    | crate::TargetSpecPredicateInput::DefendingPlayer
                    | crate::TargetSpecPredicateInput::ActivePlayer
                    | crate::TargetSpecPredicateInput::EventObject(_)
                    | crate::TargetSpecPredicateInput::ControllerGraveyardSize
                    | crate::TargetSpecPredicateInput::SourceTimesKicked
                    | crate::TargetSpecPredicateInput::ScaledX { .. }
                    | crate::TargetSpecPredicateInput::EventAmount => None,
                })
                .collect(),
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
        match self.individual() {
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
        match self.individual() {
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
    /// The permanents that a continuous effect describes. The catalog and the
    /// registries read the same description.
    pub(crate) fn static_selector(&self) -> Option<&crate::StaticPermanentSelector> {
        match self {
            Self::StaticPowerToughness { selector, .. }
            | Self::Primitive(
                crate::EffectPrimitive::ScaleCharacteristics { selector, .. }
                | crate::EffectPrimitive::ScaleCharacteristicsByCounters { selector, .. },
            )
            | Self::DistinctLandTypePowerToughness { selector, .. }
            | Self::StaticGrantAbility { selector, .. }
            | Self::StaticControl { selector }
            | Self::StaticBasicLandType { selector, .. }
            | Self::BasicLandManaReplacement { selector, .. }
            | Self::StaticAttachedChosenBasicLandType { selector }
            | Self::StaticAnimateBasicLand { selector, .. }
            | Self::StaticAnimateNoncreatureArtifactManaValue { selector, .. }
            | Self::StaticRemoveAllAbilities { selector, .. }
            | Self::StaticSelectedPermanentEffects { selector, .. }
            | Self::StaticAttachedProtectionFromColor { selector, .. }
            | Self::StaticAttachedBlockableOnlyByWalls { selector }
            | Self::StaticAttachedMustBeBlockedByAllAble { selector, .. }
            | Self::CanAttackAsThoughNoDefenderUntilEndOfTurn {
                selector: Some(selector),
            }
            | Self::StaticAttachedCanAttackAsThoughHaste { selector, .. }
            | Self::StaticAttachedPowerToughnessHalfControllerBasicLands { selector, .. } => {
                Some(selector)
            }
            _ => None,
        }
    }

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
            _ => {
                let selected = effect
                    .static_selector()
                    .and_then(|selector| selector.supertype);
                supertypes.extend(selected.map(crate::Supertype::oracle_name));
            }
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
            Self::EntersAsCopy { permanent_type, .. }
            | Self::ObjectSetZoneChange {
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
                    | crate::StaticPermanentEffect::RestrictAttackOfSourceControllerOrPlaneswalkers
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
                    | crate::StaticPermanentEffect::RestrictAttackOfSourceControllerUnlessPaid { .. }
                    | crate::StaticPermanentEffect::RestrictAttackUnlessControllerSacrificesBasicLands { .. }
                    | crate::StaticPermanentEffect::SetBasePowerToughness { .. }
                    | crate::StaticPermanentEffect::SetBasePower(_)
                    | crate::StaticPermanentEffect::SourceChosenSubtype { .. }
                    | crate::StaticPermanentEffect::SetBaseToughness(_)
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
        // A predicate of a selector can name a type that no printed card
        // of the release has, as "historic" names Saga.
        let mut named = selector
            .subtypes
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        named.extend(
            selector
                .predicate
                .iter()
                .flat_map(|predicate| predicate.subtypes()),
        );
        EitherSubtypeIter::Many(named.into_iter())
    }
}

pub(crate) fn condition_subtypes(condition: &crate::EffectCondition) -> Vec<&str> {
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

#[path = "ability_face_down_references.rs"]
mod face_down_references;

impl crate::CompiledAbility {
    /// Node-defined characteristics retain their vocabulary in their typed program.
    pub(crate) fn node_characteristic_vocabulary(
        &self,
    ) -> (Vec<PermanentType>, Vec<String>, Vec<&'static str>) {
        if !self.spec.effects.is_empty() {
            return (Vec::new(), Vec::new(), Vec::new());
        }
        if vizier_content_magic::licid::decode_resolution(&self.program).is_some() {
            return (
                vec![PermanentType::Enchantment],
                vec!["Aura".to_owned()],
                Vec::new(),
            );
        }
        if let Ok(
            crate::StaticRestriction::LandwalkSubtype { subtype }
            | crate::StaticRestriction::DamageInterception {
                source: crate::StaticDamageSource::Subtype(subtype),
                ..
            },
        ) = crate::decode_static_restriction(&self.program)
        {
            return (vec![PermanentType::Land], vec![subtype], Vec::new());
        }
        if let Ok(
            crate::StaticOperation::SetBasicLandType(land)
            | crate::StaticOperation::SetNonbasicLandType(land),
        ) = crate::decode_static_operation(&self.program)
        {
            return (
                vec![PermanentType::Land],
                vec![land.oracle_name().to_owned()],
                Vec::new(),
            );
        }
        if !self.spec.active_zones.contains(&crate::AbilityZone::Any) {
            // A static ability or a resolving spell can introduce a type
            // absent from every printed face, including in just one mode.
            let mut types = Vec::new();
            let mut subtypes = Vec::new();
            for program in
                std::iter::once(&self.program).chain(self.modes.iter().map(|mode| &mode.program))
            {
                face_down_references::collect(program, &mut types, &mut subtypes);
            }
            for program in std::iter::once(&self.program)
                .chain(&self.continuous_programs)
                .chain(self.modes.iter().flat_map(|mode| &mode.continuous_programs))
            {
                let Ok(operations) = vizier_content_magic::decode_static_operations(program) else {
                    continue;
                };
                for operation in operations {
                    if let crate::StaticOperation::ChangeSelectedCardTypes {
                        card_types,
                        subtype,
                        ..
                    }
                    | crate::StaticOperation::ChangeCapturedCardTypes {
                        card_types,
                        subtype,
                        ..
                    } = operation
                    {
                        types.extend(card_types.into_iter().flatten());
                        subtypes.extend(subtype.map(str::to_owned));
                    }
                }
            }
            return (types, subtypes, Vec::new());
        }
        if let Ok(crate::StaticOperation::DefineCharacteristics {
            choice, subtypes, ..
        }) = crate::decode_static_operation(&self.program)
        {
            let every = (choice == Some(vizier_content_magic::DefinedChoice::EveryCreatureType))
                .then(|| vizier_content_magic::CREATURE_SUBTYPES.lines());
            let subtypes = subtypes
                .into_iter()
                .flatten()
                .chain(every.into_iter().flatten())
                .map(str::to_owned);
            return (Vec::new(), subtypes.collect(), Vec::new());
        }
        if let Ok(crate::StaticOperation::DefinePowerToughness { power, toughness }) =
            crate::decode_static_operation(&self.program)
        {
            let types = characteristic_permanent_types(power.as_ref(), toughness.as_ref());
            let subtypes = characteristic_subtypes(power.as_ref(), toughness.as_ref())
                .into_iter()
                .map(str::to_owned)
                .collect();
            let mut spells = false;
            for expression in power.iter().chain(toughness.iter()) {
                for_each_characteristic_count(expression, &mut |count| {
                    spells |= count
                        == CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards;
                });
            }
            let spell_types = if spells {
                vec!["Instant", "Sorcery"]
            } else {
                Vec::new()
            };
            return (types, subtypes, spell_types);
        }
        (Vec::new(), Vec::new(), Vec::new())
    }
}

/// The card types that a cost names beside its permanent predicate. A
/// counted cost names those of the part it repeats.
fn paid_card_type_names(cost: &crate::AdditionalCostSpec) -> Vec<&str> {
    if let crate::AdditionalCostSpec::Exile(predicate) = cost {
        predicate.card_type_names()
    } else if let crate::AdditionalCostSpec::Extension(
        crate::AdditionalCostExtension::ExileCardsFromYourGraveyard { card_types, .. },
    ) = cost
    {
        card_types.iter().map(|kind| kind.oracle_name()).collect()
    } else if let crate::AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Counted {
        each,
        ..
    }) = cost
    {
        paid_card_type_names(each)
    } else {
        Vec::new()
    }
}

pub(crate) fn condition_permanent_types(condition: &crate::EffectCondition) -> Vec<PermanentType> {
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
    if let crate::EffectCondition::AttachedObjectHasPermanentType(kind) = condition {
        types.push(*kind);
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
        EffectSpec::StaticEffectDiscardMayTopdeck(crate::StaticRuleEffect::Trigger(rule)) => {
            EitherSubtypeIter::Many(rule.subtypes().collect::<Vec<_>>().into_iter())
        }
        EffectSpec::Conditional { condition, .. } => {
            EitherSubtypeIter::Many(condition_subtypes(condition).into_iter())
        }
        _ => return None,
    })
}

impl crate::CompiledAbility {
    /// Node resolution contributions can name a supertype absent from every
    /// printed face. Both semantic registries must include that typed name.
    pub(crate) fn node_constant_supertypes(&self) -> impl Iterator<Item = &'static str> + '_ {
        let mut snow_count = false;
        if let Ok(crate::StaticOperation::DefinePowerToughness { power, toughness }) =
            crate::decode_static_operation(&self.program)
        {
            for expression in power.iter().chain(toughness.iter()) {
                for_each_characteristic_count(expression, &mut |count| {
                    snow_count |= count == CharacteristicCount::SourceControllerSnowLands;
                });
            }
        }
        snow_count.then_some("Snow").into_iter().chain(
            self.continuous_programs
                .iter()
                .chain(self.modes.iter().flat_map(|mode| &mode.continuous_programs))
                .filter_map(|program| {
                    if !self.spec.effects.is_empty() {
                        return None;
                    }
                    let Ok(crate::StaticOperation::GrantSupertype { supertype, .. }) =
                        crate::decode_static_operation(program)
                    else {
                        return None;
                    };
                    Some(supertype.oracle_name())
                }),
        )
    }
}

impl crate::CompiledAbility {
    /// A restriction can name a subtype even when the printed faces do
    /// not include an object of that type.
    pub(crate) fn referenced_subtypes(&self) -> impl Iterator<Item = &str> {
        let flagbearer = self.program.operations.iter().any(|op| {
            matches!(
                op,
                vizier_rules::Operation::EmitRestriction {
                    kind: vizier_rules::RestrictionKind::OpponentsMustChooseFlagbearer,
                    ..
                }
            )
        });
        // A spell filter can name the only occurrence of a creature type
        // in the whole pack. Changeling uses this same registry in all zones.
        let mut costs = Vec::new();
        let modifier = vizier_content_magic::decode_static_cost_modifier(&self.program);
        if let Ok(vizier_content_magic::StaticCostModifier::SpellSubtypeReduction {
            first,
            second,
            ..
        }) = modifier
        {
            costs.extend(std::iter::once(first).chain(second));
        } else if let Ok(
            vizier_content_magic::StaticCostModifier::FilteredSpellAdjustment { words, .. }
            | vizier_content_magic::StaticCostModifier::ActivationAdjustment { words, .. },
        ) = modifier
        {
            costs.extend(words.iter());
        }
        // A protection quality or a prohibited filter can name a type that
        // no printed card has.
        let protections = std::iter::once(&self.program)
            .chain(&self.continuous_programs)
            .filter(|program| {
                program.operations.iter().any(|op| {
                    matches!(
                        op,
                        vizier_rules::Operation::ChangeSpell { .. }
                            | vizier_rules::Operation::EmitProtection { .. }
                            | vizier_rules::Operation::EmitProhibition { .. }
                            | vizier_rules::Operation::EmitGraveyardExile { .. }
                            | vizier_rules::Operation::EmitDamageRule { .. }
                            | vizier_rules::Operation::EmitRestriction {
                                kind: vizier_rules::RestrictionKind::SpellCostOffer
                                    | vizier_rules::RestrictionKind::KeywordCostOffer,
                                ..
                            }
                            | vizier_rules::Operation::ApplyAction {
                                kind: vizier_rules::ActionKind::PerpetualSubtype,
                                ..
                            }
                    )
                })
            })
            .flat_map(|program| &program.operations)
            .filter_map(|op| {
                if let vizier_rules::Operation::ConstSubtype { value, .. } = op {
                    Some(value.as_str())
                } else {
                    None
                }
            });
        self.spec
            .referenced_subtypes()
            .chain(flagbearer.then_some("Flagbearer"))
            .chain(costs)
            .chain(protections)
    }

    /// Face-down profiles and animated lands are creatures even in a
    /// catalog whose printed faces do not include that card type.
    pub(crate) fn needs_implicit_creature_type(&self) -> bool {
        use vizier_rules::{ActionKind, Capability};
        // An animation makes creatures in a game with no creature card. Its
        // static program may come without an effect that names the type.
        if matches!(
            crate::decode_static_operation(&self.program),
            Ok(crate::StaticOperation::AnimateNoncreatureArtifactManaValue { .. })
        ) {
            return true;
        }
        std::iter::once(&self.program)
            .chain(self.modes.iter().map(|mode| &mode.program))
            .any(|program| {
                [
                    ActionKind::ManifestFromInspectedLibraryTop,
                    ActionKind::ManifestCards,
                    ActionKind::CompleteManifestDread,
                    ActionKind::Cloak,
                    ActionKind::Earthbend,
                ]
                .into_iter()
                .any(|action| {
                    program
                        .required_capabilities
                        .contains(&Capability::CoreAction(action))
                })
            })
    }

    /// The token definitions this ability creates, in the order its program
    /// binds them.
    pub(crate) fn referenced_tokens(&self) -> impl Iterator<Item = &crate::TokenSpec> {
        self.spec.referenced_tokens().chain(&self.tokens)
    }

    /// The keywords this ability names: in its effects and filters, or
    /// granted by its node-lowered program.
    pub(crate) fn referenced_keywords(&self) -> impl Iterator<Item = GrantedKeyword> + '_ {
        use vizier_rules::{ActionKind, Capability};
        // Suspecting an object grants menace via its designation, even if
        // no printed face in the catalog has the keyword.
        let suspect = std::iter::once(&self.program)
            .chain(self.modes.iter().map(|mode| &mode.program))
            .any(|program| {
                program
                    .required_capabilities
                    .contains(&Capability::CoreAction(ActionKind::SuspectObject))
            });
        self.spec
            .referenced_keywords()
            .chain(self.keywords.iter().copied())
            .chain(static_keywords::referenced(self))
            .chain(suspect.then_some(GrantedKeyword::Menace))
    }
}

#[cfg(test)]
impl crate::CompiledAbility {
    /// Each fixed count and token definition this ability creates, from its
    /// effect list or from its node-lowered program.
    pub(crate) fn created_tokens(&self) -> Vec<(i64, &crate::TokenSpec)> {
        use vizier_rules::{Operation, ProposalKind};
        let constants: std::collections::BTreeMap<_, _> = self
            .program
            .operations
            .iter()
            .filter_map(|operation| match operation {
                Operation::ConstInt { out, value } => Some((*out, *value)),
                _ => None,
            })
            .collect();
        let node = self
            .program
            .operations
            .iter()
            .filter_map(|operation| match operation {
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    inputs,
                } => inputs
                    .get(2)
                    .and_then(|count| constants.get(count))
                    .copied(),
                _ => None,
            })
            .zip(&self.tokens);
        self.spec
            .effects
            .iter()
            .filter_map(|effect| match effect {
                EffectSpec::CreateToken {
                    count: crate::ResolutionNumberExpression::Constant(count),
                    token,
                } => Some((*count, token)),
                _ => None,
            })
            .chain(node)
            .collect()
    }

    /// The conjuncts of the predicate a node-lowered program selects a set
    /// with: the members of a conjunction, or the one predicate.
    pub(crate) fn selection_conjuncts(&self) -> &[vizier_rules::ObjectPredicate] {
        use vizier_rules::{ObjectPredicate, Operation};
        let predicate = self
            .program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::SelectMatching { predicate, .. } => Some(predicate),
                _ => None,
            })
            .expect("a node-lowered set selection");
        match predicate {
            ObjectPredicate::All(members) => members,
            _ => std::slice::from_ref(predicate),
        }
    }
}

impl crate::CompiledAbility {
    pub(crate) fn changes_text_words(&self, domain: TextWordDomain) -> bool {
        use vizier_rules::{ActionKind, Capability};
        // Node abilities carry the choice domain in the decision program.
        // Both symbol collection passes must include the words it can name.
        let kind = ActionKind::ChooseTextWordSubstitution;
        if self
            .program
            .required_capabilities
            .contains(&Capability::CoreAction(kind))
            && (self.program
                == crate::compiler_effects::public_target_decision_program(
                    kind,
                    Some(domain as i64),
                )
                || self.program == crate::compiler_effects::text_change_and_grant(domain))
        {
            return true;
        }
        self.spec
            .effects
            .iter()
            .chain(
                self.spec
                    .mode_choice
                    .iter()
                    .flat_map(|choice| choice.modes.iter().flat_map(|mode| &mode.effects)),
            )
            .any(|effect| matches!(effect, EffectSpec::ChangeTextWords(value) if *value == domain))
    }
}
