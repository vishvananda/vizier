use prost::Message;
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::parse_input;

#[test]
fn quoted_type_names_preserve_punctuation_and_bare_names() {
    let source = include_str!("testdata/urzas-tower-overlapping-subtypes-original.mtg");
    let input = parse_input(source, "quoted-type-names.mtg").expect("quoted subtype names");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("local card");
    };
    assert_eq!(card.subtypes, ["Urza's", "Mine", "Power-Plant"]);
    let bare_mine = parse_input(&source.replace("\"Mine\"", "Mine"), "bare-name.mtg")
        .expect("mixed bare and quoted names");
    assert_eq!(input.definitions, bare_mine.definitions);
    let encoded = input.encode_to_vec();
    assert_eq!(
        proto::ComplianceInput::decode(encoded.as_slice()).expect("typed input round trip"),
        input
    );
    assert!(
        parse_input(
            &source.replace("\"Mine\"", "\"Mine\" Tower"),
            "bad-name.mtg"
        )
        .is_err()
    );
}
