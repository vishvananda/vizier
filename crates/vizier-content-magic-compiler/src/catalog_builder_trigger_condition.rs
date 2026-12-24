fn trigger_condition_definition(
    registries: &SemanticRegistries,
    condition: &TriggerConditionSpec,
) -> Result<TriggerConditionDefinition, CatalogError> {
    match condition {
        TriggerConditionSpec::CastFact(test) => Ok(TriggerConditionDefinition::CastFact(*test)),
        TriggerConditionSpec::CaseUnsolved(_) => Ok(TriggerConditionDefinition::SourceNotSolved),
        TriggerConditionSpec::SourceHasNoCounter { counter } => {
            Ok(TriggerConditionDefinition::SourceHasNoCounter { counter: *counter })
        }
        TriggerConditionSpec::SoulbondAvailable => {
            Ok(TriggerConditionDefinition::SoulbondAvailable)
        }
        TriggerConditionSpec::NoSpellsCastLastTurn => {
            Ok(TriggerConditionDefinition::NoSpellsCastLastTurn)
        }
        TriggerConditionSpec::PlayerCastTwoOrMoreSpellsLastTurn => {
            Ok(TriggerConditionDefinition::PlayerCastTwoOrMoreSpellsLastTurn)
        }
        TriggerConditionSpec::SourceTributeNotPaid => {
            Ok(TriggerConditionDefinition::SourceTributeNotPaid)
        }
        TriggerConditionSpec::SourceNotRenowned => {
            Ok(TriggerConditionDefinition::SourceNotRenowned)
        }
        TriggerConditionSpec::SourceCasualtyVariablePaid => {
            Ok(TriggerConditionDefinition::SourceCasualtyVariablePaid)
        }
        TriggerConditionSpec::SourceCasualtyPaid(power) => {
            Ok(TriggerConditionDefinition::SourceCasualtyPaid(*power))
        }
        TriggerConditionSpec::SourceWasCast => Ok(TriggerConditionDefinition::SourceWasCast),
        TriggerConditionSpec::SourceOffspringPaid(cost) => Ok(
            TriggerConditionDefinition::SourceOffspringPaid(cost.clone()),
        ),
        TriggerConditionSpec::SourceWasWebSlung => {
            Ok(TriggerConditionDefinition::SourceWasWebSlung)
        }
        TriggerConditionSpec::SourceWasEvoked => Ok(TriggerConditionDefinition::SourceWasEvoked),
        TriggerConditionSpec::SourceImpending => Ok(TriggerConditionDefinition::SourceImpending),
        TriggerConditionSpec::SourceSpectaclePaid => {
            Ok(TriggerConditionDefinition::SourceSpectaclePaid)
        }
        TriggerConditionSpec::SourceProwlPaid => Ok(TriggerConditionDefinition::SourceProwlPaid),
        TriggerConditionSpec::SourceGiftPromised => {
            Ok(TriggerConditionDefinition::SourceGiftPromised)
        }
        TriggerConditionSpec::SourceWasBargained => {
            Ok(TriggerConditionDefinition::SourceWasBargained)
        }
        TriggerConditionSpec::SourceManaSpentAtLeast { color, minimum } => {
            Ok(TriggerConditionDefinition::SourceManaSpentAtLeast {
                color: *color,
                minimum: *minimum,
            })
        }
        TriggerConditionSpec::SourceChosenXAtLeast { minimum } => {
            Ok(TriggerConditionDefinition::SourceChosenXAtLeast { minimum: *minimum })
        }
        TriggerConditionSpec::SourceWasKicked => Ok(TriggerConditionDefinition::SourceWasKicked),
        TriggerConditionSpec::SourceControlledSincePreviousUpkeep => {
            Ok(TriggerConditionDefinition::SourceControlledSincePreviousUpkeep)
        }
        TriggerConditionSpec::NoPermanents { permanent_types } => {
            Ok(TriggerConditionDefinition::NoPermanents {
                card_types: card_type_ids(registries, permanent_types)?,
            })
        }
        TriggerConditionSpec::AttachedObjectHasKeyword { keyword } => {
            Ok(TriggerConditionDefinition::AttachedObjectHasKeyword {
                keyword: registry_id(&registries.keywords, keyword.oracle_name())?,
            })
        }
        TriggerConditionSpec::AttachedObjectIsTapped => {
            Ok(TriggerConditionDefinition::AttachedObjectIsTapped)
        }
        TriggerConditionSpec::SourceAttackedOrBlockedThisCombat => {
            Ok(TriggerConditionDefinition::SourceAttackedOrBlockedThisCombat)
        }
        TriggerConditionSpec::SpellManaSpentGreaterThanSourcePowerOrToughness
        | TriggerConditionSpec::SourceToughnessAtMost(_)
        | TriggerConditionSpec::DepartedObjectHadCounters
        | TriggerConditionSpec::EnteringCreatureGreaterPowerOrToughness
        | TriggerConditionSpec::UniqueGreatestLifePlayerExists
        | TriggerConditionSpec::MeldPartners
        | TriggerConditionSpec::Program(_)
        | TriggerConditionSpec::PermanentCountParity { .. }
        | TriggerConditionSpec::SourceControllerPermanentLeftBattlefieldThisTurn
        | TriggerConditionSpec::SourceControllerCelebration
        | TriggerConditionSpec::SourceControllerAttackedThisTurn
        | TriggerConditionSpec::SourceControllerDidNotAttackThisTurn
        | TriggerConditionSpec::OpponentControlsMoreLands
        | TriggerConditionSpec::All(_)
        | TriggerConditionSpec::MatchingPermanentsExist { .. }
        | TriggerConditionSpec::AttachedObjectHasRelatedPermanent { .. } => {
            unreachable!("composed trigger conditions compile to a condition program")
        }
    }
}
