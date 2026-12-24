use super::*;

#[test]
fn land_prohibitions_keep_their_distinct_restrictions() {
    let cases = [
        (
            serde_json::json!({"kind":"Static","args":{"kind":"Ordinary","affected":{"Players":{"kind":"All"}},"changes":[{"kind":"PlayerRule","args":{"Prohibit":{"PlayLand":{"filter":{"kind":"Any"},"from":null}}}}]}}),
            vizier_content_magic::StaticRestriction::PlayersCantPlayLands,
        ),
        (
            serde_json::json!({"kind":"CantEnter","args":{"cards":{"kind":"CardType","args":"Land"},"from":null}}),
            vizier_content_magic::StaticRestriction::LandsCantEnterBattlefield,
        ),
    ];
    for (value, expected) in cases {
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        let node = lower_ability(&mut Lowering::default(), &ability).unwrap();
        if let NodeAbility::Static(node) = node {
            assert_eq!(
                vizier_content_magic::decode_static_restriction(&node.program),
                Ok(expected)
            );
        } else {
            panic!("expected static restriction");
        }
    }
    // An entry rule about the battlefield itself names no zone to leave.
    let other: ir::Ability = serde_json::from_value(serde_json::json!({"kind":"CantEnter","args":{"cards":{"kind":"CardType","args":"Creature"},"from":{"Shared":"Battlefield"}}})).unwrap();
    assert!(lower_ability(&mut Lowering::default(), &other).is_err());
}
