use std::collections::BTreeSet;

use super::*;
use crate::{
    EffectRecipient, EffectSpec, ObjectSetSelector, PermanentType, ResolutionObjectOwnerSpec,
    TextWordDomain, TriggerPlayer, ZoneMoveDestination, ZoneMovePlacement,
};

pub(super) fn effect_hash(effect: &EffectSpec) -> vizier_core::Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-effect-discriminator-test");
    hash_effect_spec(&mut hash, effect);
    hash.finish()
}

#[test]
fn nested_branch_child_changes_semantic_hash() {
    let branch = |child| EffectSpec::BinaryBranch {
        kind: crate::BinaryBranchKind::Random,
        success: vec![EffectSpec::Conditional {
            condition: crate::EffectCondition::ObjectAttackedThisTurn,
            effect: Box::new(child),
            otherwise: Some(Box::new(EffectSpec::CounterTarget(
                crate::EffectRecipient::Target,
            ))),
        }],
        failure: vec![EffectSpec::CounterTarget(crate::EffectRecipient::Target)],
    };

    assert_ne!(
        effect_hash(&branch(EffectSpec::CounterTarget(
            crate::EffectRecipient::Target
        ))),
        effect_hash(&branch(EffectSpec::CounterOrDestroyTarget))
    );
}

fn assert_chosen_color_condition_has_a_distinct_stable_hash_tag() {
    fn condition_hash(condition: &crate::EffectCondition) -> vizier_core::Hash256 {
        let mut hash = CanonicalHasher::new(b"vizier-effect-condition-tag-test");
        special::hash_effect_condition(&mut hash, condition);
        hash.finish()
    }

    let chosen_color = crate::EffectCondition::ChosenColorIsUniqueMostCommonNontokenColor;
    let active_player = crate::EffectCondition::SourceControllerIsActivePlayer;
    let mut expected = CanonicalHasher::new(b"vizier-effect-condition-tag-test");
    expected.tag(12);

    assert_eq!(condition_hash(&chosen_color), expected.finish());
    for (condition, tag) in [
        (crate::EffectCondition::SourceControllerMaxSpeed, 26),
        (crate::EffectCondition::SourceControllerHasCitysBlessing, 27),
    ] {
        let mut expected = CanonicalHasher::new(b"vizier-effect-condition-tag-test");
        expected.tag(tag);
        assert_eq!(condition_hash(&condition), expected.finish());
    }
    assert_ne!(
        condition_hash(&crate::EffectCondition::SourceControllerMaxSpeed),
        condition_hash(&crate::EffectCondition::SourceControllerHasCitysBlessing),
    );

    assert_ne!(
        condition_hash(&chosen_color),
        condition_hash(&active_player)
    );
}

fn counter_change_hashes_distinguish_counter_and_amount() {
    let all = EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
        optional: false,
        counter: None,
        amount: crate::CounterChangeAmount::RemoveAll,
        recipient: EffectRecipient::AttachedObject,
    });
    let single = EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
        optional: false,
        counter: Some(crate::CounterKind::Charge),
        amount: crate::CounterChangeAmount::RemoveAll,
        recipient: EffectRecipient::AttachedObject,
    });
    assert_ne!(effect_hash(&all), effect_hash(&single));

    let effect = EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
        optional: false,
        counter: Some(crate::CounterKind::PlusOnePlusOne),
        amount: crate::CounterChangeAmount::Fixed(2),
        recipient: EffectRecipient::Target,
    });
    assert_ne!(
        effect_hash(&effect),
        effect_hash(&EffectSpec::Primitive(
            crate::EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(crate::CounterKind::PlusOnePlusOne),
                amount: crate::CounterChangeAmount::PreventedDamage { per: 2 },
                recipient: EffectRecipient::Target,
            }
        ))
    );
}

fn flying_creature_prevention_has_a_distinct_source_hash() {
    let effect = |source| {
        EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
            amount: crate::DamagePreventionAmount::All,
            subject: crate::DamagePreventionSubject::Recipient(EffectRecipient::AbilityController),
            source,
            kind: crate::PreventedDamageKind::Any,
            rider: crate::DamagePreventionRider::None,
        })
    };

    assert_ne!(
        effect_hash(&effect(crate::DamageSourceSpec::FlyingCreatures)),
        effect_hash(&effect(crate::DamageSourceSpec::Target))
    );
}

