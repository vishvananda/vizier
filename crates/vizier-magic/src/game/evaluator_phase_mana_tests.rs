//! The typed mana action selects only the produced mana's lifetime.
pub(super) fn assert_phase_mana_contract() {
    turn_mana_preserves_quantity_and_turn_expiry_and_ignores_nonpositive_amounts();
    phase_mana_preserves_amount_and_ordinary_mana_keeps_step_expiry();
    nonpositive_phase_mana_produces_no_resource_event();
}

use super::{CoreActionEffect, ProgramEffect, RuntimeValue, evaluate, tests::NoQueries};
use crate::state::ManaExpiry;
use std::collections::BTreeSet;
use vizier_core::PlayerId;
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, Register, RulesetBuilder, ValueType,
};

fn phase_mana_preserves_amount_and_ordinary_mana_keeps_step_expiry() {
    for (kind, expiry) in [
        (ActionKind::ProducePhaseMana, ManaExpiry::Phase),
        (ActionKind::AddResource, ManaExpiry::Step),
    ] {
        assert_eq!(
            effects(kind, 3),
            vec![ProgramEffect::CoreAction(CoreActionEffect::AddResource {
                player: PlayerId(1),
                kind: crate::state::ManaKind::Red,
                amount: 3,
                expires: expiry
            })]
        );
    }
}

fn nonpositive_phase_mana_produces_no_resource_event() {
    for amount in [i64::MIN, -1, 0] {
        assert!(effects(ActionKind::ProducePhaseMana, amount).is_empty());
    }
}

fn effects(kind: ActionKind, amount_value: i64) -> Vec<ProgramEffect> {
    effects_with_lifetime(kind, amount_value, None).unwrap()
}

fn effects_with_lifetime(
    kind: ActionKind,
    amount_value: i64,
    lifetime_tag: Option<i64>,
) -> Result<Vec<ProgramEffect>, super::EvaluationError> {
    let player = Register::new(0, ValueType::Player);
    let resource = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    let mut builder = RulesetBuilder::default();
    builder.provide_capability(Capability::CoreAction(kind));
    let ruleset = builder.freeze().unwrap();
    let expiry = Register::new(3, ValueType::Int);
    let program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(kind)]),
        operations: vec![
            Operation::ConstInt {
                out: resource,
                value: 3,
            },
            Operation::ConstInt {
                out: amount,
                value: amount_value,
            },
            Operation::ConstInt {
                out: expiry,
                value: lifetime_tag.unwrap_or(1),
            },
            Operation::ApplyAction {
                kind,
                inputs: if lifetime_tag.is_some() {
                    vec![player, resource, amount, expiry]
                } else {
                    vec![player, resource, amount]
                },
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    evaluate(
        &NoQueries,
        &ruleset,
        &program,
        vec![RuntimeValue::Player(PlayerId(1))],
    )
}

#[test]
fn phase_mana_remainder_preserves_restrictions_after_source_departure() {
    use crate::game::mana::{ManaSpendKind, ManaSpendPermissions, UnlimitedMana, spend_mana};
    use crate::game::test_support::{BEARS, CARDS, move_to_zone, setup_battlefield};
    use crate::state::{
        ManaKind, ManaRequirement, ObjectReference, ObjectRole, RuleTag, RulesSource, ZoneKind,
    };
    use vizier_core::{ActorId, ClientCommandId, MatchId};

    let player = PlayerId(1);
    let (mut engine, _, _, own, _) = setup_battlefield(MatchId([76; 16]), CARDS, &[BEARS], &[]);
    let source = own[0];
    for expires in [ManaExpiry::Step, ManaExpiry::Phase] {
        let mutation = crate::game::resource_production::mutation(
            engine.rules_query(),
            ObjectReference::Live(source),
            player,
            ManaKind::Red,
            3,
            &[vizier_content_magic::ManaSpendRestrictionDefinition::PayCumulativeUpkeep],
            expires,
        )
        .unwrap();
        let outcome = engine.commit(
            crate::MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(if expires == ManaExpiry::Step { 1 } else { 2 }),
                actor: ActorId(1),
                player,
                base_revision: engine.state.revision,
                origin: crate::CommandOrigin::System,
            },
            RulesSource::Rule(RuleTag(999)),
            vec![mutation],
        );
        assert!(matches!(outcome, crate::MagicOutcome::Committed(_)));
    }
    move_to_zone(
        &mut engine,
        source,
        ZoneKind::Hand,
        Some(player),
        ObjectRole::ZoneCard,
        3,
    );
    let pool = &engine.player(player).unwrap().mana;
    assert_eq!(pool.len(), 2);
    for unit in pool {
        assert!(matches!(unit.source, ObjectReference::LastKnown(_)));
        let payment = spend_mana(
            std::slice::from_ref(unit),
            &[ManaRequirement::Generic(1.into())],
            &ManaSpendKind::CumulativeUpkeep,
            &ManaSpendPermissions::default(),
            UnlimitedMana::default(),
        )
        .unwrap();
        let [remaining] = payment.remaining.as_slice() else {
            panic!("one resource group")
        };
        assert_eq!(remaining.amount.get(), 2);
        assert_eq!(remaining.expires, unit.expires);
        assert_eq!(remaining.restrictions, unit.restrictions);
        assert!(
            spend_mana(
                &payment.remaining,
                &[ManaRequirement::Generic(1.into())],
                &ManaSpendKind::Other,
                &ManaSpendPermissions::default(),
                UnlimitedMana::default()
            )
            .is_none()
        );
    }
    let restored = crate::MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    assert_eq!(&restored.player(player).unwrap().mana, pool);
}

fn turn_mana_preserves_quantity_and_turn_expiry_and_ignores_nonpositive_amounts() {
    for (lifetime, expires) in [
        (vizier_rules::ResourceLifetime::Step, ManaExpiry::Step),
        (vizier_rules::ResourceLifetime::Phase, ManaExpiry::Phase),
        (vizier_rules::ResourceLifetime::Turn, ManaExpiry::Turn),
    ] {
        assert_eq!(
            effects_with_lifetime(ActionKind::AddResource, 7, Some(i64::from(lifetime.tag())))
                .unwrap(),
            vec![ProgramEffect::CoreAction(CoreActionEffect::AddResource {
                player: PlayerId(1),
                kind: crate::state::ManaKind::Red,
                amount: 7,
                expires,
            })]
        );
    }
    for tag in [-1, 0, 4, i64::MAX] {
        for amount in [-1, 0, 1] {
            assert!(effects_with_lifetime(ActionKind::AddResource, amount, Some(tag)).is_err());
        }
    }
    for amount in [i64::MIN, -1, 0] {
        assert!(
            effects_with_lifetime(ActionKind::AddResource, amount, Some(3))
                .unwrap()
                .is_empty()
        );
    }
}
