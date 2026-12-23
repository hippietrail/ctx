use std::collections::HashSet;

use harper_core::spell::FstDictionary;

use crate::Side;
use crate::compare::is_meaningful_word;
use crate::job::ComparisonJob;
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

/// Extracts and ranks shared (`common`) context words across both sides (`Before` and `After`)
/// from a 2-way `FamilyTree`, ordered by most evenly split frequency ratio.
pub fn rank_common_candidates(
    tree: &FamilyTree,
    dict: &FstDictionary,
    limit: usize,
) -> Vec<DrillCandidate> {
    if tree.len() != 2 {
        return Vec::new();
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

    let mut filtered: Vec<DrillCandidate> = raw_candidates
        .into_iter()
        .filter(|c| (c.freq_a + c.freq_b) >= min_total)
        .collect();

    filtered.sort_by(|a, b| {
        b.evenness
            .total_cmp(&a.evenness)
            .then_with(|| (b.freq_a + b.freq_b).total_cmp(&(a.freq_a + a.freq_b)))
            .then_with(|| a.word.cmp(&b.word))
    });

    filtered.truncate(limit);
    filtered
}

/// Builds 1-hop child `ComparisonJob`s by prepending (`Before`) or appending (`After`)
/// each ranked `common` context word to every base alternative in `seed_job`.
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

        let mut child = ComparisonJob {
            label: Some(label),
            alternatives: Vec::new(),
            has_families: seed_job.has_families,
        };

        let mut signature = Vec::new();
        for alt in &seed_job.alternatives {
            let expanded_phrase = match cand.side {
                Side::Before => format!("{} {}", cand.word, alt.raw),
                Side::After => format!("{} {}", alt.raw, cand.word),
            };
            signature.push(expanded_phrase.clone());
            child.add_alternative(&expanded_phrase, alt.fam.clone(), debug);
        }
        child.normalize_families();

        if seen_phrases.insert(signature) {
            jobs.push(child);
        }
    }

    jobs
}