#[test]
fn first_strike_combat_payment_hashes_its_named_branch_and_payment() {
    let effect = EffectSpec::CombatTargetPayment {
        full_payment: 1,
        partial_payment: 1,
        unpaid_blockers_gain_first_strike: true,
    };
    let mut expected = CanonicalHasher::new(b"vizier-effect-discriminator-test");
    expected.tag(108);
    expected.i64(1);
    expected.i64(1);
    expected.bytes(b"unpaid-blockers-gain-first-strike-v1");

    assert_eq!(effect_hash(&effect), expected.finish());
    assert_ne!(
        effect_hash(&effect),
        effect_hash(&EffectSpec::CombatTargetPayment {
            full_payment: 2,
            partial_payment: 2,
            unpaid_blockers_gain_first_strike: true,
        })
    );
    assert_ne!(
        effect_hash(&effect),
        effect_hash(&EffectSpec::CombatTargetPayment {
            full_payment: 1,
            partial_payment: 1,
            unpaid_blockers_gain_first_strike: false,
        })
    );
}

#[test]
fn combat_membership_hashes_distinguish_selections() {
    use crate::{
        ObjectRelationKind, ObjectSetFilter, ObjectSetSelection, RelatedObjectSetSelector,
    };
    use vizier_rules::CombatMembershipKind;
    let mut hashes = BTreeSet::new();
    for kind in [
        CombatMembershipKind::Remove,
        CombatMembershipKind::BecomeUnblocked,
    ] {
        for recipient in [EffectRecipient::Source, EffectRecipient::Target] {
            for selection in [
                ObjectSetSelection::Single(recipient),
                ObjectSetSelection::Related(RelatedObjectSetSelector {
                    subject: recipient,
                    relation: ObjectRelationKind::CombatOpponent,
                    filters: vec![],
                }),
                ObjectSetSelection::Related(RelatedObjectSetSelector {
                    subject: recipient,
                    relation: ObjectRelationKind::CombatOpponent,
                    filters: vec![ObjectSetFilter::BlockedOnlyByThisCombat { blocker: recipient }],
                }),
            ] {
                let effect = EffectSpec::ChangeCombatMembership { kind, selection };
                assert!(hashes.insert(effect_hash(&effect)));
            }
        }
    }
}

#[test]
fn captured_rule_hashes_distinguish_operands() {
    use vizier_rules::CapturedRuleKind;
    let mut hashes = BTreeSet::new();
    for rule in [
        CapturedRuleKind::AttackIfAble,
        CapturedRuleKind::CantBlock,
        CapturedRuleKind::ControlBlockers,
        CapturedRuleKind::ControlOpposingBlockers,
        CapturedRuleKind::CantRegenerate,
    ] {
        for recipient in [
            EffectRecipient::Target,
            EffectRecipient::Source,
            EffectRecipient::ActivePlayer,
        ] {
            for duration in [
                crate::EffectDuration::UntilEndOfTurn,
                crate::EffectDuration::UntilEndOfCombat,
                crate::EffectDuration::Permanent,
            ] {
                let effect = EffectSpec::CreateRuleEffect {
                    rule,
                    recipient,
                    duration,
                };
                assert!(hashes.insert(effect_hash(&effect)));
            }
        }
    }
}

