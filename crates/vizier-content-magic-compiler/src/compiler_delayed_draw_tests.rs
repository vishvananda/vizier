use crate::{EffectRecipient, EffectSpec, NumberExpr, default_ruleset};
use vizier_rules::{ActionKind, Operation, ProposalKind};

pub(crate) fn assigned_ice_spells_share_capture_free_delayed_draw_lowering() {
    let ruleset = default_ruleset().expect("ruleset");
    for source in [
        r#"{"oracle_id":"e744dbb6-2d56-462a-8d49-d79c73944048","name":"Portent","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Look at the top three cards of target player's library, then put them back in any order. You may have that player shuffle.\nDraw a card at the beginning of the next turn's upkeep."}"#,
        r#"{"oracle_id":"469bdca3-d373-4420-9266-921b6605f327","name":"Force Void","layout":"normal","mana_cost":"{2}{U}","type_line":"Instant","oracle_text":"Counter target spell unless its controller pays {1}.\nDraw a card at the beginning of the next turn's upkeep."}"#,
        r#"{"oracle_id":"6b7bbdb7-bdd5-4eb1-912e-f2f810772ac8","name":"Lightning Blow","layout":"normal","mana_cost":"{1}{W}","type_line":"Instant","oracle_text":"Target creature gains first strike until end of turn.\nDraw a card at the beginning of the next turn's upkeep."}"#,
        r#"{"oracle_id":"f763d95e-87af-473f-9b1f-cf16221e5792","name":"Enervate","layout":"normal","mana_cost":"{1}{U}","type_line":"Instant","oracle_text":"Tap target artifact, creature, or land.\nDraw a card at the beginning of the next turn's upkeep."}"#,
    ] {
        let compiled =
            crate::compile_oracle_fixture(source, &ruleset).expect("assigned delayed-draw card");
        let [primary, linked] = compiled.abilities.as_slice() else {
            panic!("expected a primary and delayed companion");
        };
        assert!(matches!(
            primary.spec.effects.last(),
            Some(EffectSpec::ScheduleEffect {
                unless_paid: None,
                boundary,
                effect: crate::ScheduledPayload::Resolve(effect),
            }) if boundary.step == vizier_rules::ScheduleStep::Upkeep
                && boundary.player.is_none()
                && matches!(effect.as_ref(), EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                    count: NumberExpr::Constant(1),
                    recipient: EffectRecipient::AbilityController,
                }))
        ));
        assert!(primary.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                ..
            }
        )));
        assert_eq!(
            linked.spec.effects,
            [EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: NumberExpr::Constant(1),
                recipient: EffectRecipient::AbilityController,
            })]
        );
        assert!(linked.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                ..
            }
        )));
    }
}
