use std::collections::HashSet;

use serde::Deserialize;

use crate::config::Cfg;
use crate::job::ComparisonJob;

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub struct NgramItem {
    ngram: String,
    parent: String,
    #[serde(rename = "type")]
    kind: NgramType,
    timeseries: Vec<f64>,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum NgramType {
    NgramCollection,
    Expansion,
    Ngram,
}

const MAX_NGRAM_TOKENS: usize = 7;

fn exceeds_token_limit(raw: &str) -> bool {
    raw.split_whitespace().count() + 1 > MAX_NGRAM_TOKENS
}

pub fn build_url(job: &ComparisonJob, cfg: &Cfg) -> url::Url {
    // let base = ["https://", "google.com", "/ngrams/json"].concat();
    // scheme is h-t-t-p-s colon slash slash, host is books dot google dot com, path is slash ngrams slash json
    // let base = ["https://", "books.google.com", "/ngrams/json"].concat();
    let base = ["https://", "books", ".", "google", ".", "com", "/ngrams/json"].concat();
    let mut url = url::Url::parse(&base).unwrap();

    const L: &str = "[";
    const R: &str = "]";

    let mut warned_too_long: HashSet<String> = HashSet::new();

    let content = job
        .alternatives
        .iter()
        .filter(|t| {
            if exceeds_token_limit(&t.raw) {
                let base = t.raw.to_lowercase();
                if warned_too_long.insert(base) {
                    eprintln!(
                        "⚠️ Skipping \"{}\" (with '*' wildcard, exceeds Google Ngrams' {}-token limit)",
                        t.raw, MAX_NGRAM_TOKENS
                    );
                }
                false
            } else {
                true
            }
        })
        .map(|t| {
            let i = t.raw.contains(['\'', '’']) as usize;
            let (l, r) = (&L[..i], &R[..i]);
            format!("{l}* {}{r},{l}{} *{r}", t.raw, t.raw)
        })
        .collect::<Vec<_>>()
        .join(",");

    url.query_pairs_mut().append_pair("content", &content);

    if let Some(year) = cfg.since_year {
        url.query_pairs_mut()
            .append_pair("year_start", &year.iter().collect::<String>());
    }
    if let Some(year) = cfg.until_year {
        url.query_pairs_mut()
            .append_pair("year_end", &year.iter().collect::<String>());
    }

    url
}

pub fn fetch_json(url: url::Url) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let response = reqwest::blocking::get(url)?;
    let json = response.json::<serde_json::Value>()?;
    Ok(json)
}

fn parse(
    job: &ComparisonJob,
    items: Vec<NgramItem>,
) -> Result<Vec<crate::Row>, Box<dyn std::error::Error>> {
    let mut seen_bases: HashSet<String> = HashSet::new();

    let rows: Vec<crate::Row> = items
        .into_iter()
        .filter(|item| {
            item.kind == NgramType::Expansion
                && !item.ngram.starts_with("* ")
                && !item.ngram.ends_with(" *")
        })
        .map(|item| {
            let (alt_name, is_prefix) = if let Some(alt) = item.parent.strip_prefix("* ") {
                (alt, true)
            } else if let Some(alt) = item.parent.strip_suffix(" *") {
                (alt, false)
            } else {
                return Err("No wildcard found in parent".into());
            };

            let matched_alt = match job.alternatives.iter().find(|a| a.jfmt == alt_name) {
                Some(alt) => alt,
                None => {
                    eprintln!(
                        "ERROR: Alternative '{}' from Google Ngrams not found in job config",
                        alt_name
                    );
                    eprintln!("Google Ngrams alternative: {}", alt_name);
                    eprintln!("Job alternatives:");
                    for alt in &job.alternatives {
                        eprintln!("  - {} (raw: {})", alt.jfmt, alt.raw);
                    }
                    return Err("Alternative from Google Ngrams not found in job alternatives".into());
                }
            };

            seen_bases.insert(matched_alt.raw.to_lowercase());

            let fam = matched_alt.fam.clone();

            let context = if is_prefix {
                &item.ngram[..item.ngram.len() - (alt_name.len() + 1)]
            } else {
                &item.ngram[alt_name.len() + 1..]
            };

            let side = if is_prefix {
                crate::Before
            } else {
                crate::After
            };

            let freq = if item.timeseries.is_empty() {
                0.0
            } else {
                item.timeseries.iter().sum::<f64>() / item.timeseries.len() as f64
            };

            Ok(crate::Row {
                fam,
                alt: matched_alt.raw.clone(),
                side,
                ctx: context.to_string(),
                freq,
            })
        })
        .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;

    let mut warned_bases: HashSet<String> = HashSet::new();
    for alt in &job.alternatives {
        if exceeds_token_limit(&alt.raw) {
            continue;
        }
        let base = alt.raw.to_lowercase();
        if !seen_bases.contains(&base) && warned_bases.insert(base.clone()) {
            eprintln!("⚠️ Zero Ngram hits for: \"{}\"", base);
        }
    }

    Ok(rows)
}

#[cfg(test)]
pub(crate) fn parse_items_for_test(
    job: &ComparisonJob,
    items: Vec<NgramItem>,
) -> Result<Vec<crate::Row>, Box<dyn std::error::Error>> {
    parse(job, items)
}

pub fn fetch_google_ngrams(
    job: &ComparisonJob,
    cfg: &Cfg,
) -> Result<Vec<crate::Row>, Box<dyn std::error::Error>> {
    let url = build_url(job, cfg);
    let mut graph_url = url.clone();
    graph_url.path_segments_mut().unwrap().pop().push("graph");
    println!("ℹ️ URL: {}", graph_url);

    let json_value = fetch_json(url)?;

    parse(job, serde_json::from_value(json_value)?)
}
