//! Recipient impact: Jump reuses conditional static keyword contributions. Its
//! Equipment/equip mana restriction extends the existing typed restriction IDs;
//! no new wire field or continuation is needed. These proofs execute both players'
//! wire-round-tripped views, independent roots and issued combat/payment actions,
//! including positive and negative fixtures. Unified integration admission is
//! unverified by this local evidence.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! foundation {
    ($slug:literal) => {
        (
            include_str!(concat!(
                "../../../compliance/cases/foundation/jump/",
                $slug,
                ".mtg"
            )),
            include_str!(concat!(
                "../../../compliance/cases/foundation/jump/",
                $slug,
                ".check"
            )),
        )
    };
}

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        let freya = serde_json::from_value(serde_json::json!({
            "oracle_id": "7e3085d8-9d46-41e0-ad9d-54c44d9ef267", "name": "Freya Crescent",
            "layout": "normal", "mana_cost": "{R}", "type_line": "Legendary Creature — Rat Knight",
            "power": "1", "toughness": "1", "keywords": ["Jump"],
            "oracle_text": "Jump — During your turn, Freya Crescent has flying.\n{T}: Add {R}. Spend this mana only to cast an Equipment spell or activate an equip ability."
        })).unwrap();
        CasePackCompiler::for_named_cards_with_sources(&["Freya Crescent", "Plains", "Island", "Swamp", "Mountain", "Forest"], &[freya]).unwrap()
    })
}

fn prove(source: &str, check: &str, diagnostic: Option<&str>) {
    let parsed = parse_input(source, "jump-proof.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let legal = check.starts_with("legal;");
    let mut native = None;
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let mut input = input.clone();
        if path == ExecutionPath::PlayerView {
            input
                .header
                .as_mut()
                .unwrap()
                .tags
                .push("boundary:recipient-root-order".to_owned());
        }
        let fixture = build_fixture(&input, pack.clone()).unwrap();
        let result = execute_fixture_with_path(fixture, &input, path);
        if let Err(error) = &result
            && path == ExecutionPath::PlayerView
            && !legal
            && error.kind() == crate::ComplianceErrorKind::RecipientRejected
        {
            let mut prefix = input.clone();
            prefix.actions.pop().unwrap();
            let executed = execute_fixture_with_path(
                build_fixture(&prefix, pack.clone()).unwrap(),
                &prefix,
                path,
            )
            .unwrap();
            assert_eq!(executed.report.category, CaseCategory::Legal);
            assert_eq!(executed.report.outcomes.len(), prefix.actions.len());
            assert!(executed.report.replay_checked);
            continue;
        }
        let executed = result.unwrap_or_else(|error| panic!("{path:?}: {error:?}\n{source}"));
        assert_eq!(
            executed.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{path:?}: {:?}\n{source}",
            executed.report
        );
        assert_eq!(
            executed.report.outcomes.len(),
            input.actions.len(),
            "{path:?}: {:?}",
            executed.report
        );
        let preceding = input.actions.len() - usize::from(!legal);
        assert!(
            executed.report.outcomes[..preceding]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    proto::ActionResult::Committed | proto::ActionResult::Suspended
                )),
            "{path:?}: {:?}",
            executed.report
        );
        if legal {
            assert!(executed.report.replay_checked);
        } else {
            assert_eq!(
                executed.report.outcomes.last().unwrap().result(),
                proto::ActionResult::Rejected
            );
            if path == ExecutionPath::Native
                && let Some(expected) = diagnostic
            {
                assert_eq!(executed.report.diagnostic.as_deref(), Some(expected));
            }
        }
        let text = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
        for assertion in check.lines().skip(1).filter(|line| !line.is_empty()) {
            assert!(
                text.lines().any(|line| line == assertion),
                "{path:?}: missing {assertion}\n{text}"
            );
        }
        if legal {
            if let Some(native) = &native {
                assert_eq!(&text, native);
            } else {
                native = Some(text);
            }
        }
    }
}

pub(crate) fn conditional_flying_and_its_near_misses_agree_at_both_boundaries() {
    for (source, check) in [
        foundation!("controller-turn"),
        foundation!("other-turn"),
        foundation!("unlabelled"),
        foundation!("no-grant"),
        foundation!("reach"),
    ] {
        prove(source, check, Some("illegal_blocker"));
    }
}

pub(crate) fn equipment_mana_and_its_near_misses_agree_at_both_boundaries() {
    for (source, check) in [
        foundation!("equipment-spell"),
        foundation!("equip-ability"),
        foundation!("non-equipment-spell"),
        foundation!("non-equip-ability"),
    ] {
        prove(source, check, None);
    }
}

#[test]
fn freya_canonical_oracle_works_through_both_boundaries() {
    prove(
        include_str!("../../../compliance/cases/sets/FIN/freya-crescent.mtg"),
        include_str!("../../../compliance/cases/sets/FIN/freya-crescent.check"),
        None,
    );
}
