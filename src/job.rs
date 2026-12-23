use harper_core::spell::FstDictionary;
use itertools::Itertools;

use crate::config::Cfg;
use crate::pos::PosLookupResult;
use crate::types::FamilyTree;
use crate::{Alternative, get_poses, google_ngrams, transform};

/// A self-contained unit of comparison (one set of alternatives/families).
#[derive(Debug, Clone, Default)]
pub struct ComparisonJob {
    pub label: Option<String>,
    pub alternatives: Vec<Alternative>,
    pub has_families: bool,
}

/// Structured output from running a single `ComparisonJob`.
#[derive(Debug)]
pub struct AnalysisResult {
    pub label: Option<String>,
    pub tree: FamilyTree,
}

impl ComparisonJob {
    pub fn add_alternative(&mut self, text: &str, family: Option<String>, debug: bool) {
        if text.contains('-') {
            // Hyphenated phrases: replace hyphens with " - " for Ngram JSON API compatibility
            // NOTE: See also the special handling for apostrophes in google_ngrams.rs/build_url()
            self.alternatives.push(Alternative {
                raw: text.to_string(),
                jfmt: text.split('-').join(" - "),
                fam: family,
            });
        } else if text.contains('\'') {
            // Special handling when any word starts or ends with an apostrophe, such as 'tis or 'nother
            // NOTE: See also the special handling for apostrophes in google_ngrams.rs/build_url()
            let jfmt = text
                .split(' ')
                .map(|part| {
                    if let Some(w) = part.strip_prefix('\'') {
                        format!("' {w}")
                    } else if let Some(w) = part.strip_suffix('\'') {
                        format!("{w} '")
                    } else {
                        part.to_string()
                    }
                })
                .collect::<Vec<String>>()
                .join(" ");
            self.alternatives.push(Alternative {
                raw: jfmt.clone(),
                jfmt,
                fam: family,
            });
        } else {
            if debug {
                if let Some(ref fam) = family {
                    println!("👉Word: {}::{}", fam, text);
                } else {
                    println!("👉Word: {}", text);
                }
            }
            self.alternatives.push(Alternative {
                raw: text.to_string(),
                jfmt: text.to_string(),
                fam: family,
            });
        }
    }

    pub fn normalize_families(&mut self) {
        if !self.has_families {
            for alt in self.alternatives.iter_mut() {
                alt.fam = Some(alt.raw.clone());
            }
        }
    }
}

/// Executes a single comparison job: expands case variants, queries Google Ngrams,
/// attaches POS tags from `dict`, and builds the hierarchical `FamilyTree`.
pub fn run_job(
    job: &mut ComparisonJob,
    cfg: &Cfg,
    dict: &FstDictionary,
) -> Result<AnalysisResult, Box<dyn std::error::Error>> {
    transform::transform_alternatives(job, cfg)?;

    let table = google_ngrams::fetch_google_ngrams(job, cfg)?;
    let mut tree = FamilyTree::default();

    for row in table {
        let poses = match get_poses(dict, &row.ctx) {
            PosLookupResult::NotFound | PosLookupResult::FoundWithNoMatches => Vec::new(),
            PosLookupResult::FoundWithMatches(matches) => matches,
        };

        let family_key = match &row.fam {
            Some(fam_name) => Some(fam_name.clone()),
            None => Some(row.alt.clone()),
        };

        let entry = tree
            .entry(family_key)
            .or_default()
            .entry(row.alt.clone())
            .or_default()
            .entry(row.side)
            .or_default()
            .entry(row.ctx.clone())
            .or_default();
        entry.poses.extend(poses);
        entry.freq += row.freq;
    }

    Ok(AnalysisResult {
        label: job.label.clone(),
        tree,
    })
}
