//! Session names from paths: port of sesh `namer/` (memorie/reference/sesh-liste-ui.md §5,
//! sesh-connect.md §4.3) plus the Zellij rules for session names (architettura.md §7, D10).
//!
//! The plugin cannot run git or resolve symlinks itself: [`probe_argv`] is run on the host with
//! `run_command` and [`parse_probe`] reads its output. Everything else here is pure.

use crate::config::{Config, NameSubstitution};
use crate::paths::Env;

/// What the probe learned about a directory on the host.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PathProbe {
    /// `pwd -P`: absolute, symlinks resolved (sesh `filepath.EvalSymlinks`).
    pub resolved: String,
    /// `git rev-parse --show-toplevel`, when the directory is inside a work tree.
    pub toplevel: Option<String>,
    /// `git worktree list --porcelain`; empty when the directory is not in a git repository.
    pub porcelain: String,
}

/// Naming settings from sesh.toml.
#[derive(Debug, Clone, PartialEq)]
pub struct NamingOptions<'a> {
    pub home: &'a str,
    /// `dir_length`, at least 1.
    pub dir_length: usize,
    /// `git_dir_length`, at least 1.
    pub git_dir_length: usize,
    /// `git_namer_use_worktree_root`.
    pub use_worktree_root: bool,
    /// `[[name_substitution]]`, already validated by `Config::finalize`.
    pub substitutions: &'a [NameSubstitution],
}

impl<'a> NamingOptions<'a> {
    pub fn new(cfg: &'a Config, home: &'a str) -> Self {
        NamingOptions {
            home,
            dir_length: cfg.dir_length.max(1) as usize,
            git_dir_length: cfg.git_dir_length.max(1) as usize,
            use_worktree_root: cfg.git_namer_use_worktree_root,
            substitutions: &cfg.name_substitutions,
        }
    }
}

/// Exit code of the probe when `$1` is not an existing directory.
pub const NOT_A_DIRECTORY_EXIT: i32 = 3;

/// Run with `sh -c PROBE_SCRIPT sh <path>`: the path is an argument, never part of the script.
/// Output: `pwd -P`, `\x1e`, show-toplevel, `\x1e`, worktree porcelain. Git errors are silenced:
/// outside a repository both git parts are empty and naming falls back to the directory name.
pub const PROBE_SCRIPT: &str = "[ -n \"$1\" ] && CDPATH= cd -- \"$1\" 2>/dev/null || exit 3
pwd -P
printf '\\036'
git rev-parse --show-toplevel 2>/dev/null
printf '\\036'
git worktree list --porcelain 2>/dev/null
exit 0";

pub fn probe_argv(path: &str) -> Vec<String> {
    ["sh", "-c", PROBE_SCRIPT, "sh", path].map(String::from).to_vec()
}

/// Reads the probe output; `None` when it is not the three-part shape (or `pwd` printed nothing).
pub fn parse_probe(stdout: &str) -> Option<PathProbe> {
    let mut parts = stdout.splitn(3, '\u{1e}');
    let resolved = parts.next()?.trim_end_matches('\n').to_string();
    let toplevel = parts.next()?.trim_end_matches('\n');
    let porcelain = parts.next()?.to_string();
    (!resolved.is_empty()).then(|| PathProbe {
        resolved,
        toplevel: (!toplevel.is_empty()).then(|| toplevel.to_string()),
        porcelain,
    })
}

/// sesh `Name(path)` (`namer/namer.go:35-60`): the first non-empty result of
/// `nameSubstitution`, `gitName`, `dirName`, each passed through [`convert_to_valid_name`].
/// Error `could not determine name from path` when all are empty.
/// Not ported: sesh bug #388 (`git_test.go:374-386`). When the path is not under the git anchor
/// (a sibling worktree), `gitName` uses `toplevel` as the anchor, or yields "" (→ `dirName`)
/// when there is none.
pub fn session_name(probe: &PathProbe, opts: &NamingOptions) -> Result<String, String> {
    let _ = (probe, opts);
    todo!("A1")
}

/// sesh `RootName(path)` (`namer/namer.go:62-84`), with `gitRootName` (`namer/git.go:107-133`).
pub fn root_name(probe: &PathProbe, opts: &NamingOptions) -> Result<String, String> {
    let _ = (probe, opts);
    todo!("A1")
}

/// sesh `determineGitRootPath` (`namer/git.go:12-42`): main worktree from the first porcelain
/// block; for a bare repository the `/.bare` or `/.git` suffix is removed.
pub fn determine_git_root_path(porcelain: &str) -> Option<String> {
    let _ = porcelain;
    todo!("A1")
}

/// sesh `convertToValidName` (`namer/convert.go:5-10`): `.` and `:` → `_`, runs of whitespace
/// → `_`, trimmed.
pub fn convert_to_valid_name(name: &str) -> String {
    let _ = name;
    todo!("A1")
}