#[test]
fn closeout_effect_discriminators_are_unique() {
    assert_chosen_color_condition_has_a_distinct_stable_hash_tag();
    counter_change_hashes_distinguish_counter_and_amount();
    flying_creature_prevention_has_a_distinct_source_hash();
    let effects = [
        EffectSpec::ReorderRegionTop {
            count: 3,
            destination: None,
        },
        EffectSpec::MayShuffleTargetLibrary,
        EffectSpec::Primitive(crate::EffectPrimitive::MoveAttachedObject {
            policy: crate::MagicAttachedMovementPolicy {
                tapped: false,
                shuffle_library: false,
            },
            destination: crate::ZoneMoveDestination::SourceControllerBattlefield,
        }),
        EffectSpec::SacrificeBoundObject,
        EffectSpec::DestroyObject {
            recipient: EffectRecipient::AttachedObject,
            regeneration_allowed: true,
        },
        EffectSpec::MayAttachObject {
            player: TriggerPlayer::SubjectController,
            source: EffectRecipient::Source,
            selector: ObjectSetSelector {
                color: None,
                color_negated: false,
                region: vizier_rules::RegionKind::Battlefield,
                region_owner: None,
                permanent_types: vec![PermanentType::Land],
                controller: None,
                owner: None,
                required_subtypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                excluded_keywords: Vec::new(),
                nontoken: false,
                tapped: None,
                tap_history: crate::ObjectSetTapHistory::Any,
                original_expansion: None,
                exclude_source: false,
            },
        },
        EffectSpec::ConditionalSourceGraveyardReturn,
        EffectSpec::PartitionDefendersAndRestrictBlocks,
        EffectSpec::ReplaceBlockDeclarationWithRandomPiles,
        EffectSpec::ControlOpponentToPlayChosenHandCard,
        EffectSpec::EqualizeLandsHandsCreatures,
        EffectSpec::EntersLoseControllerLifeTotal,
        EffectSpec::PlayerLosesGame {
            recipient: crate::EffectRecipient::AbilityController,
        },
        EffectSpec::ControllerSacrificesNontokenPermanentsOrLoses,
        EffectSpec::StaticCantLoseForLifeTotal,
        EffectSpec::StaticReplaceLifeGainWithDraw,
        EffectSpec::StaticBlockPowerRestriction(
            crate::BlockPowerRestriction::MinimumPowerUnlessPaid {
                minimum_power: 3,
                generic_cost: 1,
            },
        ),
        EffectSpec::PlayerMayDraw {
            player: TriggerPlayer::AbilityController,
            count: 1,
        },
        EffectSpec::ChangeTextWords(TextWordDomain::BasicLandType),
        EffectSpec::ChangeTextWords(TextWordDomain::Color),
        EffectSpec::MayCastCreatureCardFaceDown,
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
            object: vizier_content_text::effect::SourceMovementObject::Source,
            optional: false,
            followup: None,
            destination: ZoneMoveDestination::SharedRegion {
                region: vizier_rules::RegionKind::Exile,
                placement: ZoneMovePlacement::Top,
            },
        })),
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
            object: vizier_content_text::effect::SourceMovementObject::Source,
            optional: false,
            destination: ZoneMoveDestination::SharedRegion {
                region: vizier_rules::RegionKind::Ante,
                placement: ZoneMovePlacement::Top,
            },
            followup: Some(crate::SourceMovementFollowup::Effects(Vec::new())),
        })),
        EffectSpec::Primitive(crate::EffectPrimitive::MoveResolutionObject {
            entry: None,
            object: 0,
            destination: ZoneMoveDestination::OwnerRegion {
                region: vizier_rules::RegionKind::Graveyard,
                placement: ZoneMovePlacement::Top,
            },
        }),
        EffectSpec::Primitive(crate::EffectPrimitive::ChangeResolutionObjectOwner {
            object: 0,
            owner: ResolutionObjectOwnerSpec::AbilityController,
            required_region: None,
        }),
    ];
    let hashes = effects.iter().map(effect_hash).collect::<BTreeSet<_>>();

    assert_eq!(hashes.len(), effects.len());
}

#[test]
fn cast_guard_hash_does_not_alias_previous_turn_conditions() {
    use crate::TriggerConditionSpec;
    let mut hashes = std::collections::BTreeSet::new();
    for condition in [
        TriggerConditionSpec::SourceWasBargained,
        TriggerConditionSpec::EnteringCreatureGreaterPowerOrToughness,
        TriggerConditionSpec::SourceWasCast,
        TriggerConditionSpec::NoSpellsCastLastTurn,
        TriggerConditionSpec::PlayerCastTwoOrMoreSpellsLastTurn,
        TriggerConditionSpec::SourceWasEvoked,
    ] {
        let mut hash = vizier_core::CanonicalHasher::new(b"trigger-condition-regression");
        super::trigger_condition::hash(&mut hash, Some(&condition));
        assert!(hashes.insert(hash.finish()));
    }
}

#[test]
fn merged_draw_life_and_revolt_tags_do_not_reuse_main_meanings() {
    for (condition, tag) in [
        (crate::EffectCondition::SourceControllerHandEmpty, 41),
        (
            crate::EffectCondition::SourceControllerPermanentLeftBattlefieldThisTurn,
            44,
        ),
    ] {
        let mut actual = CanonicalHasher::new(b"condition");
        special::hash_effect_condition(&mut actual, &condition);
        let mut expected = CanonicalHasher::new(b"condition");
        expected.tag(tag);
        assert_eq!(actual.finish(), expected.finish());
    }
    for (condition, tag) in [
        (crate::TriggerConditionSpec::SoulbondAvailable, 18),
        (
            crate::TriggerConditionSpec::SourceControllerPermanentLeftBattlefieldThisTurn,
            20,
        ),
    ] {
        let mut actual = CanonicalHasher::new(b"trigger");
        trigger_condition::hash(&mut actual, Some(&condition));
        let mut expected = CanonicalHasher::new(b"trigger");
        expected.bool(true);
        expected.tag(tag);
        assert_eq!(actual.finish(), expected.finish());
    }
    let mut actual = CanonicalHasher::new(b"cost");
    costs::hash(
        &mut actual,
        &[crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::ExileXCardsFromYourGraveyard,
        )],
    );
    let mut expected = CanonicalHasher::new(b"cost");
    hash_len(&mut expected, 1);
    expected.tag(31);
    assert_eq!(actual.finish(), expected.finish());
    assert_eq!(crate::semantic_tag::players::EFFECT_BOUND_DRAW_LIFE, 356);
}
