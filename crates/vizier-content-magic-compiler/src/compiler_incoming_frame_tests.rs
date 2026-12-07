use crate::{FrameSyntaxSubject, default_ruleset};

#[test]
fn incoming_cost_frames_require_each_receipt_before_admission() {
    let sources = include_str!("../../../fixtures/cards/registered-splice-sneak-disturb.jsonl");
    let rules = default_ruleset().unwrap();
    let mut checked = 0;
    for source in sources.lines() {
        let card = crate::compile_oracle_fixture(source, &rules).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).unwrap();
        crate::load_cardpack(&artifact).unwrap();
        for (index, record) in card.frame_syntax.iter().enumerate() {
            if !matches!(
                record.value().subject,
                FrameSyntaxSubject::DisturbCost
                    | FrameSyntaxSubject::SneakCost
                    | FrameSyntaxSubject::SpliceCost(_)
            ) {
                continue;
            }
            let mut missing = card.clone();
            missing.frame_syntax.remove(index);
            assert!(missing.validate_frame_sources().is_err());
            assert!(crate::draft_evidence(&[missing]).is_err());
            checked += 1;
        }
    }
    assert_eq!(checked, 4);
}
