// ============================================================================
// MODULES AND IMPORTS
// ============================================================================

// Local modules

// Standard library
use std::collections::HashSet;

// External crates
use serde::Deserialize;

// Local modules
use crate::config::Cfg;

/// Represents a single item from the Google Ngrams JSON API response
/// - `ngram`: The full ngram string (e.g., "* stake")
/// - `parent`: The parent ngram this expands from
/// - `kind`: The type of ngram (Collection, Expansion, or individual Ngram)
/// - `timeseries`: The frequency data over time
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub struct NgramItem {
    ngram: String,
    parent: String,
    #[serde(rename = "type")]
    kind: NgramType,
    timeseries: Vec<f64>,
}

/// Types of ngrams returned by the API
/// - `NgramCollection`: A collection of related ngrams
/// - `Expansion`: A wildcard expansion (e.g., "* stake" expanding to "the stake", etc.)
/// - `Ngram`: A specific ngram without wildcards
#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum NgramType {
    NgramCollection,
    Expansion,
    Ngram,
}

// ============================================================================
// URL BUILDING AND API FETCHING
// ============================================================================

const MAX_NGRAM_TOKENS: usize = 7;

/// Checks if an alternative exceeds Google Ngrams' 7-token limit
/// once a leading or trailing `*` wildcard is added.
fn exceeds_token_limit(raw: &str) -> bool {
    raw.split_whitespace().count() + 1 > MAX_NGRAM_TOKENS
}

/// Builds the Google Ngrams API URL for fetching JSON data
///
/// Constructs a query that requests wildcard expansions for each alternative.
/// For each alternative, it creates two patterns:
/// - "* {alt}" to find words before the alternative
/// - "{alt} *" to find words after the alternative
///
/// The L/R brackets handle apostrophes in words (e.g., "don't" becomes "[* don't]")
/// NOTE: See also the special handling for hyphens in main.rs/cli()
///
/// NOTE: Case-insensitive mode cannot be used in combination with wildcards
pub fn build_url(cfg: &Cfg) -> url::Url {
    let mut url = url::Url::parse("https://books.google.com/ngrams/json").unwrap();

    const L: &str = "[";
    const R: &str = "]";

    let mut warned_too_long: HashSet<String> = HashSet::new();

    let content = cfg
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

    if cfg.debug {
        // eprintln!("👉 ‘{content}’");
    }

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

/// Fetches JSON data from the given URL
pub fn fetch_json(url: url::Url) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let response = reqwest::blocking::get(url)?;
    let json = response.json::<serde_json::Value>()?;
    Ok(json)
}

// ============================================================================
// DATA PARSING
// ============================================================================

/// Parses Google Ngram items directly into the application's general Row format
///
/// Filters out non-expansion ngrams and isolates the context words appearing
/// before or after each alternative phrase. This data is then used to build
/// the hierarchical FamilyTree structure for analysis.
///
/// # Returns
/// A vector of general `crate::Row` structs containing the family, alternative,
/// side, and context data.
pub fn parse(cfg: &Cfg, items: Vec<NgramItem>) -> Result<Vec<crate::Row>, Box<dyn std::error::Error>> {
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

            // Match each alternative between Google Ngrams results and the config from the command line.
            let matched_alt = match cfg
                .alternatives
                .iter()
                .find(|a| a.jfmt == alt_name)
            {
                Some(alt) => alt,
                None => {
                    eprintln!("ERROR: Alternative '{}' from Google Ngrams not found in command line config", alt_name);
                    eprintln!("Google Ngrams alternative: {}", alt_name);
                    eprintln!("Config alternatives:");
                    for alt in &cfg.alternatives {
                        eprintln!("  - {} (raw: {})", alt.jfmt, alt.raw);
                    }
                    return Err("Alternative from Google Ngrams not found in alternatives from command line".into());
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

    // Warn once per base term if none of its case variants produced any expansion hits
    let mut warned_bases: HashSet<String> = HashSet::new();
    for alt in &cfg.alternatives {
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
    cfg: &Cfg,
    items: Vec<NgramItem>,
) -> Result<Vec<crate::Row>, Box<dyn std::error::Error>> {
    parse(cfg, items)
}

pub fn fetch_google_ngrams(cfg: &Cfg) -> Result<Vec<crate::Row>, Box<dyn std::error::Error>> {
    let url = build_url(cfg);
    let mut graph_url = url.clone();
    graph_url.path_segments_mut().unwrap().pop().push("graph");
    println!("ℹ️ URL: {}", graph_url);

    let json_value = fetch_json(url)?;

    parse(cfg, serde_json::from_value(json_value)?)
}
