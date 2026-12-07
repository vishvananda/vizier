//! Fits the material theory's weights to rank a position's decisions the way
//! a deeper search does.
//!
//! Every fit this program made against game results predicted results well
//! and played worse: a leaf value is not asked who wins, it is asked which of
//! the decisions in front of a search is best, and a result-labelled fit also
//! learns whatever the data's player happened to do. Here the label is a
//! deeper search's decision instead. For each kept position a teacher -- the
//! same evaluator, searched much deeper -- chooses a root decision; the
//! student search at the shipped budget backs up a value for every root
//! decision from one leaf, whose term counts a recording evaluator keeps.
//! The fit asks which weights make the teacher's decision's leaf score best,
//! as a softmax over the root decisions, held near the hand-written theory
//! and to its signs. Leaves move as the weights do, so capture and fit
//! alternate (`TDLeaf`).
//!
//! ```text
//! bot_learn rank-capture LIST OUT [WEIGHTS] [teacher-nodes] [teacher-depth] [nodes] [depth]
//! bot_learn rank-fit DATA OUT [WEIGHTS] [lambda] [epochs]
//! ```

use std::cell::RefCell;
use std::collections::HashMap;
use std::error::Error;
use std::fmt::Write as _;

use vizier_magic::bot_search::{
    MATERIAL_SCALE, MaterialEvaluator, MaterialFeatures, MaterialTerm, MaterialWeights,
    SearchEvaluator, SearchScore, minimax,
};
use vizier_magic::{
    CardPack, EvaluationKeyword, EvaluationPermanentKind, SimulationEvaluationObservation,
};

use super::profile;

/// The material evaluator, keeping the term counts of every leaf it scores
/// under the score it gave: a root decision's backed-up value names the leaf
/// it came from.
struct Recording<'a> {
    inner: MaterialEvaluator,
    pack: &'a CardPack,
    seen: RefCell<HashMap<i32, (MaterialFeatures, [i64; EXTRA])>>,
}

impl SearchEvaluator<SimulationEvaluationObservation> for Recording<'_> {
    fn evaluate(
        &self,
        observation: &SimulationEvaluationObservation,
        perspective: vizier_core::PlayerId,
    ) -> SearchScore {
        let score = self.inner.evaluate(observation, perspective);
        self.seen
            .borrow_mut()
            .entry(score.value())
            .or_insert_with(|| {
                (
                    MaterialFeatures::of(self.pack, observation, perspective),
                    candidate_terms(observation, perspective),
                )
            });
        score
    }
}

/// Candidate terms the theory does not price, screened here before any is
/// added to it: how a race between the two boards stands.
const EXTRA: usize = 7;
const EXTRA_LABELS: [&str; EXTRA] = [
    "through-mine",
    "through-theirs",
    "lethal-mine",
    "lethal-theirs",
    "clock-lead",
    "untapped-mine",
    "untapped-theirs",
];
/// Every term a fit weighs: the theory's, then the candidates.
const TERMS: usize = MaterialTerm::COUNT + EXTRA;

