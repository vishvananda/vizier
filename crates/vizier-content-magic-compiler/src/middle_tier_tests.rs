use super::*;
use crate::{
    AbilityZone, EffectCondition, EffectRecipient, ResolutionSubgameDefinition, SubgameDeckSource,
    SubgameResultPlayers, ZoneMoveDestination,
};
use vizier_rules::{ScheduleBoundaryKind, ScheduleStep};

#[test]
fn census_descends_through_every_effect_container() {
    let boundary = ScheduleBoundaryKind::any(ScheduleStep::End);
    let leaf = Box::new(EffectSpec::CounterTarget(crate::EffectRecipient::Target));
    let wrappers = [
        EffectSpec::Conditional {
            condition: EffectCondition::ObjectAttackedThisTurn,
            effect: Box::new(EffectSpec::EmptyTargetPlayerManaPool),
            otherwise: Some(leaf.clone()),
        },
        EffectSpec::ScheduleEffect {
            unless_paid: None,
            boundary,
            effect: crate::ScheduledPayload::Resolve(leaf.clone()),
        },
        EffectSpec::ScheduleEffect {
            boundary,
            unless_paid: Some((EffectRecipient::AbilityController, 2)),
            effect: crate::ScheduledPayload::Resolve(leaf.clone()),
        },
        EffectSpec::CreateDelayedZoneChangeTrigger {
            event: crate::DelayedObjectEvent::ZoneChange {
                from_zone: AbilityZone::Battlefield,
                to_zone: AbilityZone::Graveyard,
            },
            subject: EffectRecipient::Source,
            effect: leaf.clone(),
        },
        EffectSpec::PlaySubgame {
            definition: ResolutionSubgameDefinition {
                decks: SubgameDeckSource::Libraries,
                result_players: SubgameResultPlayers::Nonwinners,
            },
            aftermath: leaf,
        },
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
            object: vizier_content_text::effect::SourceMovementObject::Source,
            optional: false,
            destination: ZoneMoveDestination::OwnerHand,
            followup: Some(crate::SourceMovementFollowup::Effects(vec![
                EffectSpec::EmptyTargetPlayerManaPool,
                EffectSpec::CounterTarget(crate::EffectRecipient::Target),
            ])),
        })),
        EffectSpec::BinaryBranch {
            kind: crate::BinaryBranchKind::Random,
            success: vec![EffectSpec::EmptyTargetPlayerManaPool],
            failure: vec![EffectSpec::CounterTarget(crate::EffectRecipient::Target)],
        },
    ];
    for wrapper in wrappers {
        let expected = match &wrapper {
            EffectSpec::Primitive(primitive) => variant_name(primitive),
            effect => variant_name(effect),
        };
        let nested = EffectSpec::Conditional {
            condition: EffectCondition::ObjectAttackedThisTurn,
            effect: Box::new(wrapper),
            otherwise: None,
        };
        let mut variants = BTreeSet::new();
        collect_effect(&nested, &mut variants);
        assert!(variants.contains(&expected), "{expected}");
        assert!(variants.contains("CounterTarget"), "{expected}");
        if matches!(
            expected.as_str(),
            "BinaryBranch" | "Conditional" | "MoveSource"
        ) {
            assert!(variants.contains("EmptyTargetPlayerManaPool"), "{expected}");
        }
    }
    let mut primitives = BTreeSet::new();
    for primitive in [
        crate::EffectPrimitive::Draw {
            count: crate::NumberExpr::Constant(2),
            recipient: EffectRecipient::AbilityController,
        },
        crate::EffectPrimitive::DealDamage {
            amount: crate::NumberExpr::Constant(3),
            recipient: EffectRecipient::Target,
            kind: (),
        },
        crate::EffectPrimitive::PreventDamage {
            amount: crate::DamagePreventionAmount::All,
            subject: crate::DamagePreventionSubject::All,
            source: crate::DamageSourceSpec::Any,
            kind: crate::PreventedDamageKind::Any,
            rider: crate::DamagePreventionRider::None,
        },
        crate::EffectPrimitive::ReplaceDamage {
            amount: crate::DamageReplacementAmount::All,
            recipient: EffectRecipient::Target,
            source: crate::DamageSourceSpec::Any,
            outcome: crate::DamageReplacementOutcome::RedirectToSource,
        },
    ] {
        collect_effect(&EffectSpec::Primitive(primitive), &mut primitives);
    }
    assert_eq!(
        primitives,
        BTreeSet::from([
            "Draw".into(),
            "DealDamage".into(),
            "PreventDamage".into(),
            "ReplaceDamage".into(),
        ])
    );
}

#[test]
fn subgame_census_distinguishes_structured_aftermath_from_direct_program() {
    let source = include_str!("../../../fixtures/cards/subgame.jsonl");
    let card = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap()).unwrap();
    let usage = MiddleTierUsage::from_card(&card);
    assert!(card.abilities[0].resolution_subgame.is_some());
    assert!(!usage.effect_spec.contains("PlaySubgame"));
    assert!(
        !usage
            .effect_spec
            .contains("SelectedPlayersLoseLifeFraction")
    );

    let (ast, ..) = crate::compiler_subgame::library_subgame_life_loss(
        SubgameResultPlayers::Nonwinners,
        2,
        vizier_rules::IntegerDivisionRounding::Ceiling,
    );
    let mut variants = BTreeSet::new();
    collect_ability_spec(&AbilitySpec::from_ast(&ast), &mut variants);
    assert!(variants.contains("PlaySubgame"));
    assert!(variants.contains("SelectedPlayersLoseLifeFraction"));
}

#[test]
fn census_includes_generated_token_abilities() {
    let source = include_str!("../../../fixtures/cards/sets/SNC/candidates.jsonl")
        .lines()
        .find(|line| line.contains("184c763c-b52a-471c-bd87-d01729ebe5e4"))
        .expect("Glittermonger source");
    let card = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap()).unwrap();
    assert_eq!(card.tokens.len(), 1);
    let mut token_usage = MiddleTierUsage::default();
    let ability = &card.tokens[0].abilities[0];
    collect_ability_ast(&ability.ast, &mut token_usage.ability_ast);
    collect_ability_spec(&ability.spec, &mut token_usage.effect_spec);
    collect_program(&ability.program, &mut token_usage.action_kind);
    let usage = MiddleTierUsage::from_card(&card);
    let mut creator_only = card.clone();
    creator_only.tokens.clear();
    let creator_usage = MiddleTierUsage::from_card(&creator_only);
    assert_ne!(
        usage, creator_usage,
        "token contributes independent semantics"
    );
    assert!(!token_usage.effect_spec.is_empty());
    assert!(!token_usage.action_kind.is_empty());
    assert!(token_usage.ability_ast.is_subset(&usage.ability_ast));
    assert!(token_usage.effect_spec.is_subset(&usage.effect_spec));
    assert!(token_usage.action_kind.is_subset(&usage.action_kind));
}
