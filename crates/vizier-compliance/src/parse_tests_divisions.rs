//! The `divisions` announcement grammar, which gives each target of one
//! target group the share of a divided total its controller chose.

use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::parse_input;
use crate::ComplianceErrorKind;

fn source(choices: &str) -> String {
    format!(
        r#"compliance = 3;
id = "local.divisions";
case = "divided announcement";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["local"];
covers = ["601.2d"];

definitions {{
  card @spoils {{
    name = "Local Distributor";
    mana_cost = [variable 1, colored black 1];
    types = [sorcery];
    abilities {{ spell distribute_x_counters_by_opponent_graveyard plus_one_plus_one target creature; }}
  }}
  card @target {{ name = "Local Target"; types = [creature]; power = 1; toughness = 1; }}
}}

state {{
  card @target as $first {{ owner = A; controller = A; zone = battlefield; }}
  card @target as $second {{ owner = A; controller = A; zone = battlefield; }}
  mana A = {{ black: 1, colorless: 3 }};
}}

actions {{
  A cast "Local Distributor" as $spoils choosing {{
{choices}
  }};
}}
"#
    )
}

fn target_groups(input: &proto::ComplianceInput) -> &[proto::TargetGroupChoice] {
    let Some(proto::action::Kind::Cast(cast)) = input.actions[0].kind.as_ref() else {
        panic!("cast action")
    };
    &cast.choices.as_ref().expect("choices").target_groups
}

pub(super) fn divisions_attach_to_their_own_target_group() {
    let input = parse_input(
        &source(
            "    target_group 1 = [$first, $second];\n    divisions 1 = [1, 2];\n    variable x = 3;",
        ),
        "divisions.mtg",
    )
    .expect("parse divisions");
    let groups = target_groups(&input);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].occurrence, 1);
    assert_eq!(groups[0].divisions, [1, 2]);
}

pub(super) fn a_target_group_without_divisions_keeps_an_empty_division_list() {
    let input = parse_input(
        &source("    target_group 1 = [$first];\n    variable x = 1;"),
        "divisions.mtg",
    )
    .expect("parse undivided group");
    assert!(target_groups(&input)[0].divisions.is_empty());
}

pub(super) fn divisions_require_one_matching_target_group() {
    for choices in [
        "    target_group 1 = [$first];\n    divisions 2 = [1];\n    variable x = 1;",
        "    divisions 1 = [1];\n    target_group 1 = [$first];\n    variable x = 1;",
        "    target_group 1 = [$first];\n    divisions 1 = [1];\n    divisions 1 = [1];\n    variable x = 1;",
    ] {
        let error = parse_input(&source(choices), "divisions.mtg").expect_err("rejected divisions");
        assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
    }
}
