use std::collections::HashSet;

use crate::Alternative;
use crate::config::Cfg;
use crate::job::ComparisonJob;

/// Programmatically modifies the set of alternatives in a `ComparisonJob`.
pub fn transform_alternatives(
    job: &mut ComparisonJob,
    cfg: &Cfg,
) -> Result<(), Box<dyn std::error::Error>> {
    if cfg.expand_families {
        expand_family_casings(job, cfg.debug);
    }

    Ok(())
}

/// Generates sentence-capitalized, titlecase, and ALL CAPS variants for each alternative.
fn expand_family_casings(job: &mut ComparisonJob, debug: bool) {
    let mut xpanded = Vec::<Alternative>::new();
    let mut seen = HashSet::new();

    for alt in &job.alternatives {
        seen.insert(alt.raw.clone());
    }

    for alt in job.alternatives.iter() {
        let (raw, fam): (&String, &Option<String>) = (&alt.raw, &alt.fam);

        let parts: Vec<String> = raw.split(&[' ', '-'][..]).map(|s| s.to_string()).collect();

        if parts.is_empty() || parts[0].is_empty() {
            continue;
        }

        // --- 1. Sentence-capitalized version ---
        let mut sentence_chars = parts[0].chars();
        let first_part_titlecase = match sentence_chars.next() {
            None => String::new(),
            Some(first) => first.to_uppercase().collect::<String>() + sentence_chars.as_str(),
        };

        let mut sentence_version = first_part_titlecase;
        if parts.len() > 1 {
            sentence_version.push(' ');
            sentence_version.push_str(&parts[1..].join(" "));
        }

        if seen.insert(sentence_version.clone()) {
            if debug {
                println!("🧩 SC {}", sentence_version);
            }
            xpanded.push(Alternative {
                raw: sentence_version.clone(),
                jfmt: sentence_version,
                fam: fam.clone(),
            });
        }

        // --- 2. Each word in Titlecase version ---
        let titlecase_version = parts
            .iter()
            .map(|word| {
                let mut chars = word.chars();
                match chars.next() {
                    None => String::new(),
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                }
            })
            .collect::<Vec<String>>()
            .join(" ");

        if seen.insert(titlecase_version.clone()) {
            if debug {
                println!("🧩 TC {}", titlecase_version);
            }
            xpanded.push(Alternative {
                raw: titlecase_version.clone(),
                jfmt: titlecase_version,
                fam: fam.clone(),
            });
        }

        // --- 3. Each word in ALL CAPS version ---
        let all_caps_version = parts
            .iter()
            .map(|word| word.to_uppercase())
            .collect::<Vec<String>>()
            .join(" ");

        if seen.insert(all_caps_version.clone()) {
            if debug {
                println!("🧩 AC {}", all_caps_version);
            }
            xpanded.push(Alternative {
                raw: all_caps_version.clone(),
                jfmt: all_caps_version,
                fam: fam.clone(),
            });
        }
    }

    job.alternatives.extend(xpanded);
}
