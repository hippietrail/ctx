use crate::config::Cfg;
use crate::google_ngrams::{build_url, parse_items_for_test};
use crate::transform::transform_alternatives;

fn base_cfg() -> Cfg {
    Cfg {
        debug: false,
        raw: false,
        alternatives: Vec::new(),
        has_families: false,
        since_year: None,
        until_year: None,
        expand_families: false,
        common_words: false,
        common_pos: true,
        raw_tokens: false,
    }
}

#[test]
fn hyphen_and_apostrophe_normalization() {
    let mut cfg = base_cfg();
    cfg.add_alternative("wide-ranging", None);
    cfg.add_alternative("'tis", None);
    cfg.add_alternative("nother'", None);
    cfg.add_alternative("don't", None);

    assert_eq!(cfg.alternatives[0].raw, "wide-ranging");
    assert_eq!(cfg.alternatives[0].jfmt, "wide - ranging");
    assert_eq!(cfg.alternatives[1].jfmt, "' tis");
    assert_eq!(cfg.alternatives[2].jfmt, "nother '");
    assert_eq!(cfg.alternatives[3].jfmt, "don't");

    let url = build_url(&cfg).to_string();
    assert!(url.contains("%5B*+don%27t%5D"));
    assert!(url.contains("%5Bdon%27t+*%5D"));
}

#[test]
fn case_expansion_deduplicates_single_words_and_uppercase_tokens() {
    let mut cfg = base_cfg();
    cfg.expand_families = true;
    cfg.add_alternative("I", None);
    cfg.add_alternative("affect", None);

    transform_alternatives(&mut cfg).unwrap();

    let raws: Vec<&str> = cfg.alternatives.iter().map(|a| a.raw.as_str()).collect();
    // "I" already matches Sentence, Title, and ALL CAPS -> no duplicates
    assert_eq!(raws.iter().filter(|&&r| r == "I").count(), 1);
    // "affect" expands to "Affect" (Sentence == Title deduplicated) and "AFFECT"
    assert_eq!(raws, vec!["I", "affect", "Affect", "AFFECT"]);
}

#[test]
fn year_bounds_and_token_limit_in_url() {
    let mut cfg = base_cfg();
    cfg.since_year = Some(['1', '9', '6', '2']);
    cfg.until_year = Some(['2', '0', '0', '0']);
    cfg.add_alternative("one two three four five six seven", None);
    cfg.add_alternative("at all costs", None);

    let url = build_url(&cfg).to_string();
    assert!(url.contains("year_start=1962"));
    assert!(url.contains("year_end=2000"));
    assert!(!url.contains("seven"));
    assert!(url.contains("at+all+costs"));
}

#[test]
fn json_expansion_maps_jfmt_back_to_raw() {
    let mut cfg = base_cfg();
    cfg.add_alternative("wide-ranging", Some("fam1".into()));
    cfg.add_alternative("narrow", Some("fam2".into()));

    let mock_json = serde_json::json!([
        {
            "ngram": "very wide - ranging",
            "parent": "* wide - ranging",
            "type": "EXPANSION",
            "timeseries": [0.2, 0.4]
        },
        {
            "ngram": "* wide - ranging",
            "parent": "* wide - ranging",
            "type": "NGRAM_COLLECTION",
            "timeseries": [0.6]
        }
    ]);

    let rows = parse_items_for_test(&cfg, serde_json::from_value(mock_json).unwrap()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].alt, "wide-ranging");
    assert_eq!(rows[0].ctx, "very");
    assert!((rows[0].freq - 0.3).abs() < 1e-9);
}

#[test]
#[ignore = "hits live Google Ngrams API"]
fn live_api_edge_cases_return_expansions() {
    let mut cfg = base_cfg();
    cfg.since_year = Some(['1', '9', '6', '2']);
    cfg.add_alternative("wide-ranging", Some("f1".into()));
    cfg.add_alternative("'tis", Some("f1".into()));
    cfg.add_alternative("don't", Some("f2".into()));

    let rows = crate::google_ngrams::fetch_google_ngrams(&cfg).expect("API request failed");

    for expected_alt in ["wide-ranging", "' tis", "don't"] {
        assert!(
            rows.iter().any(|r| r.alt == expected_alt),
            "Expected live Google Ngrams hits for normalized alt: {expected_alt}"
        );
    }
}
