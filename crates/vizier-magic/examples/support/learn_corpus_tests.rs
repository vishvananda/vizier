//! The corpus codec. A capture is hours of machine time, so a row that does
//! not read back exactly as it was written costs the whole run.

use std::io::Cursor;

use vizier_core::Hash256;
use vizier_core::PlayerId;
use vizier_magic::bot_search::{FeatureArtifactPins, MaterialFeatures, MaterialTerm};

use super::{RowResult, Writer, read_from};
use crate::game::{CandidatePair, Outcome, RootValue, Sample};

fn features(life: i64, creatures: i64) -> MaterialFeatures {
    let mut features = MaterialFeatures::ZERO;
    features.add(MaterialTerm::Life, life);
    features.add(MaterialTerm::CreatureBase, creatures);
    features
}

fn pins() -> FeatureArtifactPins {
    FeatureArtifactPins::new(Hash256([1; 32]), Hash256([2; 32]), Hash256([3; 32]))
}

/// One game written to memory, header included.
fn written(game: u64, matchup: u64, outcome: Outcome, samples: &[Sample]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut writer = Writer::to(&mut bytes, pins()).expect("header");
    writer
        .write_game(game, matchup, outcome, samples)
        .expect("rows");
    writer.finish().expect("flush");
    drop(writer);
    bytes
}

/// The even decisions carry candidates, so the codec is exercised with and
/// without them in the same corpus. Their slot counts differ from each
/// other's, which is what a reader has to walk correctly now that a row
/// carries a variable number of variable-length candidates.
fn pair(decision: u64) -> Option<CandidatePair> {
    (decision % 2 == 0).then(|| CandidatePair {
        entries: vec![
            (vec![11, 12, 13], 4_200),
            (vec![21, 22], -700),
            (vec![31], 0),
            (vec![41, 42, 43, 44], -12_345),
        ],
    })
}

fn sample(viewer: PlayerId, actor: PlayerId, decision: u64, root: Option<RootValue>) -> Sample {
    Sample {
        viewer,
        actor,
        turn: 3 + decision,
        decision,
        slots: vec![1, 2, 2, 999_999],
        features: features(20 - i64::try_from(decision).unwrap_or(0), 2),
        root,
        pair: pair(decision),
    }
}

/// A corpus written to memory and read back is the same corpus.
#[test]
fn a_game_round_trips_through_the_codec() {
    let samples = vec![
        sample(
            PlayerId(1),
            PlayerId(1),
            0,
            Some(RootValue {
                score: -1_234,
                completed_depth: 4,
            }),
        ),
        sample(
            PlayerId(2),
            PlayerId(1),
            0,
            Some(RootValue {
                score: -1_234,
                completed_depth: 4,
            }),
        ),
        sample(PlayerId(1), PlayerId(2), 1, None),
        sample(PlayerId(2), PlayerId(2), 1, None),
    ];
    let bytes = written(7, 3, Outcome::Win(PlayerId(2)), &samples);
    let rows = read_from(&mut Cursor::new(bytes), "memory", pins()).expect("read");
    assert_eq!(rows.len(), 4);
    for (row, sample) in rows.iter().zip(&samples) {
        assert_eq!(row.game, 7);
        assert_eq!(row.matchup, 3);
        assert_eq!(u64::from(row.decision), sample.decision);
        assert_eq!(u64::from(row.turn), sample.turn);
        assert_eq!(row.viewer, sample.viewer.0);
        assert_eq!(row.actor, sample.actor.0);
        assert_eq!(row.root, sample.root);
        assert_eq!(row.pair, sample.pair, "the contrast pair round trips");
        assert_eq!(row.slots, sample.slots);
        assert_eq!(
            row.features,
            sample
                .features
                .values()
                .iter()
                .map(|value| i32::try_from(*value).expect("feature"))
                .collect::<Vec<_>>()
        );
    }
    assert_eq!(rows[0].result, RowResult::Lost, "seat one lost this game");
    assert_eq!(rows[1].result, RowResult::Won);
    assert_eq!(rows[0].label(), Some(0.0));
    assert_eq!(rows[1].label(), Some(1.0));
}

/// A value the search never completed stays absent through the file, because
/// a zero there would read as an even position.
#[test]
fn an_absent_root_value_survives_the_file() {
    let samples = vec![sample(PlayerId(1), PlayerId(1), 0, None)];
    let bytes = written(0, 0, Outcome::Draw, &samples);
    let rows = read_from(&mut Cursor::new(bytes), "memory", pins()).expect("read");
    assert_eq!(rows[0].root, None);
    assert_eq!(rows[0].result, RowResult::Even);
    assert_eq!(rows[0].label(), Some(0.5));
}

/// A game the clock cut off is a measurement that failed, not a position to
/// learn from.
#[test]
fn an_unfinished_game_keeps_its_rows_without_an_outcome() {
    // A cut-off game used to contribute nothing, which threw away the machine
    // time that produced its rows. They are kept, with no outcome to be
    // scored against, because their search values are most of a target.
    let samples = vec![
        sample(PlayerId(1), PlayerId(1), 0, None),
        sample(PlayerId(2), PlayerId(1), 0, None),
    ];
    let bytes = written(0, 0, Outcome::Unfinished, &samples);
    let rows = read_from(&mut Cursor::new(bytes), "memory", pins()).expect("read");
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row.result == RowResult::Unknown));
    assert!(rows.iter().all(|row| row.label().is_none()));
}

/// A corpus fitted for another theory is refused rather than misread: the
/// per-row feature vector is the theory's own width.
#[test]
fn a_corpus_for_another_theory_is_refused() {
    let mut bytes = b"VZLC-06\n".to_vec();
    bytes.extend_from_slice(&7_u32.to_le_bytes());
    let error = read_from(&mut Cursor::new(bytes), "memory", pins()).expect_err("refused");
    assert!(error.contains("7 theory terms"), "{error}");
    // V5 lacks context pins, so a trainer cannot trust its slot identities.
    let error =
        read_from(&mut Cursor::new(b"VZLC-05\n".to_vec()), "memory", pins()).expect_err("refused");
    assert!(error.contains("not a corpus file"), "{error}");
}

/// A record cut short is an error, not a short row.
#[test]
fn a_truncated_record_is_refused() {
    let samples = vec![sample(PlayerId(1), PlayerId(1), 0, None)];
    let mut bytes = written(0, 0, Outcome::Draw, &samples);
    bytes.truncate(bytes.len() - 5);
    let error = read_from(&mut Cursor::new(bytes), "memory", pins()).expect_err("refused");
    assert!(error.contains("truncated"), "{error}");
}

#[test]
fn a_corpus_for_another_feature_context_is_refused() {
    let bytes = written(0, 0, Outcome::Draw, &[]);
    for different in [
        FeatureArtifactPins {
            schema: pins().schema + 1,
            ..pins()
        },
        FeatureArtifactPins::new(Hash256([4; 32]), pins().format, pins().pool),
        FeatureArtifactPins::new(pins().cardpack, Hash256([4; 32]), pins().pool),
        FeatureArtifactPins::new(pins().cardpack, pins().format, Hash256([4; 32])),
    ] {
        let error = read_from(&mut Cursor::new(&bytes), "memory", different).expect_err("pins");
        assert!(error.contains("incompatible feature"), "{error}");
    }
}
