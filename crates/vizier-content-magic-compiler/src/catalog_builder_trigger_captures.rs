//! Capture only typed facts consumed by the trigger or its staged resolution.
use crate::EffectSpec;

pub(super) fn for_spec(
    spec: &crate::AbilitySpec,
    trigger: &crate::TriggerSpec,
) -> Vec<crate::TriggerCapture> {
    if let [EffectSpec::PublicObjectChoice { actor, .. }] = spec.effects.as_slice()
        && let Some(capture) = actor.capture()
    {
        return vec![capture];
    }
    if crate::compiler_triggers::lowering::is_optional_entry_transform(&spec.effects) {
        return vec![crate::TriggerCapture::ZoneChangeSuccessor];
    }
    if crate::compiler_land_counter_choice::damage_unless_counter_amount(spec).is_some() {
        return vec![crate::TriggerCapture::BattlefieldEntryActor];
    }
    if trigger.event == crate::TriggerEventKind::StepOrPhase
        && trigger.subject == crate::TriggerSubject::AttachedObject
        && (crate::compiler_triggers::attached_upkeep::uses_observed_subject(spec, trigger)
            || (trigger.step == Some(crate::TriggerStep::End)
                && crate::compiler_triggers::attached_end_step_damage::lower(spec).is_some()))
    {
        return vec![crate::TriggerCapture::StepAttachedObject];
    }
    if trigger.subject == crate::TriggerSubject::PlayerAttacksSourceController {
        return vec![crate::TriggerCapture::AttackingPlayer];
    }
    if trigger.subject == crate::TriggerSubject::Source
        && matches!(
            trigger.event,
            crate::TriggerEventKind::AttackersDeclared | crate::TriggerEventKind::AttackerUnblocked
        )
        && spec.targets.iter().any(|target| {
            matches!(
                target.predicate,
                crate::TargetSpecPredicate::DefendingPlayerCreature
                    | crate::TargetSpecPredicate::DefendingPlayerPermanentTypes(_)
            )
        })
    {
        return vec![crate::TriggerCapture::DefendingPlayer];
    }
    if spec.effects == [EffectSpec::DuplicateDepartedCounters]
        && matches!(spec.targets.as_slice(), [target] if target.minimum == 0)
    {
        return vec![crate::TriggerCapture::ZoneChangePredecessor];
    }
    if spec
        .effects
        .iter()
        .any(crate::compiler_aura_reincarnation::is_effect)
    {
        return vec![crate::TriggerCapture::ZoneChangePredecessor];
    }
    if spec
        .effects
        .iter()
        .any(crate::compiler_converge_entry_draw::is_effect)
    {
        return vec![crate::TriggerCapture::ZoneChangePredecessor];
    }
    if trigger.event == crate::TriggerEventKind::Reflexive
        && matches!(
            spec.effects.as_slice(),
            [EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                amount: crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
                recipient: crate::EffectRecipient::OtherCreatures,
                ..
            })]
        )
    {
        return vec![crate::TriggerCapture::PaidCounterAmount];
    }
    if crate::compiler_triggers::attached_zone_change_return::optional(spec).is_some()
        || crate::compiler_attached_return_token::lower(spec).is_some()
    {
        return vec![crate::TriggerCapture::SourceZoneChangeSuccessor];
    }
    if matches!(
        trigger.intervening_condition,
        Some(crate::TriggerConditionSpec::SpellManaSpentGreaterThanSourcePowerOrToughness)
    ) || crate::compiler_opus::has_payment_condition(&spec.effects)
    {
        return vec![crate::TriggerCapture::SpellManaSpent];
    }
    if crate::compiler_trigger_controller_binding::binds_cast_payment_to_caster(spec) {
        return vec![crate::TriggerCapture::SpellCaster];
    }
    if trigger.event == crate::TriggerEventKind::SpellCast
        && matches!(
            spec.effects.as_slice(),
            [EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::DealDamage {
                    player: crate::TriggerPlayer::EventActor,
                    ..
                },
            }]
        )
    {
        return vec![crate::TriggerCapture::SpellCaster];
    }
    spec.effects
        .iter()
        .filter_map(|effect| match effect {
            EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                amount: crate::NumberExpr::Extension(crate::NumberQuery::TimesKicked(_)),
                ..
            }) => Some(crate::TriggerCapture::TimesKicked),
            EffectSpec::HandCreatureCombatEntry { .. } => {
                Some(crate::TriggerCapture::DefendingPlayer)
            }
            EffectSpec::Enlist => Some(crate::TriggerCapture::EnlistedCreature),
            EffectSpec::ExileNonlandForEnergyCastFromHand => {
                Some(crate::TriggerCapture::SourceCastFromHand)
            }
            EffectSpec::CreateToken {
                count: crate::ResolutionNumberExpression::EmergeSacrificeToughness { .. },
                ..
            } => Some(crate::TriggerCapture::ZoneChangePredecessor),
            EffectSpec::Gift { .. } => Some(crate::TriggerCapture::GiftRecipient),
            EffectSpec::CopyTargetSpell(crate::SpellCopySpec::SourceForPriorCasts) => {
                Some(crate::TriggerCapture::PriorSpellsCastThisTurn)
            }
            EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::DealDamageEqualToUntappedLandsAtTurnStart { .. },
            } => Some(crate::TriggerCapture::ActivePlayerUntappedLandsAtTurnStart),
            EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::MayAddManaForSnowLand { .. },
            } => Some(crate::TriggerCapture::ActivatedObject),
            EffectSpec::ExploitPayoff(crate::ExploitPayoff::SourceKeywordOnExploitedDeath {
                ..
            }) => Some(crate::TriggerCapture::ExploitedBySource),
            EffectSpec::Haunt
            | EffectSpec::Soulbond
            | EffectSpec::EarthbendReturn
            | EffectSpec::Primitive(
                crate::EffectPrimitive::MoveResolutionObject { entry: Some(_), .. }
                | crate::EffectPrimitive::MoveResolutionObject {
                    destination:
                        crate::ZoneMoveDestination::OwnerHand
                        | crate::ZoneMoveDestination::OwnerRegion { .. }
                        | crate::ZoneMoveDestination::SourceControllerBattlefield,
                    ..
                },
            ) => Some(crate::TriggerCapture::ZoneChangeSuccessor),
            effect
                if crate::compiler_object_set_move::is_damage_death_control_loss_move(effect) =>
            {
                Some(crate::TriggerCapture::DamagedBySourceThisTurnDied)
            }
            EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::PutCounterOnPlayer { .. },
            } if trigger.event == crate::TriggerEventKind::AttackerUnblocked
                && trigger.subject == crate::TriggerSubject::Source =>
            {
                Some(crate::TriggerCapture::DefendingPlayer)
            }
            EffectSpec::TriggerPlayerChange {
                effect:
                    crate::TriggerEffect::LoseLife {
                        player: crate::TriggerPlayer::DefendingPlayer,
                        ..
                    },
            }
            | EffectSpec::OfferAttackingCopiesForOtherOpponents { .. }
            | EffectSpec::TriggerPlayerDraw {
                player: crate::TriggerPlayer::DefendingPlayer,
                ..
            }
            | EffectSpec::PlayerMayDraw {
                player: crate::TriggerPlayer::DefendingPlayer,
                ..
            } => Some(crate::TriggerCapture::DefendingPlayer),
            EffectSpec::Primitive(crate::EffectPrimitive::Mill {
                recipient: crate::EffectRecipient::TriggerEventPlayer,
                ..
            }) if trigger.event == crate::TriggerEventKind::AttackersDeclared
                && trigger.subject == crate::TriggerSubject::Source =>
            {
                Some(crate::TriggerCapture::DefendingPlayer)
            }
            EffectSpec::Primitive(crate::EffectPrimitive::ChosenDiscard {
                count,
                player: crate::EffectRecipient::TriggerEventPlayer,
                chooser: crate::EffectRecipient::TriggerEventPlayer,
            }) if !matches!(count, crate::NumberExpr::Constant(1)) => {
                Some(crate::TriggerCapture::DefendingPlayer)
            }
            EffectSpec::DestroyObject {
                recipient: crate::EffectRecipient::TriggerEventObject,
                ..
            } if trigger.event == crate::TriggerEventKind::Damage
                && matches!(trigger.subject, crate::TriggerSubject::AttachedObject) =>
            {
                Some(crate::TriggerCapture::DamageRecipientObject)
            }
            EffectSpec::CopyTargetSpell(crate::SpellCopySpec::SourceActivatedAbility) => {
                Some(crate::TriggerCapture::ActivatedStackAbility)
            }
            EffectSpec::CounterTarget(crate::EffectRecipient::Target)
                if trigger.event == crate::TriggerEventKind::AbilityActivated =>
            {
                Some(crate::TriggerCapture::ActivatedStackAbility)
            }
            _ => None,
        })
        .chain(
            trigger
                .resolution_sacrifice
                .iter()
                .filter(|sacrifice| sacrifice.controller == crate::TriggerPlayer::DefendingPlayer)
                .map(|_| crate::TriggerCapture::DefendingPlayer),
        )
        .chain(
            trigger
                .resolution_payment
                .iter()
                .filter(|payment| {
                    payment.repetition == crate::ResolutionPaymentRepetition::ForEachLifeLost
                })
                .map(|_| crate::TriggerCapture::LifeLost),
        )
        .collect()
}
