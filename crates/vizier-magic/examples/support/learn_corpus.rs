//! The self-play corpus: one record per captured position, carrying both the
//! result of the game it came from and the value the search backed up at it.
//!
//! A position is captured from both seats, each with its own label, so the
//! corpus is symmetric and a model fitted on it plays either seat.
//!
//! The game result alone is not enough to fit a leaf value, and the first run
//! measured what happens when it is all there is: every position in a game
//! carries that game's single label, so nothing separates a good position
//! from a bad one *within* a game, and the only signal that separates labels
//! across games is which decks were playing. The fit learned the decks. Each
//! row therefore also carries the search's own backed-up root value, which
//! differs from one decision to the next and is what
//! [`super::label`] blends into a per-position target.
//!
//! A value from a search that completed no root candidate is absent, not
//! zero. Recording it as zero would teach the model that an interrupted
//! search means an even position.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::ops::Range;

use vizier_core::Hash256;
use vizier_magic::bot_search::{FeatureArtifactPins, MaterialTerm};

use super::game::{CandidatePair, Outcome, RootValue, Sample};

const MAGIC: &[u8; 8] = b"VZLC-06\n";

/// Bytes of fixed-width fields before a row's features and slots.
const ROW_HEAD: usize = 48;

/// How a game ended, from one row's viewer's point of view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowResult {
    Lost,
    Won,
    /// The rules ended the game with no winner, or the turn cap did.
    Even,
    /// The game was cut off by the clock or the decision budget before it
    /// ended, so there is no result to label it with.
    ///
    /// Such games used to be dropped whole, as a measurement that failed. But
    /// their rows carry the search's own values, and a target is mostly those
    /// values anyway, so dropping them threw away the machine time that
    /// produced them: 14% of a real capture and two thirds of a short-clock
    /// one. Their chains now end on the last search value instead of on a
    /// result, and anything scored against outcomes skips them.
    Unknown,
}

impl RowResult {
    const fn code(self) -> u8 {
        match self {
            Self::Lost => 0,
            Self::Won => 1,
            Self::Even => 2,
            Self::Unknown => 3,
        }
    }

    const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Lost),
            1 => Some(Self::Won),
            2 => Some(Self::Even),
            3 => Some(Self::Unknown),
            _ => None,
        }
    }

    /// The label a logistic fit consumes, or `None` for a game that never
    /// ended. An `Option` so that every consumer of an outcome has to say
    /// what it does without one; a sentinel would have been read as a draw.
    pub const fn label(self) -> Option<f32> {
        match self {
            Self::Lost => Some(0.0),
            Self::Won => Some(1.0),
            Self::Even => Some(0.5),
            Self::Unknown => None,
        }
    }
}

/// One training row.
#[derive(Debug)]
pub struct Row {
    /// The game it came from, so a split never puts one game on both sides.
    pub game: u32,
    /// The deck pairing it came from. Splitting by game alone is not enough:
    /// with few games a matchup nearly determines its winner, so a model can
    /// answer a held-out game by recognizing the decks. Holding whole
    /// matchups out asks the question that matters.
    pub matchup: u16,
    /// The turn it was captured on, for weighting or filtering.
    pub turn: u16,
    /// Which decision of the game it was captured before. Rows of one game
    /// and one viewer in this order are the chain a temporal-difference
    /// target walks back along.
    pub decision: u32,
    /// Whose observation this is.
    pub viewer: u32,
    /// Who was about to decide. The search's value is from this seat's point
    /// of view, and the other seat's target is its complement.
    pub actor: u32,
    pub result: RowResult,
    /// The value the search backed up at this position, in
    /// [`vizier_magic::bot_search::SearchScore`] units from `actor`'s point of
    /// view, with the depth it completed. Absent where the search completed
    /// nothing, and for a decision taken without searching.
    pub root: Option<RootValue>,
    /// The hand-written theory's counts, for fitting its constants.
    pub features: Vec<i32>,
    pub slots: Vec<u32>,
    /// The two candidates the search ranked furthest apart at this decision,
    /// as the encoder sees the positions they reach. This is the pair a leaf
    /// value exists to order, and scoring a model by how often it agrees is
    /// the only offline measurement that asks what a leaf value is for.
    pub pair: Option<CandidatePair>,
}

impl Row {
    /// One if the viewer went on to win, a half for a game with no winner.
    pub const fn label(&self) -> Option<f32> {
        self.result.label()
    }
}

/// Streams rows to a sink as a game finishes, so a long capture keeps
/// nothing. A capture writes to a file; the codec test writes to memory.
pub struct Writer<W: Write> {
    out: W,
    samples: u64,
}

impl Writer<BufWriter<File>> {
    /// Creates a corpus file.
    ///
    /// # Errors
    /// Propagates the file error.
    pub fn create(path: &str, pins: FeatureArtifactPins) -> std::io::Result<Self> {
        Self::to(BufWriter::new(File::create(path)?), pins)
    }
}

