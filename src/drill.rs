use std::collections::HashSet;

use harper_core::spell::FstDictionary;

use crate::Side;
use crate::colour::{BLUE, Colour, ORANGE, RED};
use crate::compare::is_meaningful_word;
use crate::job::{AnalysisResult, ComparisonJob};
use crate::types::FamilyTree;

/// Default number of top evenly-split `common` collocation candidates to drill per hop.
///
/// Planned future CLI parameters for drilling:
/// - `--drill=<N>` / `--drill-limit=<N>`: Number of candidates to drill per hop (default: 10)
/// - `--drill-depth=<D>`: Maximum recursive drill depth (default: 1)
/// - `--drill-side=<before|after|both>`: Restrict drilling to pre- or post-context (default: both)
/// - `--drill-min-share=<F>`: Relative frequency floor vs. top common word (default: 0.01)
/// - `--drill-format=<full|compact>`: Control verbosity of drilled sub-job output
pub const DEFAULT_DRILL_LIMIT: usize = 10;
const MIN_RELATIVE_VOLUME: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrillMode {
    Normal,
    Rare,
}

#[derive(Debug, Clone)]
pub struct DrillCandidate {
    pub side: Side,
    pub word: String,
    pub freq_a: f64,
    pub freq_b: f64,
    pub evenness: f64,
}

impl DrillCandidate {
    pub fn split_summary(&self) -> String {
        let total = self.freq_a + self.freq_b;
        if total <= 0.0 {
            return "0% / 0%".to_string();
        }
        let pct_a = (self.freq_a / total) * 100.0;
        let pct_b = (self.freq_b / total) * 100.0;
        format!("{pct_a:.0}% / {pct_b:.0}%")
    }
}

#[derive(Debug, Clone)]
pub struct SkippedCandidate {
    pub candidate: DrillCandidate,
    pub reason: &'static str,
}

#[derive(Debug, Default)]
pub struct DrillPlan {
    pub selected: Vec<DrillCandidate>,
    pub skipped: Vec<SkippedCandidate>,
}

/// Normalized binary Shannon entropy in [0.0, 1.0]:
/// 1.0 = exact 50/50 split, 0.0 = 100/0 lopsided split.
pub fn binary_evenness(freq_a: f64, freq_b: f64) -> f64 {
    let total = freq_a + freq_b;
    if total <= 0.0 || freq_a <= 0.0 || freq_b <= 0.0 {
        return 0.0;
    }
    let p = freq_a / total;
    let q = freq_b / total;
    (-(p * p.ln() + q * q.ln())) / std::f64::consts::LN_2
}

/// Partitions and ranks shared (`common`) context words across both sides (`Before` and `After`)
/// into `selected` trails to drill and `skipped` trails for the post-drill summary.
pub fn plan_drill(
    tree: &FamilyTree,
    dict: &FstDictionary,
    mode: DrillMode,
    limit: usize,
) -> DrillPlan {
    if tree.len() != 2 {
        return DrillPlan::default();
    }

    let mut keys: Vec<Option<String>> = tree.keys().cloned().collect();
    keys.sort();
    let (key_a, key_b) = (&keys[0], &keys[1]);
    let fam_a = tree.get(key_a).unwrap();
    let fam_b = tree.get(key_b).unwrap();

    let mut raw_candidates = Vec::new();
    for side in [Side::Before, Side::After] {
        let counts_a = fam_a.word_counts_for_side(side, dict);
        let counts_b = fam_b.word_counts_for_side(side, dict);

        for (word, &freq_a) in &counts_a {
            if let Some(&freq_b) = counts_b.get(word)
                && is_meaningful_word(word)
                && freq_a > 0.0
                && freq_b > 0.0
            {
                raw_candidates.push(DrillCandidate {
                    side,
                    word: word.clone(),
                    freq_a,
                    freq_b,
                    evenness: binary_evenness(freq_a, freq_b),
                });
            }
        }
    }

    let max_total = raw_candidates
        .iter()
        .map(|c| c.freq_a + c.freq_b)
        .fold(0.0_f64, f64::max);
    let min_total = max_total * MIN_RELATIVE_VOLUME;

    let sort_by_evenness = |a: &DrillCandidate, b: &DrillCandidate| {
        b.evenness
            .total_cmp(&a.evenness)
            .then_with(|| (b.freq_a + b.freq_b).total_cmp(&(a.freq_a + a.freq_b)))
            .then_with(|| a.word.cmp(&b.word))
    };

    let mut eligible = Vec::new();
    let mut skipped = Vec::new();

    for cand in raw_candidates {
        let is_above_floor = (cand.freq_a + cand.freq_b) >= min_total;
        match (mode, is_above_floor) {
            (DrillMode::Normal, true) | (DrillMode::Rare, false) => eligible.push(cand),
            (DrillMode::Normal, false) => skipped.push(SkippedCandidate {
                candidate: cand,
                reason: "<cutoff",
            }),
            (DrillMode::Rare, true) => skipped.push(SkippedCandidate {
                candidate: cand,
                reason: ">cutoff",
            }),
        }
    }

    eligible.sort_by(sort_by_evenness);
    if eligible.len() > limit {
        for extra in eligible.drain(limit..) {
            skipped.push(SkippedCandidate {
                candidate: extra,
                reason: ">top 10",
            });
        }
    }
    skipped.sort_by(|a, b| sort_by_evenness(&a.candidate, &b.candidate));

    DrillPlan {
        selected: eligible,
        skipped,
    }
}

