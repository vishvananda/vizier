//! The hand-written theory's own reading of each captured row, as the logit
//! a residual fit corrects.

use std::error::Error;

use super::{LINK_RATE, LINK_STEPS, corpus, label, material, side, train};

/// The theory's own logit for every row, or nothing when the fit is from
/// scratch.
///
/// Named on the command line as `material` or as a fitted material weight
/// file, because the floor a correction stands on is a choice: the asserted
/// constants are the strong one today, and a refitted theory is the one the
/// composition work will want.
pub fn base_logits(
    args: &[String],
    at: usize,
    rows: &[corpus::Row],
    report: bool,
) -> Result<Base, Box<dyn Error>> {
    let Some(spec) = args.get(at) else {
        return Ok(Base::default());
    };
    let side::Side::Material { weights, name } = side::Side::parse(spec)? else {
        return Err(format!("{spec}: a base has to be the theory, not a learned model").into());
    };
    // Two things the first residual got wrong, and both showed up as a base
    // that read worse than a constant predictor.
    //
    // The link is fitted here, on the theory's own static score, rather than
    // borrowed from the one the targets use. That one is fitted on the
    // search's backed-up value, and a backed-up value and a static value are
    // both scores without being the same distribution.
    //
    // And there is no orientation flip. A row's counts are read from its
    // viewer and its label is that viewer's result, so the theory's score
    // and the label already agree on every row. It is the *search's* value
    // that speaks for whoever was deciding, which is why that link is fitted
    // only on the rows where viewer and actor coincide. Negating this one
    // reversed the base on half the corpus.
    let scores: Vec<i32> = rows
        .iter()
        .map(|row| material::row_value(row, &weights))
        .collect();
    let samples: Vec<(i32, f32)> = scores
        .iter()
        .zip(rows)
        .filter(|(_, row)| train::in_training(row))
        .filter_map(|(score, row)| Some((*score, row.label()?)))
        .collect();
    let link = label::LogisticLink::fit_scores(&samples, LINK_STEPS, LINK_RATE);
    let units = link.units_per_logit();
    let logits: Vec<f32> = scores.iter().map(|score| link.logit(*score)).collect();
    if report {
        println!(
            "base: {name}, link scale {:.4} offset {:+.4} fitted on the theory's own score; \
             one correction logit is {units} score units",
            link.scale, link.offset
        );
        println!(
            "  the base alone scores {:.4} on validation and {:.4} on test; a correction \
             has to beat it before an arena is worth spending on it",
            split_loss(rows, &logits, train::Split::Validation),
            held_out_loss(rows, &logits)
        );
    }
    Ok(Base {
        logits,
        scale: Some((spec.clone(), units)),
    })
}

/// A base's logits, and the scale a correction fitted against them has to be
/// played at.
#[derive(Default)]
pub struct Base {
    pub logits: Vec<f32>,
    /// The base as named on the command line, and how many of its score units
    /// one logit of correction is worth. `None` for a fit from scratch.
    pub scale: Option<(String, i64)>,
}

/// Writes a correction's scale beside its weights, so playing it needs no
/// number typed by hand.
///
/// The scale was typed: `material+OUT@2342`, printed by `train` and copied
/// into `arena`. It moved from 636 to 2342 between two corpora, so a copied
/// number is one refit away from silently wrong, and a wrong scale is not a
/// subtle mis-weighting -- at the linear model's own units the first residual
/// outweighed its base twenty-nine to one.
///
/// # Errors
/// Reports a file that cannot be written.
pub fn write_scale(out: &str, base: &str, units: i64) -> std::io::Result<()> {
    std::fs::write(format!("{out}.base"), format!("{base} {units}\n"))
}

/// What can be wrong with a correction's scale record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScaleError {
    /// No record beside the weights, or one that cannot be read.
    Missing { path: String, reason: String },
    /// A record that is not `BASE UNITS`.
    Malformed { path: String },
    /// A record for a different base from the one being named.
    OtherBase {
        correction: String,
        recorded: String,
        named: String,
    },
}

impl std::fmt::Display for ScaleError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing { path, reason } => write!(
                formatter,
                "{path}: {reason}; name the scale as BASE+CORRECTION@UNITS"
            ),
            Self::Malformed { path } => write!(formatter, "{path}: not a scale record"),
            Self::OtherBase {
                correction,
                recorded,
                named,
            } => write!(
                formatter,
                "{correction} was fitted against {recorded}, not {named}; its scale does not apply"
            ),
        }
    }
}

impl std::error::Error for ScaleError {}

/// Reads the scale `write_scale` recorded for a correction, checking it was
/// fitted against the base now being named.
///
/// # Errors
/// Reports a missing or unreadable record, or one for a different base.
pub fn read_scale(correction: &str, base: &str) -> Result<i64, ScaleError> {
    let path = format!("{correction}.base");
    let text = std::fs::read_to_string(&path).map_err(|error| ScaleError::Missing {
        path: path.clone(),
        reason: error.to_string(),
    })?;
    let mut fields = text.split_whitespace();
    let (Some(recorded), Some(units)) = (fields.next(), fields.next()) else {
        return Err(ScaleError::Malformed { path });
    };
    if recorded != base {
        return Err(ScaleError::OtherBase {
            correction: correction.to_owned(),
            recorded: recorded.to_owned(),
            named: base.to_owned(),
        });
    }
    units.parse().map_err(|_| ScaleError::Malformed { path })
}

/// The held-out log loss of the base on its own.
///
/// A necessary condition and not a gate. Four offline measurements have been
/// satisfied by models that played worse, so a better number here proves
/// nothing; but a correction that cannot beat the thing it corrects on
/// held-out matchups is not going to beat it over a board, and rejecting
/// those costs minutes where an arena costs two hours.
fn held_out_loss(rows: &[corpus::Row], logits: &[f32]) -> f32 {
    split_loss(rows, logits, train::Split::Test)
}

/// The base's log loss on one split, so a validation number can be read
/// against the base's own validation number rather than its test one.
fn split_loss(rows: &[corpus::Row], logits: &[f32], split: train::Split) -> f32 {
    let mut total = 0.0_f32;
    let mut count = 0_u32;
    for (row, logit) in rows.iter().zip(logits) {
        if train::Split::of(row) != split {
            continue;
        }
        let Some(label) = row.label() else {
            continue;
        };
        let probability = 1.0 / (1.0 + (-logit).exp());
        let clamped = probability.clamp(1e-6, 1.0 - 1e-6);
        total -= label.mul_add(clamped.ln(), (1.0 - label) * (1.0 - clamped).ln());
        count += 1;
    }
    if count == 0 {
        return f32::NAN;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "row counts are far below the f32 integer limit"
    )]
    let denominator = count as f32;
    total / denominator
}
