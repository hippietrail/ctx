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
    pub prefixes: Vec<String>,
    pub suffixes: Vec<String>,
}

enum ArgMode {
    Default,
    FamilyHead,
    Family(Option<String>),
    PrefixHead,
    Prefix,
    SuffixHead,
    Suffix,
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
        prefixes: Vec::new(),
        suffixes: Vec::new(),
    };

    let mut mode = ArgMode::Default;

    for arg in args {
        match &mode {
            ArgMode::FamilyHead => {
                if arg.starts_with('-') {
                    return Err(format!(
                        "Expected alternative following -f / --family, found option '{}'",
                        arg
                    )
                    .into());
                }
                let fam = Some(arg.clone());
                if cfg.debug {
                    println!("👉Family: {}", arg);
                }
                cfg.initial_job.add_alternative(&arg, fam.clone(), cfg.debug);
                mode = ArgMode::Family(fam);
                continue;
            }
            ArgMode::PrefixHead => {
                if arg.starts_with('-') {
                    return Err(format!(
                        "Expected prefix following -p / --prefix, found option '{}'",
                        arg
                    )
                    .into());
                }
                cfg.prefixes.push(arg);
                mode = ArgMode::Prefix;
                continue;
            }
            ArgMode::SuffixHead => {
                if arg.starts_with('-') {
                    return Err(format!(
                        "Expected suffix following -s / --suffix, found option '{}'",
                        arg
                    )
                    .into());
                }
                cfg.suffixes.push(arg);
                mode = ArgMode::Suffix;
                continue;
            }
            _ => {}
        }

        if arg == "--raw" {
            cfg.raw = true;
        } else if ["--debug", "-d"].contains(&arg.as_str()) {
            cfg.debug = true;
        } else if ["--reset", "-r"].contains(&arg.as_str()) {
            mode = ArgMode::Default;
        } else if ["--family", "--fam", "-f"].contains(&arg.as_str()) {
            mode = ArgMode::FamilyHead;
            cfg.initial_job.has_families = true;
        } else if ["--family=", "--fam=", "-f="]
            .iter()
            .any(|p| arg.starts_with(p))
        {
            let fam = match arg.split('=').nth(1) {
                None | Some("") => None,
                Some(s) => Some(s.to_string()),
            };
            if cfg.debug
                && let Some(f) = &fam
            {
                println!("👉Family: {}", f);
            }
            cfg.initial_job.has_families = true;
            mode = ArgMode::Family(fam);
        } else if ["--prefix", "--before", "-p"].contains(&arg.as_str()) {
            mode = ArgMode::PrefixHead;
        } else if let Some(prefix) = ["--prefix=", "--before=", "-p="]
            .into_iter()
            .find(|p| arg.starts_with(p))
        {
            let val = &arg[prefix.len()..];
            if val.is_empty() {
                return Err("Expected non-empty prefix after -p= / --prefix=".into());
            }
            cfg.prefixes.push(val.to_string());
            mode = ArgMode::Prefix;
        } else if ["--suffix", "--after", "-s"].contains(&arg.as_str()) {
            mode = ArgMode::SuffixHead;
        } else if let Some(prefix) = ["--suffix=", "--after=", "-s="]
            .into_iter()
            .find(|p| arg.starts_with(p))
        {
            let val = &arg[prefix.len()..];
            if val.is_empty() {
                return Err("Expected non-empty suffix after -s= / --suffix=".into());
            }
            cfg.suffixes.push(val.to_string());
            mode = ArgMode::Suffix;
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
            match &mode {
                ArgMode::Default => {
                    cfg.initial_job.add_alternative(&arg, None, cfg.debug);
                }
                ArgMode::Family(fam) => {
                    cfg.initial_job.add_alternative(&arg, fam.clone(), cfg.debug);
                }
                ArgMode::Prefix => {
                    cfg.prefixes.push(arg);
                }
                ArgMode::Suffix => {
                    cfg.suffixes.push(arg);
                }
                ArgMode::FamilyHead | ArgMode::PrefixHead | ArgMode::SuffixHead => unreachable!(),
            }
        }
    }

    match mode {
        ArgMode::FamilyHead => {
            return Err(
                "Expected alternative following -f / --family flag at end of arguments".into(),
            );
        }
        ArgMode::PrefixHead => {
            return Err("Expected prefix following -p / --prefix flag at end of arguments".into());
        }
        ArgMode::SuffixHead => {
            return Err("Expected suffix following -s / --suffix flag at end of arguments".into());
        }
        _ => {}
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
