use super::{AbilitySpec, EffectRecipient, EffectSpec};

impl AbilitySpec {
    #[must_use]
    pub(crate) fn uses_attached_object(&self) -> bool {
        if self.trigger.as_ref().is_some_and(|trigger| {
            trigger.controller_scope == crate::TriggerControllerScope::AttachedController
                || matches!(
                    trigger.subject,
                    crate::TriggerSubject::AttachedObject
                        | crate::TriggerSubject::AttachedAttacker
                        | crate::TriggerSubject::AttachedObjectMatching
                        | crate::TriggerSubject::DamageRecipientAttachedObject
                        | crate::TriggerSubject::AttachedObjectCombatDamage
                        | crate::TriggerSubject::AttachedCombatDamageRecipient
                        | crate::TriggerSubject::DamagedAttachedObject
                        | crate::TriggerSubject::AttachedDamageRecipientObject
                        | crate::TriggerSubject::AttacksAttachedPlayer
                        | crate::TriggerSubject::AttacksAttachedOrSourcePlayer
                        | crate::TriggerSubject::PlayerAttacksSourceController
                )
                || matches!(
                    trigger.intervening_condition,
                    Some(
                        crate::TriggerConditionSpec::AttachedObjectHasKeyword { .. }
                            | crate::TriggerConditionSpec::AttachedObjectIsTapped
                    )
                )
        }) {
            return true;
        }
        // A self-reference in an ability granted by an Aura binds the grantor,
        // rather than an outgoing attachment of the creature that activates it.
        if self.effects.iter().any(|effect| {
            matches!(
                effect,
                EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                    recipient: EffectRecipient::GrantingSourceController,
                    ..
                })
            )
        }) {
            return false;
        }
        self.effects.iter().any(|effect| {
            matches!(
                effect,
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::AttachedObject,
                    ..
                } | EffectSpec::ChangeCardTypes {
                    recipient: EffectRecipient::AttachedObject,
                    ..
                } | EffectSpec::GiveAbility {
                    recipient: EffectRecipient::AttachedObject,
                    ..
                } | EffectSpec::Pump {
                    recipient: EffectRecipient::AttachedObject,
                    ..
                } | EffectSpec::Primitive(
                    crate::EffectPrimitive::CharacteristicModifierChoice {
                        recipient: EffectRecipient::AttachedObject,
                        ..
                    } | crate::EffectPrimitive::SetBaseCharacteristics {
                        recipient: EffectRecipient::AttachedObject,
                        ..
                    } | crate::EffectPrimitive::DealDamage {
                        recipient: EffectRecipient::AttachedObject,
                        ..
                    } | crate::EffectPrimitive::PreventDamage {
                        subject: crate::DamagePreventionSubject::Recipient(
                            EffectRecipient::AttachedObject,
                        ),
                        ..
                    } | crate::EffectPrimitive::ManageLinkedExile {
                        recipient: EffectRecipient::AttachedObject,
                        ..
                    } | crate::EffectPrimitive::MoveAttachedObject {
                        policy: crate::MagicAttachedMovementPolicy {
                            shuffle_library: true,
                            ..
                        },
                        ..
                    } | crate::EffectPrimitive::MoveAttachedObject {
                        destination: crate::ZoneMoveDestination::OwnerHand,
                        ..
                    } | crate::EffectPrimitive::ChangeObjectCounters {
                        recipient: EffectRecipient::AttachedObject,
                        ..
                    }
                ) | EffectSpec::GrantKeyword {
                    recipient: EffectRecipient::AttachedObject,
                    ..
                } | EffectSpec::RemoveKeywordFromAttachedWhileSource { .. }
                    | EffectSpec::Regenerate {
                        recipient: EffectRecipient::AttachedObject,
                        ..
                    }
                    | EffectSpec::UpkeepAttachedControllerDamage { .. }
                    | EffectSpec::UpkeepAttachedControllerDamagePreventedByPayment { .. }
                    | EffectSpec::PaymentProtectedDestruction {
                        selection: super::DestructionPaymentSelection::Recipient(
                            EffectRecipient::AttachedObject,
                        ),
                        ..
                    }
                    | EffectSpec::ScalarValueChoice(super::ValueChoiceSpec {
                        use_value: super::ChosenValueUse::RecordAndSetAttachedObjectColors,
                        ..
                    })
                    | EffectSpec::SacrificeBoundObject
                    | EffectSpec::SetTapped {
                        recipient: EffectRecipient::AttachedObject,
                        ..
                    }
            ) || matches!(
                effect,
                EffectSpec::StaticAttachedMustBeBlockedByAllAble { selector, .. }
                    if selector.object_relation == crate::StaticObjectRelation::AttachedToSource
            ) || matches!(
                effect,
                EffectSpec::StaticSelectedPermanentEffects { selector, effects }
                    if selector.object_relation == crate::StaticObjectRelation::AttachedToSource
                        || effects.contains(&crate::StaticPermanentEffect::RequireAttackAttachedControllerEachCombatIfAble)
            ) || conditional_effect_uses_attached_object(effect)
                || matches!(
                    effect,
                    EffectSpec::StaticDamageInterception {
                        source: crate::StaticDamageSource::AttachedObject,
                        ..
                    }
                )
        })
    }
}

fn conditional_effect_uses_attached_object(effect: &EffectSpec) -> bool {
    let EffectSpec::Conditional {
        condition,
        effect,
        otherwise,
    } = effect
    else {
        return false;
    };
    condition_uses_attached_object(condition)
        || conditional_effect_uses_attached_object(effect)
        || otherwise
            .as_deref()
            .is_some_and(conditional_effect_uses_attached_object)
}

fn condition_uses_attached_object(condition: &crate::EffectCondition) -> bool {
    match condition {
        crate::EffectCondition::AttachedObjectIsBasicLand(_)
        | crate::EffectCondition::AttachedObjectHasPermanentType(_)
        | crate::EffectCondition::AttachedObjectHasOtherAura
        | crate::EffectCondition::AttachedObjectHasColor(_)
        | crate::EffectCondition::AttachedObjectControllerControlsAnother(_) => true,
        crate::EffectCondition::Not(condition) => condition_uses_attached_object(condition),
        _ => false,
    }
}