/// sesh `lastNComponents` (`namer/dir.go:14-50`).
pub fn last_n_components(path: &str, n: usize) -> String {
    let _ = (path, n);
    todo!("A1")
}

/// sesh `nameSubstitution` (`namer/substitute.go`): rules applied in order to the path with the
/// home shortened to `~` (use `paths::shorten_home`, boundary-aware); "" when no rule changes
/// it or the result is empty.
pub fn apply_substitutions(path: &str, home: &str, rules: &[NameSubstitution]) -> String {
    let _ = (path, home, rules);
    todo!("A1")
}

/// Makes `raw` a name Zellij accepts (D10): `/` → `separator`, trimmed, cut to `budget` bytes on
/// a character boundary. Empty, `.` and `..` are errors: Zellij would make the client exit.
pub fn zellij_session_name(raw: &str, separator: &str, budget: usize) -> Result<String, String> {
    let name = raw.replace('/', separator);
    let name = name.trim();
    let mut end = name.len().min(budget);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    match name[..end].trim_end() {
        "" | "." | ".." => Err(format!("cannot use {raw:?} as a Zellij session name")),
        n => Ok(n.to_string()),
    }
}

/// Longest session name, in bytes, whose socket path Zellij accepts (architettura.md §7):
/// Zellij exits when `len(sock_dir) + 1 + len(name) >= 108` (104 on macOS); the WASM build
/// cannot tell the OS apart, so 104 is assumed.
pub fn name_budget(env: Env) -> usize {
    let set = |k: &str| env(k).filter(|v| !v.is_empty());
    let dir = set("ZELLIJ_SOCKET_DIR")
        .or_else(|| set("XDG_RUNTIME_DIR").filter(|d| d.starts_with('/')).map(|d| format!("{d}/zellij")))
        // uid is unknown inside WASM: 4294967295 is the widest one.
        .unwrap_or_else(|| format!("{}/zellij-4294967295", set("TMPDIR").unwrap_or_else(|| "/tmp".into())));
    let sock_dir = dir.trim_end_matches('/').len() + "/contract_version_1".len();
    104usize.saturating_sub(sock_dir + 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zellij_names() {
        let n = |raw: &str, budget| zellij_session_name(raw, "\u{2215}", budget);
        assert_eq!(n("sesh/main", 50).unwrap(), "sesh\u{2215}main");
        assert_eq!(n("  spaced  ", 50).unwrap(), "spaced");
        assert!(n("", 50).is_err() && n(" . ", 50).is_err() && n("..", 50).is_err());
        assert_eq!(n("abcdef", 3).unwrap(), "abc");
        assert_eq!(n("a/b", 3).unwrap(), "a", "the 3-byte separator does not fit");
        assert_eq!(n("ab c", 3).unwrap(), "ab");
        assert!(n("abc", 0).is_err());
    }

    #[test]
    fn budget_from_socket_dir() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
        };
        // /run/user/1000/zellij/contract_version_1 = 40 bytes
        assert_eq!(name_budget(&env(&[("XDG_RUNTIME_DIR", "/run/user/1000")])), 62);
        assert_eq!(name_budget(&env(&[("ZELLIJ_SOCKET_DIR", "/s/"), ("XDG_RUNTIME_DIR", "/run/user/1000")])), 104 - 2 - 21);
        assert_eq!(name_budget(&env(&[("XDG_RUNTIME_DIR", "relative")])), 104 - 2 - "/tmp/zellij-4294967295/contract_version_1".len());
        assert_eq!(name_budget(&env(&[("TMPDIR", "/t")])), 104 - 2 - "/t/zellij-4294967295/contract_version_1".len());
        assert_eq!(name_budget(&env(&[("ZELLIJ_SOCKET_DIR", "/x")])), 81);
    }

    #[test]
    fn probe_round_trip() {
        let argv = probe_argv("/a b/it's");
        assert_eq!((argv[0].as_str(), argv[4].as_str()), ("sh", "/a b/it's"));
        assert!(PROBE_SCRIPT.contains("printf '\\036'"));
        let p = parse_probe("/r/x\n\u{1e}/r\n\u{1e}worktree /r\nHEAD abc\n\n").unwrap();
        assert_eq!(p.resolved, "/r/x");
        assert_eq!(p.toplevel.as_deref(), Some("/r"));
        assert!(p.porcelain.starts_with("worktree /r\n"));
        let p = parse_probe("/plain\n\u{1e}\u{1e}").unwrap();
        assert_eq!((p.toplevel, p.porcelain.as_str()), (None, ""));
        assert_eq!(parse_probe("/x\n"), None);
        assert_eq!(parse_probe("\u{1e}\u{1e}"), None);
    }
}
