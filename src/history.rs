//! State kept in `/cache` (decisioni.md D8), shared by every instance with the same plugin URL:
//! - `/cache/history`: sessions left with zeshij, most recent first, one name per line (`last`);
//! - `/cache/paths`: `name\tpath` of the sessions zeshij created, newest first (Zellij does not
//!   expose a session's directory; used for dedup, preview and `zoxide add`).

use crate::config::is_blacklisted;
use regex::Regex;
use std::collections::HashMap;

pub const FILE: &str = "/cache/history";
pub const PATHS_FILE: &str = "/cache/paths";
const MAX: usize = 50;
const MAX_PATHS: usize = 200;

pub fn parse(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()
}

/// `left` moved to the front, without duplicates, at most 50 names.
pub fn push(history: &[String], left: &str) -> Vec<String> {
    std::iter::once(left.to_string())
        .chain(history.iter().filter(|h| *h != left).cloned())
        .take(MAX)
        .collect()
}

/// sesh `last`: the most recent session that is not the current one, still exists (live or
/// EXITED) and is not blacklisted.
pub fn pick_last<'a>(
    history: &'a [String],
    current: &str,
    exists: impl Fn(&str) -> bool,
    blacklist: &[Regex],
    separator: &str,
) -> Option<&'a str> {
    history
        .iter()
        .map(String::as_str)
        .find(|h| *h != current && exists(h) && !is_blacklisted(blacklist, h, separator))
}

pub fn parse_paths(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(n, p)| !n.is_empty() && p.starts_with('/'))
        .map(|(n, p)| (n.to_string(), p.to_string()))
        .collect()
}

/// `(name, path)` moved to the front, one line per name, at most 200 lines.
pub fn push_path(paths: &[(String, String)], name: &str, path: &str) -> Vec<(String, String)> {
    std::iter::once((name.to_string(), path.to_string()))
        .chain(paths.iter().filter(|(n, _)| n != name).cloned())
        .take(MAX_PATHS)
        .collect()
}

/// Re-reads `file` and writes back `update(old text)`. The re-read keeps what other instances
/// wrote meanwhile; the rename keeps readers from seeing half a file.
/// ponytail: two instances writing in the same instant can still lose one line; fine here.
fn rewrite(file: &str, update: impl FnOnce(&str) -> String) -> std::io::Result<()> {
    let old = std::fs::read_to_string(file).unwrap_or_default();
    let tmp = format!("{file}.tmp");
    std::fs::write(&tmp, update(&old))?;
    std::fs::rename(tmp, file)
}

pub fn record(left: &str) -> std::io::Result<()> {
    rewrite(FILE, |old| push(&parse(old), left).join("\n") + "\n")
}

pub fn record_path(name: &str, path: &str) -> std::io::Result<()> {
    rewrite(PATHS_FILE, |old| {
        push_path(&parse_paths(old), name, path)
            .iter()
            .map(|(n, p)| format!("{n}\t{p}\n"))
            .collect()
    })
}

pub fn load() -> Vec<String> {
    std::fs::read_to_string(FILE).map(|t| parse(&t)).unwrap_or_default()
}

pub fn load_paths() -> HashMap<String, String> {
    let text = std::fs::read_to_string(PATHS_FILE).unwrap_or_default();
    // Newest first: keep the first line of each name.
    let mut map = HashMap::new();
    for (n, p) in parse_paths(&text) {
        map.entry(n).or_insert(p);
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn push_moves_to_front_and_caps() {
        assert_eq!(push(&v(&["a", "b", "c"]), "b"), v(&["b", "a", "c"]));
        assert_eq!(push(&[], "a"), v(&["a"]));
        let long: Vec<String> = (0..60).map(|i| i.to_string()).collect();
        let p = push(&long, "x");
        assert_eq!((p.len(), p[0].as_str(), p[49].as_str()), (50, "x", "48"));
        assert_eq!(parse("a\n\n b \n"), v(&["a", "b"]));
    }

    #[test]
    fn paths_store() {
        let p = parse_paths("a\t/x\nbad line\nb\trelative\nc\t/y\tz\n\t/n\n");
        assert_eq!(p, vec![("a".into(), "/x".into()), ("c".into(), "/y\tz".into())]);
        let p = push_path(&p, "c", "/new");
        assert_eq!(p[0], ("c".to_string(), "/new".to_string()));
        assert_eq!(p.len(), 2);
    }

    #[test]
    fn last_skips_current_missing_and_blacklisted() {
        let h = v(&["cur", "gone", "scratch-1", "work", "old"]);
        let exists = |n: &str| n != "gone";
        let bl = crate::config::compile_blacklist(&["^scratch-.*".into()]);
        assert_eq!(pick_last(&h, "cur", exists, &bl, "\u{2215}"), Some("work"));
        assert_eq!(pick_last(&h, "cur", exists, &[], "\u{2215}"), Some("scratch-1"));
        assert_eq!(pick_last(&v(&["cur"]), "cur", exists, &[], "\u{2215}"), None);
        assert_eq!(pick_last(&[], "cur", exists, &[], "\u{2215}"), None);
        let h = v(&["cur", "w\u{2215}scratch", "work"]);
        let bl = crate::config::compile_blacklist(&["^w/scratch$".into()]);
        assert_eq!(pick_last(&h, "cur", exists, &bl, "\u{2215}"), Some("work"), "the separator reads as /");
    }
}
