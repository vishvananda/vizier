use vizier_core::CanonicalHasher;

pub(super) fn hash(
    hash: &mut CanonicalHasher,
    condition: Option<&crate::TriggerObservationCondition>,
) {
    match condition {
        Some(crate::TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(threshold)) => {
            hash.tag(20);
            hash.i64(*threshold);
        }
        Some(crate::TriggerObservationCondition::DeclaredAttackersBeside { others, host }) => {
            hash.tag(231);
            hash.i64(i64::from(*others));
            hash.i64(i64::from(*host));
        }
        Some(crate::TriggerObservationCondition::DeclaredAttackers {
            minimum,
            with_source,
        }) => {
            hash.tag(201);
            hash.i64(i64::from(*minimum));
            hash.i64(i64::from(*with_source));
        }
        Some(crate::TriggerObservationCondition::AttackGroup {
            minimum,
            planeswalkers,
            defenders,
        }) => {
            hash.tag(203);
            hash.i64(i64::from(*minimum));
            hash.i64(i64::from(*planeswalkers));
            hash.tag(defenders.tag());
        }
        Some(crate::TriggerObservationCondition::PermanentSet(condition)) => {
            super::permanent_condition::hash(hash, Some(condition));
        }
        Some(crate::TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(
            threshold,
        )) => {
            hash.tag(15);
            hash.i64(*threshold);
        }
        Some(crate::TriggerObservationCondition::FriendlyTargetOrdinal(ordinal)) => {
            hash.tag(19);
            hash.u32(*ordinal);
        }
        Some(crate::TriggerObservationCondition::ManaSpentReaches(amount)) => {
            hash.tag(204);
            hash.u32(*amount);
        }
        Some(crate::TriggerObservationCondition::LeavesWithoutDying) => hash.tag(206),
        Some(crate::TriggerObservationCondition::OriginNotBattlefield) => hash.tag(207),
        Some(crate::TriggerObservationCondition::Exploited) => hash.tag(208),
        Some(crate::TriggerObservationCondition::CausedByOpponent) => hash.tag(210),
        Some(crate::TriggerObservationCondition::CausedByOpponentToOwnZone) => hash.tag(253),
        Some(crate::TriggerObservationCondition::FirstAttackThisTurn) => hash.tag(213),
        Some(crate::TriggerObservationCondition::FirstForObjectThisTurn) => hash.tag(215),
        Some(crate::TriggerObservationCondition::CountersBy(scope)) => {
            hash.tag(209);
            hash.tag(match scope {
                crate::TriggerControllerScope::Any => 1,
                crate::TriggerControllerScope::SourceController => 2,
                crate::TriggerControllerScope::AttachedController => 3,
                crate::TriggerControllerScope::OpponentOfSourceController => 4,
                crate::TriggerControllerScope::ChosenPlayer => 5,
            });
        }
        Some(crate::TriggerObservationCondition::NotDeclaredAsAttacker) => hash.tag(241),
        Some(crate::TriggerObservationCondition::LifeLostExactly(amount)) => {
            hash.tag(254);
            hash.u32(*amount);
        }
        Some(crate::TriggerObservationCondition::CounterTotalReaches(total)) => {
            hash.tag(205);
            hash.u32(*total);
        }
        Some(crate::TriggerObservationCondition::ExceptFirstDrawOfDrawStep) => hash.tag(251),
        Some(crate::TriggerObservationCondition::DrawOrdinal(ordinal)) => {
            hash.tag(17);
            hash.u32(*ordinal);
        }
        Some(crate::TriggerObservationCondition::SpellTargetsPermanentTypes(types)) => {
            hash.tag(18);
            super::hash_dense_ids(hash, types);
        }
        Some(crate::TriggerObservationCondition::QualifiedSpellCastOrdinal {
            qualifier,
            ordinal,
        }) => {
            hash.tag(197);
            hash.tag(qualifier.tag());
            hash.u32(*ordinal);
        }
        Some(crate::TriggerObservationCondition::TurnSpellOrdinal { qualifier, ordinal }) => {
            hash.tag(252);
            hash.tag(qualifier.map_or(0, crate::SpellCastQualifier::tag));
            hash.u32(*ordinal);
        }
        Some(crate::TriggerObservationCondition::SpellCastOrdinal(ordinal)) => {
            hash.tag(2);
            hash.u32(*ordinal);
        }
        Some(crate::TriggerObservationCondition::HauntedCreatureDies) => hash.tag(193),
        Some(crate::TriggerObservationCondition::FromSourceControllersZone) => hash.tag(192),
        Some(crate::TriggerObservationCondition::ToSourceControllersZone) => hash.tag(194),
        Some(crate::TriggerObservationCondition::SpellManaValueParity { odd }) => {
            hash.tag(16);
            hash.bool(*odd);
        }
        Some(crate::TriggerObservationCondition::SpellNameInCasterGraveyard) => hash.tag(235),
        Some(crate::TriggerObservationCondition::SpellCardProperty(property)) => {
            hash.tag(196);
            hash.i64(property.runtime_tag());
        }
        Some(crate::TriggerObservationCondition::SpellManaValueAtMost(maximum)) => {
            hash.tag(195);
            hash.u32(*maximum);
        }
        Some(crate::TriggerObservationCondition::SpellManaValueAtLeast(minimum)) => {
            hash.tag(198);
            hash.u32(*minimum);
        }
        Some(crate::TriggerObservationCondition::SourceSaddled) => hash.tag(3),
        Some(crate::TriggerObservationCondition::SourceHasKeyword(keyword)) => {
            hash.tag(4);
            hash.u32(keyword.index());
        }
        Some(crate::TriggerObservationCondition::SpellCastOutsideHand) => hash.tag(21),
        Some(crate::TriggerObservationCondition::SpellCastFromHand) => hash.tag(23),
        Some(crate::TriggerObservationCondition::OnlyOnceEachTurn) => hash.tag(22),
        Some(crate::TriggerObservationCondition::CardPlayed) => hash.tag(199),
        Some(crate::TriggerObservationCondition::CardPlayedFromExile) => hash.tag(211),
        Some(crate::TriggerObservationCondition::CardPlayedOutsideHand) => hash.tag(212),
        Some(crate::TriggerObservationCondition::RecipientDamageEquals(amount)) => {
            hash.tag(233);
            hash.u32(*amount);
        }
        Some(crate::TriggerObservationCondition::DamageEqualsToughness(predicate)) => {
            hash.tag(234);
            super::hash_target_predicate(hash, predicate);
        }
        Some(crate::TriggerObservationCondition::DamagedPermanent(predicate)) => {
            hash.tag(200);
            super::hash_target_predicate(hash, predicate);
        }
        Some(crate::TriggerObservationCondition::ActsOn(predicate)) => {
            hash.tag(214);
            hash.bool(predicate.is_some());
            if let Some(predicate) = predicate {
                super::hash_target_predicate(hash, predicate);
            }
        }
        Some(crate::TriggerObservationCondition::StackCause {
            kind,
            controller,
            spell,
        }) => {
            hash.tag(202);
            hash.tag(*kind as u8);
            hash.tag(match controller {
                crate::TriggerControllerScope::Any => 1,
                crate::TriggerControllerScope::SourceController => 2,
                crate::TriggerControllerScope::AttachedController => 3,
                crate::TriggerControllerScope::OpponentOfSourceController => 4,
                crate::TriggerControllerScope::ChosenPlayer => 5,
            });
            hash.bool(spell.is_some());
            if let Some(predicate) = spell {
                super::hash_target_predicate(hash, predicate);
            }
        }
        None => super::permanent_condition::hash(hash, None),
    }
}
