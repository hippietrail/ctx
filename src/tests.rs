use crate::config::Cfg;
use crate::google_ngrams::{build_url, parse_items_for_test};
use crate::job::ComparisonJob;
use crate::transform::transform_alternatives;

fn base_cfg() -> Cfg {
    Cfg {
        debug: false,
        raw: false,
        initial_job: ComparisonJob::default(),
        since_year: None,
        until_year: None,
        expand_families: false,
        common_words: false,
        common_pos: true,
        raw_tokens: false,
        drill: None,
    }
}

#[test]
fn hyphen_and_apostrophe_normalization() {
    let cfg = base_cfg();
    let mut job = ComparisonJob::default();
    job.add_alternative("wide-ranging", None, false);
    job.add_alternative("'tis", None, false);
    job.add_alternative("nother'", None, false);
    job.add_alternative("don't", None, false);

    assert_eq!(job.alternatives[0].raw, "wide-ranging");
    assert_eq!(job.alternatives[0].jfmt, "wide - ranging");
    assert_eq!(job.alternatives[1].jfmt, "' tis");
    assert_eq!(job.alternatives[2].jfmt, "nother '");
    assert_eq!(job.alternatives[3].jfmt, "don't");

    let url = build_url(&job, &cfg).to_string();
    assert!(url.contains("%5B*+don%27t%5D"));
    assert!(url.contains("%5Bdon%27t+*%5D"));
}

#[test]
fn case_expansion_deduplicates_single_words_and_uppercase_tokens() {
    let mut cfg = base_cfg();
    cfg.expand_families = true;
    let mut job = ComparisonJob::default();
    job.add_alternative("I", None, false);
    job.add_alternative("affect", None, false);

    transform_alternatives(&mut job, &cfg).unwrap();

    let raws: Vec<&str> = job.alternatives.iter().map(|a| a.raw.as_str()).collect();
    assert_eq!(raws.iter().filter(|&&r| r == "I").count(), 1);
    assert_eq!(raws, vec!["I", "affect", "Affect", "AFFECT"]);
}

#[test]
fn year_bounds_and_token_limit_in_url() {
    let mut cfg = base_cfg();
    cfg.since_year = Some(['1', '9', '6', '2']);
    cfg.until_year = Some(['2', '0', '0', '0']);
    let mut job = ComparisonJob::default();
    job.add_alternative("one two three four five six seven", None, false);
    job.add_alternative("at all costs", None, false);

    let url = build_url(&job, &cfg).to_string();
    assert!(url.contains("year_start=1962"));
    assert!(url.contains("year_end=2000"));
    assert!(!url.contains("seven"));
    assert!(url.contains("at+all+costs"));
}

#[test]
fn json_expansion_maps_jfmt_back_to_raw() {
    let mut job = ComparisonJob::default();
    job.add_alternative("wide-ranging", Some("fam1".into()), false);
    job.add_alternative("narrow", Some("fam2".into()), false);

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

    let rows = parse_items_for_test(&job, serde_json::from_value(mock_json).unwrap()).unwrap();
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
    let mut job = ComparisonJob::default();
    job.add_alternative("wide-ranging", Some("f1".into()), false);
    job.add_alternative("'tis", Some("f1".into()), false);
    job.add_alternative("don't", Some("f2".into()), false);

    let rows = crate::google_ngrams::fetch_google_ngrams(&job, &cfg).expect("API request failed");

    for expected_alt in ["wide-ranging", "' tis", "don't"] {
        assert!(
            rows.iter().any(|r| r.alt == expected_alt),
            "Expected live Google Ngrams hits for normalized alt: {expected_alt}"
        );
    }
}

#[test]
fn drill_ranks_most_evenly_split_across_both_sides() {
    use crate::Side;
    use crate::drill::{DrillMode, build_drill_jobs, plan_drill};
    use crate::types::{ContextEntry, FamilyTree};
    use harper_core::spell::FstDictionary;

    let dict = FstDictionary::curated();
    let mut tree = FamilyTree::default();

    for (fam, side, word, freq) in [
        ("at all cost", Side::Before, "avoided", 10.0),
        ("at all costs", Side::Before, "avoided", 90.0),
        ("at all cost", Side::Before, "must", 50.0),
        ("at all costs", Side::Before, "must", 50.0),
        ("at all cost", Side::After, "to", 40.0),
        ("at all costs", Side::After, "to", 60.0),
        ("at all cost", Side::Before, "rare", 0.01),
        ("at all costs", Side::Before, "rare", 0.01),
    ] {
        tree.entry(Some(fam.into()))
            .or_default()
            .entry(fam.into())
            .or_default()
            .entry(side)
            .or_default()
            .entry(word.into())
            .or_insert_with(|| ContextEntry {
                poses: Default::default(),
                freq,
            });
    }

    let normal_plan = plan_drill(&tree, &dict, DrillMode::Normal, 10);
    let words: Vec<&str> = normal_plan
        .selected
        .iter()
        .map(|c| c.word.as_str())
        .collect();
    assert_eq!(words, vec!["must", "to", "avoided"]);
    assert_eq!(normal_plan.skipped.len(), 1);
    assert_eq!(normal_plan.skipped[0].candidate.word, "rare");

    let rare_plan = plan_drill(&tree, &dict, DrillMode::Rare, 10);
    assert_eq!(rare_plan.selected.len(), 1);
    assert_eq!(rare_plan.selected[0].word, "rare");

    let mut seed = ComparisonJob::default();
    seed.add_alternative("at all costs", Some("costs".into()), false);
    seed.add_alternative("at all cost", Some("cost".into()), false);

    let jobs = build_drill_jobs(&seed, &normal_plan.selected, false);
    assert_eq!(jobs.len(), 3);
    assert_eq!(jobs[0].alternatives[0].raw, "must at all costs");
    assert_eq!(jobs[1].alternatives[0].raw, "at all costs to");
}
