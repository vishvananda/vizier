use crate::oracle_node::frame::NodeAbility;
use vizier_content_magic::{EventRole, event_parameter, token_copy_program::CopyChange};
use vizier_rules::{CREATED_OBJECTS_CAPTURE, Operation, ProposalKind, ValueType};

#[test]
fn printed_attacks_gather_defenders_and_schedule_one_created_set() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for (fixture, source_type) in [
        (
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../vizier-magic/tests/printed_recipient_roots/mardu_siegebreaker.jsonl"
            )),
            ValueType::ObjectSet,
        ),
        (
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../vizier-magic/tests/printed_recipient_roots/shredder_shadow_master.jsonl"
            )),
            ValueType::Object,
        ),
    ] {
        let source = serde_json::from_str(fixture.lines().next().unwrap()).unwrap();
        let audit = grammar
            .audit_nodes(&source)
            .expect("ordinary printed grammar");
        assert!(audit.iter().all(|a| a.refusals.is_empty()), "{audit:?}");
        let attack = audit
            .iter()
            .find_map(|node| {
                let NodeAbility::Triggered(trigger) = node.lowered.as_ref()? else {
                    return None;
                };
                (!trigger.body.tokens.is_empty()).then_some(&trigger.body)
            })
            .expect("attack trigger");
        let program = &attack.program;
        let proposals = program
            .operations
            .iter()
            .filter_map(|op| {
                let Operation::ProposeEventWithResult {
                    out,
                    kind: ProposalKind::CreateTokenCopy,
                    inputs,
                } = op
                else {
                    return None;
                };
                Some((*out, inputs))
            })
            .collect::<Vec<_>>();
        let [(receipt, inputs)] = proposals.as_slice() else {
            panic!("one proposal for every defender together");
        };
        assert_eq!(inputs.len(), 6);
        assert_eq!(inputs[0].value_type, source_type);
        assert_eq!(inputs[5].value_type, ValueType::PlayerSet);
        assert!(program.operations.contains(&Operation::ConstBool {
            out: inputs[4],
            value: true,
        }));
        assert!(program.operations.contains(&Operation::Capture {
            capture_tag: CREATED_OBJECTS_CAPTURE,
            value: *receipt,
        }));
        assert_eq!(attack.tokens.len(), 1);
        let own = source_type == ValueType::Object;
        assert_eq!(event_parameter(program, EventRole::Player).is_some(), own);
        assert_eq!(
            attack.tokens[0]
                .copy_changes
                .contains(&CopyChange::RemoveSupertypes),
            own,
        );
        let part = attack.scheduled.as_ref().expect("sacrifice");
        let NodeAbility::Triggered(delayed) = &part.ability else {
            panic!("delayed trigger");
        };
        assert_eq!(
            delayed.body.program,
            vizier_content_magic::mobilize_program::sacrifice_program(),
        );
    }
}
