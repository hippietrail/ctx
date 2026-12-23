use std::env;

use crate::drill::DrillMode;
use crate::job::ComparisonJob;

/// Global configuration parsed from command-line arguments.
pub struct Cfg {
    pub debug: bool,
    pub raw: bool,
    pub initial_job: ComparisonJob,
    pub since_year: Option<[char; 4]>,
    pub until_year: Option<[char; 4]>,
    pub expand_families: bool,
    pub common_words: bool,
    pub common_pos: bool,
    pub raw_tokens: bool,
    pub drill: Option<DrillMode>,
}

/// Parses command-line arguments into a configuration struct.
pub fn cli() -> Result<Cfg, Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut cfg = Cfg {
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
    };

    let mut family = None;
    let mut expect_family_head = false;

    for arg in args {
        if expect_family_head {
            if arg.starts_with('-') {
                return Err(format!(
                    "Expected alternative following -f / --family, found option '{}'",
                    arg
                )
                .into());
            }
            family = Some(arg.clone());
            if cfg.debug {
                println!("👉Family: {}", arg);
            }
            cfg.initial_job
                .add_alternative(&arg, family.clone(), cfg.debug);
            expect_family_head = false;
            continue;
        }

        if arg == "--raw" {
            cfg.raw = true;
        } else if ["--debug", "-d"].contains(&arg.as_str()) {
            cfg.debug = true;
        } else if ["--family", "--fam", "-f"].contains(&arg.as_str()) {
            expect_family_head = true;
            cfg.initial_job.has_families = true;
        } else if ["--family=", "--fam=", "-f="]
            .iter()
            .any(|p| arg.starts_with(p))
        {
            family = match arg.split('=').nth(1) {
                None | Some("") => None,
                Some(s) => Some(s.to_string()),
            };
            if cfg.debug
                && let Some(f) = &family
            {
                println!("👉Family: {}", f);
            }
            cfg.initial_job.has_families = true;
        } else if let Some(prefix) = ["--since=", "--since-year="]
            .into_iter()
            .find(|p| arg.starts_with(p))
        {
            cfg.since_year = parse_year(&arg[prefix.len()..])?;
        } else if let Some(prefix) = ["--until=", "--until-year="]
            .into_iter()
            .find(|p| arg.starts_with(p))
        {
            cfg.until_year = parse_year(&arg[prefix.len()..])?;
        } else if arg == "--expand-families" {
            cfg.expand_families = true;
        } else if arg == "--common-words" {
            cfg.common_words = true;
        } else if arg == "--no-common-words" {
            cfg.common_words = false;
        } else if arg == "--common-pos" {
            cfg.common_pos = true;
        } else if arg == "--no-common-pos" {
            cfg.common_pos = false;
        } else if arg == "--raw-tokens" {
            cfg.raw_tokens = true;
        } else if arg == "--no-raw-tokens" {
            cfg.raw_tokens = false;
        } else if arg == "--drill" {
            cfg.drill = Some(DrillMode::Normal);
            cfg.common_words = true;
        } else if arg == "--drill-rare" {
            cfg.drill = Some(DrillMode::Rare);
            cfg.common_words = true;
        } else if arg.starts_with('-') {
            return Err(format!("Unknown option: {}", arg).into());
        } else {
            cfg.initial_job
                .add_alternative(&arg, family.clone(), cfg.debug);
        }
    }

    if expect_family_head {
        return Err("Expected alternative following -f / --family flag at end of arguments".into());
    }

    cfg.initial_job.normalize_families();
    Ok(cfg)
}

fn parse_year(raw: &str) -> Result<Option<[char; 4]>, Box<dyn std::error::Error>> {
    match raw {
        "" => Ok(None),
        y if y.len() == 4 && y.chars().all(|c| c.is_ascii_digit()) => {
            let y = y.as_bytes();
            Ok(Some([
                y[0] as char,
                y[1] as char,
                y[2] as char,
                y[3] as char,
            ]))
        }
        _ => Err("Year must be exactly 4 digits".into()),
    }
}
