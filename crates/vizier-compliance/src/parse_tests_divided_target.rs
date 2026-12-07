use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::parse_input;

pub(super) fn assert_divided_target_groups_preserve_each_target_allocation() {
    let source = r#"
compliance = 3;
id = "parser.divided-targets";
case = "divided targets";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;

state {
  player A { life = 20; }
  player B { life = 20; }
}

actions {
  A cast "Fire Covenant" as $spell hold choosing {
    target_group 1 = [A, B];
    divisions 1 = [2, 3];
    variable x = 5;
  };
}
"#;
    let empty = source.replace("A cast \"Fire Covenant\" as $spell hold choosing {\n    target_group 1 = [A, B];\n    divisions 1 = [2, 3];\n    variable x = 5;\n  }", "A choose for $spell choice 0 = division []");
    let empty_input = parse_input(&empty, "empty-divided-targets.mtg").expect("empty division");
    let proto::action::Kind::Choose(choice) = empty_input.actions[0].kind.as_ref().expect("choice")
    else {
        panic!("choice action")
    };
    assert!(
        matches!(choice.value.as_ref().and_then(|value| value.kind.as_ref()), Some(proto::value::Kind::Division(division)) if division.values.is_empty())
    );
    let input = parse_input(source, "divided-targets.mtg").expect("parse divided targets");
    let proto::action::Kind::Cast(cast) = input.actions[0].kind.as_ref().expect("cast") else {
        panic!("cast action");
    };
    let group = &cast.choices.as_ref().expect("choices").target_groups[0];
    assert_eq!(group.targets.len(), 2);
    assert_eq!(group.divisions, [2, 3]);
}