impl<W: Write> Writer<W> {
    /// Starts a corpus on any sink, writing its header: the format and the
    /// width of a row's feature vector and the feature/pack/format/pool pins.
    /// A trainer refuses rows from another context before reading any row.
    ///
    /// # Errors
    /// Propagates the sink's error.
    pub fn to(mut out: W, pins: FeatureArtifactPins) -> std::io::Result<Self> {
        out.write_all(MAGIC)?;
        let terms = u32::try_from(MaterialTerm::COUNT).unwrap_or(u32::MAX);
        out.write_all(&terms.to_le_bytes())?;
        out.write_all(&pins.schema.to_le_bytes())?;
        out.write_all(&pins.cardpack.0)?;
        out.write_all(&pins.format.0)?;
        out.write_all(&pins.pool.0)?;
        Ok(Self { out, samples: 0 })
    }

    #[must_use]
    pub const fn samples(&self) -> u64 {
        self.samples
    }

    /// Writes one finished game's samples, labelled by its result, and
    /// flushes. A capture runs for hours, so the file is left at a game
    /// boundary after every game rather than at whatever the buffer held:
    /// a run that is stopped partway is then still a corpus.
    ///
    /// # Errors
    /// Propagates the sink's error.
    pub fn write_game(
        &mut self,
        game: u64,
        matchup: u64,
        outcome: Outcome,
        samples: &[Sample],
    ) -> std::io::Result<()> {
        self.samples += write_game_into(&mut self.out, game, matchup, outcome, samples)?;
        self.out.flush()
    }

    /// Flushes the sink.
    ///
    /// # Errors
    /// Propagates the sink's error.
    pub fn finish(&mut self) -> std::io::Result<()> {
        self.out.flush()
    }
}

/// Writes one game's samples and reports how many rows it wrote. A game the
/// clock or the decision budget cut off is written with an unknown result:
/// its rows still carry the search's values, which is most of what a target
/// is made of.
fn write_game_into<W: Write>(
    out: &mut W,
    game: u64,
    matchup: u64,
    outcome: Outcome,
    samples: &[Sample],
) -> std::io::Result<u64> {
    let decided = match outcome {
        Outcome::Win(winner) => Some(Some(winner)),
        Outcome::Draw | Outcome::Standoff => Some(None),
        Outcome::Unfinished => None,
    };
    let game = u32::try_from(game).unwrap_or(u32::MAX);
    let matchup = u16::try_from(matchup).unwrap_or(u16::MAX);
    let mut written = 0_u64;
    for sample in samples {
        let result = match decided {
            None => RowResult::Unknown,
            Some(None) => RowResult::Even,
            Some(Some(winner)) if sample.viewer == winner => RowResult::Won,
            Some(Some(_)) => RowResult::Lost,
        };
        write_row(out, game, matchup, result, sample)?;
        written += 1;
    }
    Ok(written)
}

fn write_row<W: Write>(
    out: &mut W,
    game: u32,
    matchup: u16,
    result: RowResult,
    sample: &Sample,
) -> std::io::Result<()> {
    let (present, score, depth) = sample.root.map_or((0_u8, 0_i32, 0_u16), |root| {
        (1, root.score, root.completed_depth)
    });
    out.write_all(&game.to_le_bytes())?;
    out.write_all(&matchup.to_le_bytes())?;
    out.write_all(&u16::try_from(sample.turn).unwrap_or(u16::MAX).to_le_bytes())?;
    out.write_all(
        &u32::try_from(sample.decision)
            .unwrap_or(u32::MAX)
            .to_le_bytes(),
    )?;
    out.write_all(&sample.viewer.0.to_le_bytes())?;
    out.write_all(&sample.actor.0.to_le_bytes())?;
    out.write_all(&[result.code(), present])?;
    out.write_all(&depth.to_le_bytes())?;
    out.write_all(&score.to_le_bytes())?;
    let count = u32::try_from(sample.slots.len()).unwrap_or(u32::MAX);
    out.write_all(&count.to_le_bytes())?;
    // The candidates follow the row's own slots, each as a count, a value
    // and then its slots, so a reader that knows how many there are can walk
    // a record without parsing it.
    let candidates = sample
        .pair
        .as_ref()
        .map_or(0, |pair| u32::try_from(pair.entries.len()).unwrap_or(0));
    out.write_all(&candidates.to_le_bytes())?;
    out.write_all(&0_u32.to_le_bytes())?;
    out.write_all(&0_i32.to_le_bytes())?;
    out.write_all(&0_i32.to_le_bytes())?;
    for value in sample.features.values() {
        let narrowed =
            i32::try_from(*value).unwrap_or(if *value < 0 { i32::MIN } else { i32::MAX });
        out.write_all(&narrowed.to_le_bytes())?;
    }
    for slot in &sample.slots {
        out.write_all(&slot.to_le_bytes())?;
    }
    if let Some(pair) = &sample.pair {
        for (slots, value) in &pair.entries {
            out.write_all(&u32::try_from(slots.len()).unwrap_or(0).to_le_bytes())?;
            out.write_all(&value.to_le_bytes())?;
            for slot in slots {
                out.write_all(&slot.to_le_bytes())?;
            }
        }
    }
    Ok(())
}