/// The race between the two boards at a leaf, from `perspective`: the
/// damage each side's creatures would put through if all that can attack
/// did and the defender blocked the largest it could (a creature nothing can
/// block always connects), whether that is lethal, how many more turns the
/// opponent needs to kill than `perspective` does at those rates (capped at
/// ten), and each side's untapped creatures.
fn candidate_terms(
    observation: &SimulationEvaluationObservation,
    perspective: vizier_core::PlayerId,
) -> [i64; EXTRA] {
    let life = |player| {
        observation
            .view
            .players
            .iter()
            .find(|facts| facts.id == player)
            .map_or(0, |facts| facts.life)
    };
    let Some(opponent) = observation
        .view
        .players
        .iter()
        .map(|facts| facts.id)
        .find(|id| *id != perspective)
    else {
        return [0; EXTRA];
    };
    let creatures = |player| {
        observation
            .permanents
            .iter()
            .filter(move |permanent| permanent.controller == player)
            .filter_map(|permanent| match &permanent.kind {
                EvaluationPermanentKind::Creature(creature) => Some((creature, permanent.tapped)),
                _ => None,
            })
    };
    // A creature stranded tapped neither attacks nor blocks next turn.
    let ready = |(creature, tapped): &(&vizier_magic::EvaluationCreature, bool)| {
        !*tapped || creature.untaps_normally
    };
    let through = |attacker, defender| {
        let mut attackers: Vec<(i64, u32)> = creatures(attacker)
            .filter(ready)
            .filter(|(creature, _)| !creature.keywords.contains(EvaluationKeyword::Defender))
            .map(|(creature, _)| (creature.power.max(0), creature.blockers))
            .collect();
        attackers.sort_by_key(|(power, _)| std::cmp::Reverse(*power));
        let mut blockers = creatures(defender).filter(ready).count();
        let mut damage = 0;
        for (power, able) in attackers {
            if able == 0 {
                damage += power;
            } else if blockers > 0 {
                blockers -= 1;
            } else {
                damage += power;
            }
        }
        damage
    };
    let clock = |damage: i64, life: i64| {
        if life <= 0 {
            0
        } else if damage <= 0 {
            10
        } else {
            ((life + damage - 1) / damage).min(10)
        }
    };
    let (mine, theirs) = (
        through(perspective, opponent),
        through(opponent, perspective),
    );
    let untapped = |player| {
        i64::try_from(creatures(player).filter(|(_, tapped)| !*tapped).count()).unwrap_or(0)
    };
    [
        mine,
        theirs,
        i64::from(life(opponent) > 0 && mine >= life(opponent)),
        i64::from(life(perspective) > 0 && theirs >= life(perspective)),
        clock(theirs, life(perspective)) - clock(mine, life(opponent)),
        untapped(perspective),
        untapped(opponent),
    ]
}

/// The weights a mode reads: the file at `path`, or the theory as written.
///
/// # Errors
/// Reports a file that does not read or parse.
pub fn weights(path: Option<&String>) -> Result<MaterialWeights, Box<dyn Error>> {
    Ok(match path.filter(|path| path.as_str() != "material") {
        Some(path) => MaterialWeights::from_text(&std::fs::read_to_string(path)?)?,
        None => MaterialWeights::DEFAULT,
    })
}

/// The position files a list names: a bare path a line, or an index line
/// whose command ends `profile-position PATH ...`.
fn positions(list: &str) -> Vec<String> {
    list.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() {
                return None;
            }
            match line.split_once("profile-position ") {
                Some((_, rest)) => rest.split_whitespace().next().map(str::to_owned),
                None => Some(line.to_owned()),
            }
        })
        .collect()
}

/// One position's line: the teacher's choice among the student's root
/// decisions, the student's own, and each decision's backed-up score and
/// leaf counts. `None` when the position offers one decision, the teacher
/// chose one the student did not value, or a leaf was not recorded.
fn capture_one(
    pack: &CardPack,
    path: &str,
    weights: MaterialWeights,
    teacher: (u64, u16),
    student: (u64, u16),
) -> Option<String> {
    let engine = profile::load(pack, path).ok()?;
    let actor = engine.semantic_actor();
    let root = || {
        engine
            .omniscient_search_root()
            .with_quick_order()
            .with_decision_horizon()
    };
    let evaluator = MaterialEvaluator::with_weights(pack.clone(), weights);
    let taught = minimax(
        &root(),
        &evaluator,
        actor,
        profile::limits(teacher.0, teacher.1),
    )
    .ok()?;
    let recording = Recording {
        inner: MaterialEvaluator::with_weights(pack.clone(), weights),
        pack,
        seen: RefCell::new(HashMap::new()),
    };
    let searched = minimax(
        &root(),
        &recording,
        actor,
        profile::limits(student.0, student.1),
    )
    .ok()?;
    if searched.root_values.len() < 2 {
        return None;
    }
    let index = |action: &Option<vizier_magic::SimulationDecision>| {
        let action = action.as_ref()?;
        searched
            .root_values
            .iter()
            .position(|(candidate, _)| candidate == action)
    };
    let chosen = index(&taught.action)?;
    let own = index(&searched.action).unwrap_or(usize::MAX);
    let seen = recording.seen.borrow();
    let mut line = format!("{path}\t{chosen}\t{own}\t{}", searched.root_values.len());
    for (_, score) in &searched.root_values {
        let decided = score.is_win() || score.is_loss();
        let (counts, extra) = if decided {
            (MaterialFeatures::ZERO, [0; EXTRA])
        } else {
            *seen.get(&score.value())?
        };
        let join = |values: &[i64]| {
            values
                .iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };
        let _ = write!(
            line,
            "\t{}:{}:{}:{}",
            score.value(),
            u8::from(decided),
            join(counts.values()),
            join(&extra)
        );
    }
    Some(line)
}

