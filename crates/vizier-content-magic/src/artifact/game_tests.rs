use super::*;
#[test]
fn legacy_supported_magic_artifact_preserves_every_byte() {
    let bytes = include_bytes!("../../../../fixtures/cardpacks/supported-playtest.vzc");
    let legacy = load_cardpack(bytes).unwrap();
    let sources = [
        include_str!("../../../../fixtures/cards/supported-playtest.jsonl"),
        include_str!("../../../../fixtures/cards/dungeons.jsonl"),
        include_str!("../../../../fixtures/cards/undercity.jsonl"),
    ];
    let expected = sources
        .into_iter()
        .flat_map(str::lines)
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let card: serde_json::Value = serde_json::from_str(line).unwrap();
            card["oracle_id"].as_str().unwrap().to_owned()
        })
        .collect::<BTreeSet<_>>();
    let actual = legacy
        .catalog
        .cards
        .iter()
        .map(|card| card.oracle_id.clone())
        .collect::<BTreeSet<_>>();
    assert_eq!(actual, expected);
    assert_eq!(legacy.catalog.cards.len(), expected.len());
    assert_eq!(legacy.catalog.dungeons.len(), 4);
    assert_eq!(encode_cardpack(&legacy).unwrap(), bytes.as_slice());
}
