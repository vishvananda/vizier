//! Which learning rate and how many passes, measured rather than assumed.
//!
//! A learning rate is a property of a corpus, not a constant of the program,
//! and this one had been neither swept nor checked. On eighty games of the
//! Shandalar roster the shipped default of 0.05 over six epochs read 0.7044
//! held out against a base of 0.6664 -- the fit was worse than not fitting
//! at all -- while 0.001 over two epochs read 0.6530. About fifty times too
//! large, and nothing would have reported it: a long run would simply have
//! produced a bad model and the data would have taken the blame.
//!
//! The optimum moves with corpus size, so this is a step of the regimen and
//! not a number to write down once.

use std::error::Error;

use vizier_magic::CardPack;

use super::{
    LAMBDA, LINK_RATE, LINK_STEPS, base_logits, corpus, definitions, describe_corpus, label,
    schema, train,
};

/// Fits the same corpus over a grid of learning rates and regularisation
/// strengths, chooses on the validation matchups, and reports the chosen
/// setting's test loss once.
///
/// Passes are not swept: every fit stops on validation. And regularisation
/// is a separate axis now that shrinkage scales with the step; before, the
/// rate and the regularisation were one knob and the sweep could not tell
/// which it was turning.
pub fn run(pack: &CardPack, corpus: &str, options: &[String]) -> Result<(), Box<dyn Error>> {
    let base = options.first().map_or("material", String::as_str);
    let rows = corpus::read(corpus, super::feature_pins())?;
    describe_corpus(&rows);
    // Everything that does not depend on the setting is computed once. The
    // link and the targets are fitted on training rows only, inside
    // `LogisticLink::fit`, so validation and test stay held out.
    let link = label::LogisticLink::fit(&rows, LINK_STEPS, LINK_RATE);
    let targets = label::targets(&rows, link, LAMBDA);
    let schema = schema::Schema::new(definitions(pack));
    let base = base_logits(&[String::new(), base.to_owned()], 1, &rows, true)?.logits;
    println!(
        "\n{:>7}  {:>7}  {:>10}  {:>7}",
        "rate", "penalty", "validation", "slots"
    );
    let mut best: Option<(f32, f32, train::Fitted)> = None;
    for rate in [0.0005_f32, 0.001, 0.002, 0.005, 0.01, 0.05] {
        for scale in [0.25_f32, 1.0, 4.0] {
            let defaults = train::Penalty::default();
            let penalty = train::Penalty {
                identity: defaults.identity * scale,
                characteristic: defaults.characteristic * scale,
            };
            let decay = train::decay_table(&rows, &schema, penalty);
            let fitted = train::Fit {
                rows: &rows,
                targets: &targets,
                decay: &decay,
                base: &base,
                rank: 0.0,
                epochs: MAX_EPOCHS,
                rate,
            }
            .run();
            println!(
                "{rate:>7.4}  {scale:>7.2}  {:>10.4}  {:>7}",
                fitted.validation_loss,
                fitted.model.occupied()
            );
            if best
                .as_ref()
                .is_none_or(|(_, _, chosen)| fitted.validation_loss < chosen.validation_loss)
            {
                best = Some((rate, scale, fitted));
            }
        }
    }
    let Some((rate, scale, fitted)) = best else {
        return Ok(());
    };
    // The one place the test split is read, and only for the setting
    // validation chose.
    println!(
        "\nchosen on validation: rate {rate}, penalty x{scale} ({:.4})",
        fitted.validation_loss
    );
    println!(
        "test {:.4}, gain over the base [{:+.4}, {:+.4}] at 95% over test matchups",
        fitted.loss, fitted.gain_interval.0, fitted.gain_interval.1
    );
    Ok(())
}

/// Passes a sweep's fits may take before stopping on validation.
const MAX_EPOCHS: u64 = 12;
