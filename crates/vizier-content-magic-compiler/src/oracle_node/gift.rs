//! A permanent's promise and its entry delivery (rule 702.174a–e).
use oracle_ir_grammar::model::ir;
use vizier_content_magic::GiftKind;
use vizier_rules::{ActionKind, ProgramKind, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability, PathStep};
use super::frame::{NodeAbility, NodeBody, NodeTriggered};
use super::group::{GroupKind, NodeGroup, NodePart};
use super::mechanic_cast::NodeDeclaration;
use super::trigger::{self, NodeTrigger};
use crate::{AbilityZone, TriggerCapture, TriggerConditionSpec, TriggerEventKind, TriggerSubject};

#[path = "cost_branch.rs"]
mod cost_branch;

pub(super) fn madness_branch(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    cost: &ir::Cost,
    paid: &ir::Ability,
    unpaid: &ir::Ability,
) -> Lowered<NodeAbility> {
    cost_branch::madness(lowering, ability, cost, paid, unpaid)
}

pub(super) fn teamwork(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    cost: &ir::Cost,
    paid: &ir::Ability,
    unpaid: &ir::Ability,
) -> Lowered<NodeAbility> {
    let (threshold, body) = cost_branch::teamwork(lowering, ability, cost, paid, unpaid)?;
    let program = crate::compiler_effects::constant_restriction_program(
        vec![i64::from(threshold)],
        vizier_rules::RestrictionKind::Teamwork,
    );
    let declaration = NodeAbility::Static(super::static_ability::NodeStatic {
        contribution: None,
        effects: Vec::new(),
        program,
        zones: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    });
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "Teamwork",
        listed: false,
        declaration: None,
        parts: vec![
            NodePart::new(declaration, "keyword.teamwork", "cost.teamwork"),
            NodePart::new(NodeAbility::Spell(body), "spell.teamwork", "spell.teamwork"),
        ],
        catalog: None,
    })))
}

pub(super) fn lower(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<NodeAbility> {
    if let ir::Ability::Gift {
        gift,
        promised: Some(promised),
        unpromised: Some(unpromised),
    } = ability
    {
        return cost_branch::gift_card(lowering, ability, gift, promised, unpromised);
    }
    let ir::Ability::Gift {
        gift,
        promised: None,
        unpromised: None,
    } = ability
    else {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Slot("spell gift branches"),
        ));
    };
    let [part] = gift.as_slice() else {
        return Err(lowering.refuse("Ability", ability, NodeCapability::Slot("gift deliveries")));
    };
    let (kind, mut scope) = delivery(lowering, ability, part)?;
    super::operation::apply(&mut scope, ActionKind::RecordGivenGift, Vec::new(), 1);
    let mut body = NodeBody::from_program(scope.emitter.finish(ProgramKind::TriggerResolution));
    body.tokens = scope.tokens;
    let mut spec = trigger::spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    spec.to_zone = Some(AbilityZone::Battlefield);
    spec.intervening_condition = Some(TriggerConditionSpec::SourceGiftPromised);
    let ability = NodeAbility::Triggered(Box::new(NodeTriggered {
        condition: None,
        trigger: NodeTrigger {
            spec,
            alternatives: Vec::new(),
            captures: Some(vec![TriggerCapture::GiftRecipient]),
            optional_resolution: false,
            reads_source: false,
            damage_subject: None,
            attacker_is_active: false,
        },
        body,
        zones: None,
    }));
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "Gift",
        // The face declaration already names the gift and its printed origin.
        listed: false,
        declaration: Some(NodeDeclaration::Gift(kind)),
        parts: vec![NodePart::new(
            ability,
            "trigger.gift_entry",
            "trigger.gift_entry",
        )],
        catalog: None,
    })))
}