/// `rank-capture`: a line per usable position of `list`, written to `out`.
///
/// # Errors
/// Reports a list or weights that do not read, or an output that does not
/// write.
pub fn capture(pack: &CardPack, args: &[String]) -> Result<(), Box<dyn Error>> {
    let list = args.get(1).ok_or("rank-capture needs a position list")?;
    let out = args.get(2).ok_or("rank-capture needs an output path")?;
    let weights = weights(args.get(3))?;
    let number = |index: usize, default: u64| {
        args.get(index)
            .and_then(|value| value.parse().ok())
            .unwrap_or(default)
    };
    let depth = |index: usize, default: u16| {
        u16::try_from(number(index, u64::from(default))).unwrap_or(default)
    };
    let teacher = (number(4, 30_000), depth(5, 6));
    let student = (number(6, 4_000), depth(7, 4));
    let paths = positions(&std::fs::read_to_string(list)?);
    let threads = std::env::var("VIZIER_LEARN_THREADS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(8, usize::from))
        .max(1);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let lines = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(path) = paths.get(index) else {
                        break;
                    };
                    if let Some(line) = capture_one(pack, path, weights, teacher, student) {
                        lines.lock().expect("lines").push((index, line));
                    }
                }
            });
        }
    });
    let mut lines = lines.into_inner().expect("lines");
    lines.sort_by_key(|(index, _)| *index);
    let mut text = String::new();
    for (_, line) in &lines {
        text.push_str(line);
        text.push('\n');
    }
    std::fs::write(out, text)?;
    println!(
        "{} of {} positions captured to {out} (teacher {} nodes depth {}, student {} nodes depth {})",
        lines.len(),
        paths.len(),
        teacher.0,
        teacher.1,
        student.0,
        student.1
    );
    Ok(())
}

/// Points the teacher's leaf must lead the strongest rival's by before a
/// position stops moving the hinge fit, unless `VIZIER_RANK_MARGIN` says.
fn margin() -> f64 {
    std::env::var("VIZIER_RANK_MARGIN")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0.0)
}

/// One captured position.
struct Ranked {
    held_out: bool,
    chosen: usize,
    own: usize,
    counts: Vec<[f64; TERMS]>,
}

fn parse(text: &str) -> Vec<Ranked> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let path = fields.next()?;
            let chosen = fields.next()?.parse().ok()?;
            let own = fields.next()?.parse().ok()?;
            let _count: usize = fields.next()?.parse().ok()?;
            let mut counts = Vec::new();
            for field in fields {
                let mut parts = field.splitn(4, ':');
                let _score = parts.next()?;
                // A decided decision is ranked by the rules, not the weights.
                if parts.next()? == "1" {
                    return None;
                }
                let mut row = [0.0; TERMS];
                let theory = parts.next()?.split(',');
                let extra = parts.next().unwrap_or("").split(',');
                for (slot, value) in row.iter_mut().zip(theory.chain(extra)) {
                    *slot = value.parse().unwrap_or(0.0);
                }
                counts.push(row);
            }
            let mut hash = vizier_core::CanonicalHasher::new(b"vizier-rank-split");
            hash.bytes(path.as_bytes());
            let held_out = hash.finish().0[0].is_multiple_of(5);
            Some(Ranked {
                held_out,
                chosen,
                own,
                counts,
            })
        })
        .collect()
}

/// Points a leaf scores under `weights`.
fn score(weights: &[f64; TERMS], counts: &[f64; TERMS]) -> f64 {
    weights
        .iter()
        .zip(counts)
        .map(|(weight, count)| weight * count)
        .sum()
}

