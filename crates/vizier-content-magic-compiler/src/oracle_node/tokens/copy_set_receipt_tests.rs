//! A proposal over a set produces one receipt, distinct from its source set.
use crate::oracle_node::CompilePath;
use vizier_rules::{
    CREATED_OBJECTS_CAPTURE, Operation, ProposalKind, ScheduleBoundaryKind, ScheduleStep, ValueType,
};

#[test]
fn attacking_copy_sets_schedule_their_own_receipts() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (name, oracle, kind, cost, text, keywords, timing) in [
        (
            "Mirror-Style Master",
            "6a871d70-a46d-4357-8c7d-876f7a004eb7",
            "Creature — Human Warrior",
            "{4}{R}{R}",
            "Backup 1 (When this creature enters, put a +1/+1 counter on target creature. If that's another creature, it gains the following ability until end of turn.)\nWhenever this creature attacks, for each attacking modified creature you control, create a tapped and attacking token that's a copy of that creature. Exile those tokens at end of combat. (Equipment, Auras you control, and counters are modifications.)",
            ["Backup"],
            ScheduleStep::EndOfCombat,
        ),
        (
            "Redoubled Stormsinger",
            "792c4d38-41e6-49eb-bd4e-de0a5ac8330f",
            "Creature — Orc Wizard",
            "{2}{R}",
            "First strike\nWhenever this creature attacks, for each creature token you control that entered this turn, create a tapped and attacking token that's a copy of that token. At the beginning of the next end step, sacrifice those tokens.",
            ["First strike"],
            ScheduleStep::End,
        ),
    ] {
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id":oracle, "name":name,
            "layout":"normal", "type_line":kind, "mana_cost":cost,
            "power":"3", "toughness":"3", "oracle_text":text, "keywords":keywords,
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let [before @ .., producer, child] = card.abilities.as_slice() else {
            panic!("missing attack trigger and delayed payload");
        };
        let program = &producer.program;
        let mut proposals = program.operations.iter().filter_map(|op| {
            if let Operation::ProposeEventWithResult {
                kind: ProposalKind::CreateTokenCopy,
                out,
                inputs,
            } = op
            {
                return Some((*out, inputs.as_slice()));
            }
            None
        });
        let (receipt, [objects, _, _, _, tapped, attacking]) = proposals.next().unwrap() else {
            panic!("expected a counted copy with both entry flags");
        };
        assert!(proposals.next().is_none());
        assert_eq!(objects.value_type, ValueType::ObjectSet);
        assert_ne!(receipt, *objects);
        for &out in [tapped, attacking] {
            assert!(
                program
                    .operations
                    .contains(&Operation::ConstBool { out, value: true })
            );
        }
        assert!(program.operations.contains(&Operation::Capture {
            capture_tag: CREATED_OBJECTS_CAPTURE,
            value: receipt,
        }));
        assert_eq!(
            vizier_content_magic::delayed_arrivals::created_schedule(program),
            Some(ScheduleBoundaryKind::any(timing))
        );
        assert!(!child.intrinsic);
        if timing == ScheduleStep::EndOfCombat {
            let [backup] = before else {
                panic!("missing Backup")
            };
            assert_eq!(
                backup.continuous_programs,
                [crate::compiler_ability_grant::independent_contribution(
                    producer.ordinal
                )]
            );
            assert_eq!(
                child.program,
                vizier_content_magic::captured_set_exile_program()
            );
        } else {
            assert_eq!(
                child.program,
                vizier_content_magic::mobilize_program::sacrifice_program()
            );
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