/// Expands every alternative (and optional family label) in `seed_job` by prepending or
/// appending `affix`.
pub fn expand_job_with_affix(
    seed_job: &ComparisonJob,
    side: Side,
    affix: &str,
    label: String,
    debug: bool,
) -> (ComparisonJob, Vec<String>) {
    let mut child = ComparisonJob {
        label: Some(label),
        alternatives: Vec::new(),
        has_families: seed_job.has_families,
    };

    let mut signature = Vec::new();
    for alt in &seed_job.alternatives {
        let expanded_phrase = match side {
            Side::Before => format!("{affix} {}", alt.raw),
            Side::After => format!("{} {affix}", alt.raw),
        };
        let expanded_fam = alt.fam.as_ref().map(|f| match side {
            Side::Before => format!("{affix} {f}"),
            Side::After => format!("{f} {affix}"),
        });
        signature.push(expanded_phrase.clone());
        child.add_alternative(&expanded_phrase, expanded_fam, debug);
    }
    child.normalize_families();
    (child, signature)
}

/// Builds 1-hop child `ComparisonJob`s from the selected drill candidates.
pub fn build_drill_jobs(
    seed_job: &ComparisonJob,
    candidates: &[DrillCandidate],
    debug: bool,
) -> Vec<ComparisonJob> {
    let mut jobs = Vec::new();
    let mut seen_phrases: HashSet<Vec<String>> = HashSet::new();

    for (idx, cand) in candidates.iter().enumerate() {
        let side_label = match cand.side {
            Side::Before => "Before",
            Side::After => "After",
        };
        let label = format!(
            "Drill [{}/{}] {side_label}: \"{}\" ({})",
            idx + 1,
            candidates.len(),
            cand.word,
            cand.split_summary()
        );

        let (child, signature) =
            expand_job_with_affix(seed_job, cand.side, &cand.word, label, debug);
        if seen_phrases.insert(signature) {
            jobs.push(child);
        }
    }

    jobs
}

/// Builds sweep `ComparisonJob`s from user-supplied `-p` / `--prefix` and `-s` / `--suffix` lists.
pub fn build_affix_sweep_jobs(
    seed_job: &ComparisonJob,
    prefixes: &[String],
    suffixes: &[String],
    debug: bool,
) -> Vec<ComparisonJob> {
    let total = prefixes.len() + suffixes.len();
    let mut jobs = Vec::new();
    let mut seen_phrases: HashSet<Vec<String>> = HashSet::new();

    let items = prefixes
        .iter()
        .map(|w| (Side::Before, w))
        .chain(suffixes.iter().map(|w| (Side::After, w)));

    for (idx, (side, affix)) in items.enumerate() {
        let side_label = match side {
            Side::Before => "Prefix",
            Side::After => "Suffix",
        };
        let label = format!("Sweep [{}/{}] {side_label}: \"{affix}\"", idx + 1, total);
        let (child, signature) = expand_job_with_affix(seed_job, side, affix, label, debug);
        if seen_phrases.insert(signature) {
            jobs.push(child);
        }
    }

    jobs
}

fn color_word_by_side(side: Side, word: &str) -> String {
    match side {
        Side::Before => word.c(ORANGE).to_string(),
        Side::After => word.c(RED).to_string(),
    }
}

/// Prints a compact, horizontal post-drill summary of trails explored vs. skipped.
pub fn print_drill_summary(
    mode: DrillMode,
    drilled: &[(DrillCandidate, AnalysisResult)],
    skipped: &[SkippedCandidate],
) {
    let mode_tag = match mode {
        DrillMode::Normal => "--drill",
        DrillMode::Rare => "--drill-rare",
    };
    println!(
        "\n=== {} ({}: {} / {}) ===",
        "Drill Summary".c(BLUE),
        mode_tag,
        "Before".c(ORANGE),
        "After".c(RED)
    );

    if drilled.is_empty() {
        println!(" Drilled (0): (none)");
    } else {
        let items: Vec<String> = drilled
            .iter()
            .map(|(cand, res)| {
                let w = color_word_by_side(cand.side, &cand.word);
                let hit = match res.tree.len() {
                    2 => "2".c(BLUE).to_string(),
                    1 => res
                        .tree
                        .keys()
                        .next()
                        .and_then(|k| k.as_deref())
                        .unwrap_or("1")
                        .d()
                        .to_string(),
                    _ => "0".d().to_string(),
                };
                format!("{w} ({} → {hit})", cand.split_summary())
            })
            .collect();
        println!(" Drilled ({}): {}", drilled.len(), items.join(", "));
    }

    for reason in ["<cutoff", ">cutoff", ">top 10"] {
        let group: Vec<String> = skipped
            .iter()
            .filter(|s| s.reason == reason)
            .map(|s| {
                let w = color_word_by_side(s.candidate.side, &s.candidate.word);
                format!("{w} ({})", s.candidate.split_summary())
            })
            .collect();
        if !group.is_empty() {
            println!(
                " Skipped [{reason}] ({}): {}",
                group.len(),
                group.join(", ")
            );
        }
    }
}