/// How often the teacher's decision's leaf scores best, a tie of `k` counting
/// `1/k`, and the mean softmax loss at `temperature` points, over `rows`.
fn measure(rows: &[&Ranked], weights: &[f64; TERMS], temperature: f64) -> (f64, f64) {
    let mut agree = 0.0;
    let mut loss = 0.0;
    for row in rows {
        let scores: Vec<f64> = row
            .counts
            .iter()
            .map(|counts| score(weights, counts))
            .collect();
        let top = scores.iter().copied().fold(f64::MIN, f64::max);
        // Decisions that back up one value tie, and a search breaks the tie by
        // rules of its own: the teacher's earns its share of the tie.
        if scores[row.chosen] >= top - 1e-6 {
            let tied = scores.iter().filter(|score| **score >= top - 1e-6).count();
            #[expect(clippy::cast_precision_loss, reason = "a handful of decisions")]
            let share = 1.0 / tied as f64;
            agree += share;
        }
        let total: f64 = scores
            .iter()
            .map(|score| ((score - top) / temperature).exp())
            .sum();
        loss -= (scores[row.chosen] - top) / temperature - total.ln();
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "row counts are far below the f64 integer limit"
    )]
    let count = rows.len().max(1) as f64;
    (agree / count, loss / count)
}

