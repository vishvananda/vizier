use super::{CanonicalHasher, special};

pub(super) fn hash(
    hash: &mut CanonicalHasher,
    condition: Option<&crate::TriggerObservationCondition>,
) {
    let Some(condition) = condition else {
        return;
    };
    hash.tag(crate::semantic_tag::objects::TRIGGER_OBSERVATION_CONDITION);
    match condition {
        crate::TriggerObservationCondition::ControlledCombatDamageSourceSubtype(name) => {
            hash.tag(196);
            hash.bytes(name.as_bytes());
        }
        crate::TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(threshold) => {
            hash.tag(20);
            hash.i64(*threshold);
        }
        crate::TriggerObservationCondition::DeclaredAttackersBeside { others, host } => {
            hash.tag(231);
            hash.i64(i64::from(*others));
            hash.i64(i64::from(*host));
        }
        crate::TriggerObservationCondition::DeclaredAttackers {
            minimum,
            with_source,
        } => {
            hash.tag(201);
            hash.i64(i64::from(*minimum));
            hash.i64(i64::from(*with_source));
        }
        crate::TriggerObservationCondition::AttackGroup {
            minimum,
            planeswalkers,
            defenders,
        } => {
            hash.tag(203);
            hash.i64(i64::from(*minimum));
            hash.i64(i64::from(*planeswalkers));
            hash.tag(defenders.tag());
        }
        crate::TriggerObservationCondition::SpellCastOutsideHand => hash.tag(21),
        crate::TriggerObservationCondition::SpellCastFromHand => hash.tag(23),
        crate::TriggerObservationCondition::OnlyOnceEachTurn => hash.tag(22),
        crate::TriggerObservationCondition::CardPlayed => hash.tag(199),
        crate::TriggerObservationCondition::CardPlayedFromExile => hash.tag(211),
        crate::TriggerObservationCondition::CardPlayedOutsideHand => hash.tag(212),
        crate::TriggerObservationCondition::RecipientDamageEquals(amount) => {
            hash.tag(233);
            hash.u32(*amount);
        }
        crate::TriggerObservationCondition::DamageEqualsToughness(predicate) => {
            hash.tag(234);
            crate::hash::target_spec::hash_target_spec_predicate(hash, predicate);
        }
        crate::TriggerObservationCondition::DamagedPermanent(predicate) => {
            hash.tag(200);
            crate::hash::target_spec::hash_target_spec_predicate(hash, predicate);
        }
        crate::TriggerObservationCondition::ActsOn(predicate) => {
            hash.tag(214);
            hash.bool(predicate.is_some());
            if let Some(predicate) = predicate {
                crate::hash::target_spec::hash_target_spec_predicate(hash, predicate);
            }
        }
        crate::TriggerObservationCondition::StackCause {
            kind,
            controller,
            spell,
        } => {
            hash.tag(202);
            hash.tag(*kind as u8);
            hash.tag(match controller {
                vizier_content_magic::TriggerControllerScope::Any => 1,
                vizier_content_magic::TriggerControllerScope::SourceController => 2,
                vizier_content_magic::TriggerControllerScope::AttachedController => 3,
                vizier_content_magic::TriggerControllerScope::OpponentOfSourceController => 4,
                vizier_content_magic::TriggerControllerScope::ChosenPlayer => 5,
            });
            hash.bool(spell.is_some());
            if let Some(predicate) = spell {
                crate::hash::target_spec::hash_target_spec_predicate(hash, predicate);
            }
        }
        crate::TriggerObservationCondition::OnceEachTurn(observation) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::TRIGGER_ONCE_EACH_TURN,
            );
            self::hash(hash, observation.as_deref());
        }
        crate::TriggerObservationCondition::UseLimit(limit, observation) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::TRIGGER_USE_LIMIT,
            );
            hash.i64(i64::from(limit.uses));
            hash.bool(limit.each_turn);
            self::hash(hash, observation.as_deref());
        }
        crate::TriggerObservationCondition::AtEvent {
            condition,
            observation,
        } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::TRIGGER_EVENT_CONDITION,
            );
            self::hash(hash, observation.as_deref());
            super::hash_programs(hash, std::iter::once(condition.as_ref()));
        }
        crate::TriggerObservationCondition::HauntedCreatureDies => hash.tag(193),
        crate::TriggerObservationCondition::PermanentSet(condition) => {
            special::hash_effect_condition(hash, condition);
        }
        crate::TriggerObservationCondition::FromSourceControllersZone => hash.tag(192),
        crate::TriggerObservationCondition::ToSourceControllersZone => hash.tag(194),
        crate::TriggerObservationCondition::SpellManaValueParity { odd } => {
            hash.tag(16);
            hash.bool(*odd);
        }
        crate::TriggerObservationCondition::SpellManaValueAtMost(maximum) => {
            hash.tag(195);
            hash.u32(*maximum);
        }
        crate::TriggerObservationCondition::SpellManaValueAtLeast(minimum) => {
            hash.tag(198);
            hash.u32(*minimum);
        }
        crate::TriggerObservationCondition::SpellNameInCasterGraveyard => hash.tag(235),
        crate::TriggerObservationCondition::SpellCardProperty(property) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::TRIGGER_SPELL_CARD_PROPERTY,
            );
            hash.i64(property.runtime_tag());
        }
        crate::TriggerObservationCondition::SourceSaddled => hash.tag(3),
        crate::TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(threshold) => {
            hash.tag(15);
            hash.i64(*threshold);
        }
        crate::TriggerObservationCondition::SourceHasKeyword(keyword) => {
            hash.tag(4);
            hash.i64(keyword.runtime_tag());
        }
        crate::TriggerObservationCondition::FriendlyTargetOrdinal(ordinal) => {
            hash.tag(19);
            hash.u32(*ordinal);
        }
        crate::TriggerObservationCondition::ManaSpentReaches(amount) => {
            hash.tag(204);
            hash.u32(*amount);
        }
        crate::TriggerObservationCondition::LeavesWithoutDying => hash.tag(206),
        crate::TriggerObservationCondition::OriginNotBattlefield => hash.tag(207),
        crate::TriggerObservationCondition::Exploited => hash.tag(208),
        crate::TriggerObservationCondition::CausedByOpponent => hash.tag(210),
        crate::TriggerObservationCondition::CausedByOpponentToOwnZone => hash.tag(253),
        crate::TriggerObservationCondition::FirstAttackThisTurn => hash.tag(213),
        crate::TriggerObservationCondition::FirstForObjectThisTurn => hash.tag(215),
        crate::TriggerObservationCondition::CountersBy(scope) => {
            hash.tag(209);
            hash.tag(match scope {
                vizier_content_magic::TriggerControllerScope::Any => 1,
                vizier_content_magic::TriggerControllerScope::SourceController => 2,
                vizier_content_magic::TriggerControllerScope::AttachedController => 3,
                vizier_content_magic::TriggerControllerScope::OpponentOfSourceController => 4,
                vizier_content_magic::TriggerControllerScope::ChosenPlayer => 5,
            });
        }
        crate::TriggerObservationCondition::NotDeclaredAsAttacker => hash.tag(241),
        crate::TriggerObservationCondition::LifeLostExactly(amount) => {
            hash.tag(254);
            hash.u32(*amount);
        }
        crate::TriggerObservationCondition::CounterTotalReaches(total) => {
            hash.tag(205);
            hash.u32(*total);
        }
        crate::TriggerObservationCondition::ExceptFirstDrawOfDrawStep => hash.tag(251),
        crate::TriggerObservationCondition::DrawOrdinal(ordinal) => {
            hash.tag(17);
            hash.u32(*ordinal);
        }
        crate::TriggerObservationCondition::SpellTargetsPermanentTypes(types) => {
            hash.tag(18);
            crate::hash::program::hash_permanent_types(hash, types);
        }
        crate::TriggerObservationCondition::QualifiedSpellCastOrdinal { qualifier, ordinal } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::TRIGGER_QUALIFIED_SPELL_ORDINAL,
            );
            hash.tag(qualifier.tag());
            hash.u32(*ordinal);
        }
        crate::TriggerObservationCondition::TurnSpellOrdinal { qualifier, ordinal } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::TRIGGER_TURN_SPELL_ORDINAL,
            );
            hash.tag(qualifier.map_or(0, vizier_content_magic::SpellCastQualifier::tag));
            hash.u32(*ordinal);
        }
        crate::TriggerObservationCondition::SpellCastOrdinal(ordinal) => {
            hash.tag(2);
            hash.u32(*ordinal);
        }
    }
}
