mod colour;
mod compare;
mod config;
mod drill;
mod google_ngrams;
mod job;
mod pos;
#[cfg(test)]
mod tests;
mod transform;
mod types;

use std::vec::Vec;

use harper_core::spell::{Dictionary, FstDictionary};

use compare::{compare_n, compare_two};
use pos::Pos;

/// Represents which side of the target word a context appears on
#[derive(Debug, PartialEq, Eq, Hash, Clone, Copy, PartialOrd, Ord)]
pub enum Side {
    Before,
    After,
}
use Side::*;

#[derive(Debug)]
pub(crate) struct Row {
    pub fam: Option<String>,
    pub alt: String,
    pub side: Side,
    pub ctx: String,
    pub freq: f64,
}

#[derive(Debug, Clone)]
pub struct Alternative {
    pub raw: String,
    pub jfmt: String,
    pub fam: Option<String>,
}

pub(crate) fn get_poses(dict: &FstDictionary, word: &str) -> pos::PosLookupResult {
    match dict.get_word_metadata_str(word) {
        None => pos::PosLookupResult::NotFound,
        Some(md) => {
            let matches: Vec<&'static Pos> = pos::POS_DEFINITIONS
                .iter()
                .filter(|&(_, pred)| pred(&md))
                .map(|(enum_variant, _)| enum_variant)
                .collect();

            if matches.is_empty() {
                pos::PosLookupResult::FoundWithNoMatches
            } else {
                pos::PosLookupResult::FoundWithMatches(matches)
            }
        }
    }
}

fn render_result(dict: &FstDictionary, result: job::AnalysisResult, cfg: &config::Cfg) {
    if let Some(label) = &result.label {
        println!("\n=== {label} ===");
    }

    println!(
        "Actual family keys in tree: {:?}",
        result.tree.keys().collect::<Vec<_>>()
    );

    match result.tree.len() {
        2 => compare_two(dict, result.tree, cfg),
        n if n >= 3 => compare_n(dict, result.tree, cfg),
        n => {
            println!("Tree size must be at least 2 to run analysis, but got {n}");
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut cfg = config::cli()?;
    let dict = FstDictionary::curated();

    let seed_job = std::mem::take(&mut cfg.initial_job);
    let mut root_job = seed_job.clone();
    let root_result = job::run_job(&mut root_job, &cfg, &dict)?;

    let drill_jobs = if cfg.drill {
        if root_result.tree.len() == 2 {
            let candidates =
                drill::rank_common_candidates(&root_result.tree, &dict, drill::DEFAULT_DRILL_LIMIT);
            drill::build_drill_jobs(&seed_job, &candidates, cfg.debug)
        } else {
            eprintln!(
                "⚠️ --drill currently supports 2-way comparisons only (got {} families)",
                root_result.tree.len()
            );
            Vec::new()
        }
    } else {
        Vec::new()
    };

    render_result(&dict, root_result, &cfg);

    for (idx, mut child_job) in drill_jobs.into_iter().enumerate() {
        if idx > 0 {
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        let child_result = job::run_job(&mut child_job, &cfg, &dict)?;
        render_result(&dict, child_result, &cfg);
    }

    Ok(())
}
