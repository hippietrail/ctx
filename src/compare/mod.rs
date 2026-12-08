mod n_way;
mod two_way;

// 1. Standard Library Imports
use std::collections::{HashMap, HashSet};

// 2. External Crate Imports
use harper_core::spell::{Dictionary, FstDictionary};
use itertools::Itertools;

// 3. Local Crate Imports
use crate::{
    colour::{BLUE, Colour},
    pos::{Pos, pos_info},
};

// 4. Re-exports
pub use n_way::compare_n;
pub use two_way::compare_two;

pub(super) fn format_pos_w_count(word: &str, freq: f64, max_freq: f64) -> String {
    const SUPERSCRIPTS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];

    let score = if max_freq > 0.0 {
        (freq / max_freq) * 100.0
    } else {
        0.0
    };

    let mut formatted = format!("{score:.2}");
    if formatted.contains('.') {
        formatted = formatted
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string();
    }

    let superscript = formatted
        .chars()
        .map(|c| match c {
            '0'..='9' => SUPERSCRIPTS[(c as usize) - ('0' as usize)],
            '.' => '·',
            other => other,
        })
        .collect::<String>();

    format!("{word}{superscript}")
}

// Wrapper that converts string to &[char] for Harper's API then back to String
pub(super) fn get_correct_capitalization_of_string(dict: &FstDictionary, s: &str) -> String {
    let s_chars: Vec<char> = s.chars().collect();
    dict.get_correct_capitalization_of(&s_chars)
        // If a match is found, return it cleanly as a String
        .map(|v| v.iter().collect::<String>())
        // If no match is found, wrap the original string in quotes
        .unwrap_or_else(|| format!("«{}»", s))
}

pub fn is_meaningful_word(s: &str) -> bool {
    let alpha_count = s.chars().filter(|c| c.is_alphabetic()).count();
    // Keep words with 2+ letters, or 1-letter words not ending in '.' (skips "1.", "•", "a.")
    alpha_count > 1 || (alpha_count == 1 && !s.ends_with('.'))
}

pub fn format_word_diff(
    diff: &HashSet<String>,
    orig_a: &HashSet<String>,
    orig_b: &HashSet<String>,
    dict: &FstDictionary,
    color: (u8, u8, u8),
) -> String {
    diff.iter()
        .sorted()
        .map(|low_word| {
            let display_word = orig_a
                .get(low_word)
                .or_else(|| orig_b.get(low_word))
                .map(String::as_str)
                .unwrap_or(low_word);
            let is_oov = dict.get_word_metadata_str(display_word).is_none();
            let canon = get_correct_capitalization_of_string(dict, display_word);
            if is_oov {
                format!("{}", canon.d().c(color))
            } else {
                format!("{}", canon.c(color))
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub struct SideCol<'a> {
    pub words: &'a str,
    pub fam: &'a str,
    pub color: (u8, u8, u8),
}

pub fn format_n_side_comparison(side: crate::Side, prefix: &str, cols: &[SideCol<'_>]) -> String {
    let joined = cols
        .iter()
        .map(|col| match side {
            crate::Side::Before => format!("[{} : {}]", col.words, col.fam.c(col.color)),
            crate::Side::After => format!("[{} : {}]", col.fam.c(col.color), col.words),
        })
        .join(" vs ");
    format!(" {prefix} : {joined}")
}

pub(super) fn top_words_for(words_map: Option<&HashMap<String, f64>>) -> Vec<(String, f64)> {
    let Some(map) = words_map else {
        return Vec::new();
    };
    map.iter()
        .sorted_by(|a, b| b.1.total_cmp(a.1).then_with(|| a.0.cmp(b.0)))
        .take(3)
        .map(|(word, &freq)| (word.clone(), freq))
        .collect()
}

pub(super) fn format_single_pos(
    side: crate::Side,
    pos: &'static Pos,
    words_map: Option<&HashMap<String, f64>>,
    fam_name: &str,
    color: (u8, u8, u8),
) -> Option<String> {
    let top = top_words_for(words_map);
    if top.is_empty() {
        return None;
    }
    let max_freq = top[0].1;
    let words_str = top
        .into_iter()
        .map(|(word, freq)| format_pos_w_count(&word, freq, max_freq))
        .join(" ");

    let info = pos_info(pos);
    let pos_label = format!("{}{}", info.emoji, info.letter);
    let output = match side {
        crate::Side::Before => format!(" {pos_label} : {words_str} : {fam_name}"),
        crate::Side::After => format!(" {pos_label} : {fam_name} : {words_str}"),
    };
    Some(output.c(color).to_string())
}

pub(super) type PosEntry<'a> = (&'a str, (u8, u8, u8), Option<&'a HashMap<String, f64>>);

pub(super) fn format_multi_pos(
    side: crate::Side,
    pos: &'static Pos,
    entries: &[PosEntry<'_>],
) -> Option<String> {
    let tops: Vec<Vec<(String, f64)>> = entries
        .iter()
        .map(|(_, _, map)| top_words_for(*map))
        .collect();

    if tops.iter().all(|t| t.is_empty()) {
        return None;
    }

    let max_freq = tops
        .iter()
        .filter_map(|t| t.first().map(|x| x.1))
        .fold(0.0_f64, f64::max);

    let rendered: Vec<String> = tops
        .into_iter()
        .map(|top| {
            top.into_iter()
                .map(|(word, freq)| format_pos_w_count(&word, freq, max_freq))
                .join(" ")
        })
        .collect();

    let cols: Vec<SideCol<'_>> = entries
        .iter()
        .zip(rendered.iter())
        .map(|((fam, color, _), words)| SideCol {
            words,
            fam,
            color: *color,
        })
        .collect();

    let info = pos_info(pos);
    let pos_label = format!("{}{}", info.emoji, info.letter);
    let output = format_n_side_comparison(side, &pos_label, &cols);
    Some(output.c(BLUE).to_string())
}

pub(super) fn print_section(
    label: &str,
    side_color: (u8, u8, u8),
    kind: &str,
    kind_color: (u8, u8, u8),
    lines: &[String],
) {
    if !lines.is_empty() {
        println!("=== {} {} ===", label.c(side_color), kind.c(kind_color));
        for line in lines {
            println!("{line}");
        }
    }
}