/// `rank-fit`: weights near `WEIGHTS` (the theory by default) whose leaves
/// rank the teacher's decision first, written to `out`.
///
/// # Errors
/// Reports data or weights that do not read, or an output that does not
/// write.
pub fn fit(args: &[String]) -> Result<(), Box<dyn Error>> {
    let data = args.get(1).ok_or("rank-fit needs captured data")?;
    let out = args.get(2).ok_or("rank-fit needs an output path")?;
    let prior_weights = weights(args.get(3))?;
    let lambda: f64 = args
        .get(4)
        .and_then(|value| value.parse().ok())
        .unwrap_or(0.01);
    let epochs: u64 = args
        .get(5)
        .and_then(|value| value.parse().ok())
        .unwrap_or(2_000);
    // `VIZIER_RANK_LOSS=softmax` fits every decision's share; the default
    // hinge fits only where a rival leaf outscores the teacher's.
    let hinge = std::env::var("VIZIER_RANK_LOSS").as_deref() != Ok("softmax");
    let rows = parse(&std::fs::read_to_string(data)?);
    let training: Vec<&Ranked> = rows.iter().filter(|row| !row.held_out).collect();
    let held_out: Vec<&Ranked> = rows.iter().filter(|row| row.held_out).collect();
    let mut prior = [0.0; TERMS];
    for term in MaterialTerm::ALL {
        prior[term.index()] = prior_weights.points(term);
    }
    // The softmax's temperature: a lead of this many points is one logit.
    let temperature =
        f64::from(i32::try_from(vizier_magic::bot_search::PROBABILITY_UNITS).unwrap_or(2_500))
            / 2.0;
    // A candidate starts at nothing, so it moves at a creature point's pace.
    let scale: Vec<f64> = prior
        .iter()
        .enumerate()
        .map(|(term, weight)| {
            if term < MaterialTerm::COUNT {
                weight.abs().max(1.0)
            } else {
                30.0
            }
        })
        .collect();
    // `VIZIER_RANK_ONLY_NEW` holds the theory still and fits the candidates.
    let only_new = std::env::var_os("VIZIER_RANK_ONLY_NEW").is_some();
    let mut weights = prior;
    // Adam over the weights, each step projected back onto the theory's signs.
    let (mut first, mut second) = ([0.0; TERMS], [0.0; TERMS]);
    let rate = 0.02;
    let margin = margin();
    // The rate decays to nothing, so the weights settle rather than circle;
    // the iterate kept is the one that agrees most on the training rows.
    let mut best = (measure(&training, &weights, temperature).0, weights);
    for step in 1..=epochs {
        #[expect(clippy::cast_precision_loss, reason = "step counts are small")]
        let decay = 1.0 - (step - 1) as f64 / epochs as f64;
        let mut gradient = [0.0; TERMS];
        for row in &training {
            let scores: Vec<f64> = row
                .counts
                .iter()
                .map(|counts| score(&weights, counts))
                .collect();
            if hinge {
                // Only the strongest rival whose leaf differs from the
                // teacher's, and only when it is within the margin: a
                // position already ranked right does not move the weights.
                let chosen = &row.counts[row.chosen];
                let rival = scores
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| {
                        row.counts[*index]
                            .iter()
                            .zip(chosen)
                            .any(|(left, right)| (left - right).abs() > f64::EPSILON)
                    })
                    .max_by(|left, right| left.1.total_cmp(right.1));
                if let Some((rival, best)) = rival
                    && best + margin > scores[row.chosen]
                {
                    for ((slot, ahead), behind) in
                        gradient.iter_mut().zip(&row.counts[rival]).zip(chosen)
                    {
                        *slot += (ahead - behind) / temperature;
                    }
                }
                continue;
            }
            let top = scores.iter().copied().fold(f64::MIN, f64::max);
            let exps: Vec<f64> = scores
                .iter()
                .map(|score| ((score - top) / temperature).exp())
                .collect();
            let total: f64 = exps.iter().sum();
            for (index, counts) in row.counts.iter().enumerate() {
                let share = exps[index] / total - f64::from(u8::from(index == row.chosen));
                for (slot, count) in gradient.iter_mut().zip(counts) {
                    *slot += share * count / temperature;
                }
            }
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "row counts are far below the f64 integer limit"
        )]
        let count = training.len().max(1) as f64;
        #[expect(clippy::cast_precision_loss, reason = "step counts are small")]
        let moment = step as f64;
        for term in usize::from(only_new) * MaterialTerm::COUNT..TERMS {
            // Gradients in units of each weight's own size, so a life point
            // and an indestructible creature move alike.
            let grad = (gradient[term] / count) * scale[term]
                + 2.0 * lambda * (weights[term] - prior[term]) / scale[term];
            first[term] = 0.9 * first[term] + 0.1 * grad;
            second[term] = 0.999 * second[term] + 0.001 * grad * grad;
            let corrected = first[term] / (1.0 - 0.9_f64.powf(moment));
            let spread = (second[term] / (1.0 - 0.999_f64.powf(moment))).sqrt() + 1e-9;
            weights[term] -= rate * decay * scale[term] * corrected / spread;
            if prior[term] * weights[term] < 0.0 {
                weights[term] = 0.0;
            }
        }
        if step % 25 == 0 {
            let agrees = measure(&training, &weights, temperature).0;
            if agrees > best.0 {
                best = (agrees, weights);
            }
        }
    }
    let weights = best.1;
    let report = |label: &str, weights: &[f64; TERMS]| {
        let (train_agree, train_loss) = measure(&training, weights, temperature);
        let (held_agree, held_loss) = measure(&held_out, weights, temperature);
        println!(
            "  {label:<8} training agrees {train_agree:.3} loss {train_loss:.4}   held out agrees {held_agree:.3} loss {held_loss:.4}"
        );
    };
    #[expect(clippy::cast_precision_loss, reason = "row counts are small")]
    let student_agrees = held_out.iter().filter(|row| row.own == row.chosen).count() as f64
        / held_out.len().max(1) as f64;
    println!(
        "{} positions ({} training, {} held out); the student search itself agrees {student_agrees:.3} held out",
        rows.len(),
        training.len(),
        held_out.len()
    );
    report("theory", &prior);
    report("fitted", &weights);
    let mut changes: Vec<(f64, MaterialTerm)> = MaterialTerm::ALL
        .into_iter()
        .map(|term| {
            (
                (weights[term.index()] - prior[term.index()]) / scale[term.index()],
                term,
            )
        })
        .collect();
    changes.sort_by(|left, right| right.0.abs().total_cmp(&left.0.abs()));
    println!("largest relative changes:");
    for (change, term) in changes.iter().take(12) {
        println!(
            "  {:<24} {:>9.1} -> {:>9.1}  ({:+.0}%)",
            term.label(),
            prior[term.index()],
            weights[term.index()],
            change * 100.0
        );
    }
    println!("candidate terms:");
    for (index, label) in EXTRA_LABELS.iter().enumerate() {
        println!(
            "  {label:<24} {:>9.1}",
            weights[MaterialTerm::COUNT + index]
        );
    }
    let mut fitted = MaterialWeights::DEFAULT;
    for term in MaterialTerm::ALL {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "fitted weights and the fixed-point scale are small"
        )]
        let fixed = (weights[term.index()] * MATERIAL_SCALE as f64).round() as i64;
        fitted.set_fixed(term, fixed);
    }
    std::fs::write(out, fitted.to_text())?;
    println!("weights written to {out}");
    Ok(())
}