/// Reads a whole corpus into memory. A million rows of a hundred slots is
/// about four hundred megabytes, which is within a development machine and
/// is the point at which streaming would be worth writing.
///
/// # Errors
/// Reports a bad header, a corpus fitted for another theory, or a truncated
/// record.
pub(crate) fn read(path: &str, expected: FeatureArtifactPins) -> Result<Vec<Row>, String> {
    let file = File::open(path).map_err(|error| format!("{path}: {error}"))?;
    read_from(&mut BufReader::new(file), path, expected)
}

/// As [`read`], from any reader, which is what the codec test uses.
///
/// # Errors
/// As [`read`].
pub(crate) fn read_from<R: Read>(
    reader: &mut R,
    path: &str,
    expected: FeatureArtifactPins,
) -> Result<Vec<Row>, String> {
    let mut magic = [0_u8; 8];
    reader
        .read_exact(&mut magic)
        .map_err(|error| format!("{path}: {error}"))?;
    if &magic != MAGIC {
        return Err(format!("{path}: not a corpus file"));
    }
    let mut count = [0_u8; 4];
    reader
        .read_exact(&mut count)
        .map_err(|error| format!("{path}: {error}"))?;
    let terms = usize::try_from(u32::from_le_bytes(count)).unwrap_or(usize::MAX);
    if terms != MaterialTerm::COUNT {
        return Err(format!(
            "{path}: corpus holds {terms} theory terms, this build has {}",
            MaterialTerm::COUNT
        ));
    }
    let found = read_pins(reader, path)?;
    if found != expected {
        return Err(format!(
            "{path}: incompatible feature, cardpack, format or pool pins"
        ));
    }
    let mut rows = Vec::new();
    loop {
        let mut head = [0_u8; ROW_HEAD];
        match reader.read_exact(&mut head) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(error) => return Err(format!("{path}: {error}")),
        }
        rows.push(read_row(reader, path, &head, terms)?);
    }
    Ok(rows)
}

fn read_pins<R: Read>(reader: &mut R, path: &str) -> Result<FeatureArtifactPins, String> {
    let mut bytes = [0_u8; 100];
    reader
        .read_exact(&mut bytes)
        .map_err(|error| format!("{path}: truncated context: {error}"))?;
    let hash = |start| {
        let mut value = [0; 32];
        value.copy_from_slice(&bytes[start..start + 32]);
        Hash256(value)
    };
    Ok(FeatureArtifactPins {
        schema: u32::from_le_bytes(bytes[0..4].try_into().expect("four bytes")),
        cardpack: hash(4),
        format: hash(36),
        pool: hash(68),
    })
}

fn read_row<R: Read>(
    reader: &mut R,
    path: &str,
    head: &[u8; ROW_HEAD],
    terms: usize,
) -> Result<Row, String> {
    let word = |range: Range<usize>| -> u32 {
        let mut bytes = [0_u8; 4];
        bytes.copy_from_slice(&head[range]);
        u32::from_le_bytes(bytes)
    };
    let half = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]);
    let result =
        RowResult::from_code(head[20]).ok_or_else(|| format!("{path}: unknown row result"))?;
    #[expect(
        clippy::cast_possible_wrap,
        reason = "the score was written as the two's-complement bytes of an i32"
    )]
    let score = word(24..28) as i32;
    let root = (head[21] == 1).then(|| RootValue {
        score,
        completed_depth: half(22),
    });
    let slots = usize::try_from(word(28..32)).map_err(|_| format!("{path}: slot count"))?;
    let candidates =
        usize::try_from(word(32..36)).map_err(|_| format!("{path}: candidate count"))?;
    let features = read_words(reader, path, terms)?
        .into_iter()
        .map(|value| {
            #[expect(
                clippy::cast_possible_wrap,
                reason = "features were written as the two's-complement bytes of an i32"
            )]
            let signed = value as i32;
            signed
        })
        .collect();
    Ok(Row {
        game: word(0..4),
        matchup: half(4),
        turn: half(6),
        decision: word(8..12),
        viewer: word(12..16),
        actor: word(16..20),
        result,
        root,
        features,
        slots: read_words(reader, path, slots)?,
        pair: (candidates > 0)
            .then(|| {
                let mut entries = Vec::with_capacity(candidates);
                for _ in 0..candidates {
                    let head = read_words(reader, path, 2)?;
                    let count = usize::try_from(head[0])
                        .map_err(|_| format!("{path}: candidate slot count"))?;
                    #[expect(
                        clippy::cast_possible_wrap,
                        reason = "the value was written as the two's-complement bytes of an i32"
                    )]
                    let value = head[1] as i32;
                    entries.push((read_words(reader, path, count)?, value));
                }
                Ok::<_, String>(CandidatePair { entries })
            })
            .transpose()?,
    })
}

fn read_words<R: Read>(reader: &mut R, path: &str, count: usize) -> Result<Vec<u32>, String> {
    let mut bytes = vec![0_u8; count * 4];
    reader
        .read_exact(&mut bytes)
        .map_err(|error| format!("{path}: truncated record: {error}"))?;
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| u32::from_le_bytes(*chunk))
        .collect())
}

#[cfg(test)]
#[path = "learn_corpus_tests.rs"]
mod learn_corpus_tests;
