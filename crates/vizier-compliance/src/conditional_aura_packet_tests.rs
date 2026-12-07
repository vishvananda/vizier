//! The packet composes existing recipient shapes. The block-restriction compiler
//! repair restores an existing additional cost; no view representation changes.
//! These local native and recipient-root proofs do not certify unified publication.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

fn verify(source: &str, expected: &str, card: &str) {
    let parsed = parse_input(source, "conditional-aura-packet.mtg").unwrap();
    let pack = CasePackCompiler::for_named_cards(&[
        card,
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Onyx Goblet",
        "Marble Chalice",
        "Jackhammer",
    ])
    .unwrap()
    .compile_fixture(&parsed)
    .unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let source = if matches!(path, ExecutionPath::PlayerView) {
            source.replace("tags = [", "tags = [\"boundary:recipient-root-order\", ")
        } else {
            source.to_owned()
        };
        let input = elaborate_input(
            parse_input(&source, "conditional-aura-packet.mtg").unwrap(),
            &pack,
        )
        .unwrap();
        let executed =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path)
                .unwrap_or_else(|error| panic!("{card} {path:?}: {error}"));
        assert_eq!(
            executed.report.category,
            CaseCategory::Legal,
            "{card} {path:?}: {:?}",
            executed.report
        );
        assert_eq!(executed.report.outcomes.len(), input.actions.len());
        assert!(executed.report.replay_checked);
        let output = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
        for fact in expected.lines().filter(|line| !line.is_empty()) {
            assert!(
                output.lines().any(|line| line == fact),
                "{card} {path:?}: missing {fact}: {output}"
            );
        }
    }
}

fn battle_brawler_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/sets/FRF/battle-brawler.mtg"),
        include_str!("../../../compliance/cases/sets/FRF/battle-brawler.check"),
        "Battle Brawler",
    );
}

fn abzan_kin_guard_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/sets/FRF/abzan-kin-guard.mtg"),
        include_str!("../../../compliance/cases/sets/FRF/abzan-kin-guard.check"),
        "Abzan Kin-Guard",
    );
}

fn flickering_ward_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/sets/TMP/flickering-ward.mtg"),
        include_str!("../../../compliance/cases/sets/TMP/flickering-ward.check"),
        "Flickering Ward",
    );
}

fn stasis_cell_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/sets/RAV/stasis-cell.mtg"),
        include_str!("../../../compliance/cases/sets/RAV/stasis-cell.check"),
        "Stasis Cell",
    );
}

fn contaminated_bond_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/sets/MRD/contaminated-bond.mtg"),
        include_str!("../../../compliance/cases/sets/MRD/contaminated-bond.check"),
        "Contaminated Bond",
    );
}

fn sinister_possession_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/sets/DGM/sinister-possession.mtg"),
        include_str!("../../../compliance/cases/sets/DGM/sinister-possession.check"),
        "Sinister Possession",
    );
}

fn contaminated_ground_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/sets/ROE/contaminated-ground.mtg"),
        include_str!("../../../compliance/cases/sets/ROE/contaminated-ground.check"),
        "Contaminated Ground",
    );
}

fn krark_clan_ogre_agrees_through_recipient_roots() {
    verify(
        include_str!("../../../compliance/cases/sets/5DN/krark-clan-ogre.mtg"),
        include_str!("../../../compliance/cases/sets/5DN/krark-clan-ogre.check"),
        "Krark-Clan Ogre",
    );
}

fn missing_sacrifice_is_rejected_through_recipient_roots() {
    let source = include_str!(
        "../../../compliance/cases/foundation/05-effects/sacrifice-block-restriction-requires-payment.mtg"
    );
    let parsed = parse_input(source, "unpaid-block-restriction.mtg").unwrap();
    let pack = CasePackCompiler::for_named_cards(&["Mountain"])
        .unwrap()
        .compile_fixture(&parsed)
        .unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let source = if matches!(path, ExecutionPath::PlayerView) {
            source.replace("tags = [", "tags = [\"boundary:recipient-root-order\", ")
        } else {
            source.to_owned()
        };
        let input = elaborate_input(
            parse_input(&source, "unpaid-block-restriction.mtg").unwrap(),
            &pack,
        )
        .unwrap();
        let mut prefix = input.clone();
        prefix.actions.clear();
        let before =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &prefix, path)
                .unwrap();
        assert_eq!(before.report.category, CaseCategory::Legal);
        let result =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path);
        match result {
            Ok(executed) => {
                assert_eq!(
                    executed.report.category,
                    CaseCategory::Illegal,
                    "{path:?}: {:?}",
                    executed.report
                );
                assert_eq!(executed.report.outcomes.len(), 1);
            }
            Err(error) => {
                assert_eq!(path, ExecutionPath::PlayerView);
                assert_eq!(
                    error.kind(),
                    crate::ComplianceErrorKind::RecipientRejected,
                    "{error}"
                );
            }
        }
    }
}

pub(crate) fn assert_packet_contracts() {
    battle_brawler_agrees_through_recipient_roots();
    abzan_kin_guard_agrees_through_recipient_roots();
    flickering_ward_agrees_through_recipient_roots();
    stasis_cell_agrees_through_recipient_roots();
    contaminated_bond_agrees_through_recipient_roots();
    sinister_possession_agrees_through_recipient_roots();
    contaminated_ground_agrees_through_recipient_roots();
    krark_clan_ogre_agrees_through_recipient_roots();
    missing_sacrifice_is_rejected_through_recipient_roots();
}