/// Verify the delivery with the ordinary body and token owners before recording
/// the matching runtime declaration. The recipient is bound by the gift frame.
fn delivery(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    delivery: &ir::Program,
) -> Lowered<(GiftKind, Scope)> {
    let mut scope = Scope::default();
    scope.gift_recipient = Some(scope.emitter.parameter(ValueType::Player));
    lowering.field("gift", |lowering| {
        lowering.at(PathStep::Index(0), |lowering| {
            super::body::lower_program(lowering, &mut scope, delivery)
        })
    })?;
    // The declaration records the same gift that the typed delivery emits.
    let [ir::Instruction::Effect { operation, .. }] = delivery.instructions.as_slice() else {
        return Err(lowering.refuse("Ability", ability, NodeCapability::Slot("gift kind")));
    };
    let kind = if let ir::Operation::Draw {
        players: ir::PlayerSet::One(ir::PlayerRef::GiftedPlayer),
        amount: ir::Expr::Constant(1),
    } = operation
    {
        GiftKind::Card
    } else if let ir::Operation::CreateTokens {
        players: ir::PlayerSet::One(ir::PlayerRef::GiftedPlayer),
        tokens,
        entry,
    } = operation
        && matches!(
            tokens.as_slice(),
            [ir::TokenSpec {
                amount: ir::Expr::Constant(1),
                ..
            }]
        )
    {
        let [actual] = scope.tokens.as_slice() else {
            return Err(lowering.refuse("Ability", ability, NodeCapability::Slot("gift kind")));
        };
        [
            GiftKind::Food,
            GiftKind::Treasure,
            GiftKind::TappedFish,
            GiftKind::Octopus,
        ]
        .into_iter()
        .find(|kind| {
            let Some(mut expected) = crate::compiler_gift::gift_token(*kind) else {
                return false;
            };
            if *kind == GiftKind::TappedFish {
                expected.entry_mode = crate::TokenEntryMode::Tapped;
            }
            entry.tapped == (*kind == GiftKind::TappedFish) && *actual == expected
        })
        .ok_or_else(|| lowering.refuse("Ability", ability, NodeCapability::Slot("gift kind")))?
    } else if let ir::Operation::Keyword {
        actor: ir::PlayerSet::One(ir::PlayerRef::GiftedPlayer),
        action: ir::KeywordAction::TakeExtraTurn { times: None },
    } = operation
    {
        GiftKind::ExtraTurn
    } else {
        return Err(lowering.refuse("Ability", ability, NodeCapability::Slot("gift kind")));
    };
    Ok((kind, scope))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::tests::audit;

    #[test]
    fn token_gifts_bind_one_catalog_definition_and_the_recipient() {
        for (text, expected) in [
            ("Gift a tapped Fish", GiftKind::TappedFish),
            ("Gift an Octopus", GiftKind::Octopus),
            ("Gift a Food", GiftKind::Food),
            ("Gift a Treasure", GiftKind::Treasure),
        ] {
            let rows = audit("Creature — Bird", text);
            let Some(NodeAbility::Group(group)) = &rows[0].lowered else {
                panic!("{text}: {:?}", rows[0].refusals)
            };
            assert_eq!(group.declaration, Some(NodeDeclaration::Gift(expected)));
            let NodeAbility::Triggered(trigger) = &group.parts[0].ability else {
                panic!("gift delivery trigger")
            };
            assert_eq!(trigger.body.tokens.len(), 1);
            assert_eq!(
                trigger.trigger.captures.as_deref(),
                Some([TriggerCapture::GiftRecipient].as_slice())
            );
            assert!(
                trigger
                    .body
                    .program
                    .parameters
                    .iter()
                    .any(|p| p.value_type == ValueType::Definition)
            );
        }
    }

    #[test]
    fn malformed_octopus_definition_is_refused() {
        let face: serde_json::Value =
            serde_json::from_str(include_str!("../testdata/octomancer-v240-face.json")).unwrap();
        let mut value = face["readings"][0]["card"]["abilities"][0]["args"]["ability"].clone();
        value["args"]["gift"][0]["instructions"][0]["args"]["operation"]["args"]["tokens"][0]["recipe"]
            ["Defined"]["power_toughness"][0]["args"] = 7.into();
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        assert!(lower(&mut Lowering::default(), &ability).is_err());
    }
}
