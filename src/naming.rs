//! Session names from paths: port of sesh `namer/` (memorie/reference/sesh-liste-ui.md §5,
//! sesh-connect.md §4.3) plus the Zellij rules for session names (architettura.md §7, D10).
//!
//! The plugin cannot run git or resolve symlinks itself: [`probe_argv`] is run on the host with
//! `run_command` and [`parse_probe`] reads its output. Everything else here is pure.

use crate::config::{Config, NameSubstitution};
use crate::paths::{self, Env};
use regex::Regex;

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
    first_name(probe, opts, git_name(&probe.resolved, probe, opts))
        .ok_or_else(|| format!("could not determine name from path: {}", probe.resolved))
}

/// sesh `RootName(path)` (`namer/namer.go:62-84`), with `gitRootName` (`namer/git.go:107-133`).
pub fn root_name(probe: &PathProbe, opts: &NamingOptions) -> Result<String, String> {
    first_name(probe, opts, git_root_name(probe, opts))
        .ok_or_else(|| format!("could not determine root name from path: {}", probe.resolved))
}

/// The strategy loop of `Name` and `RootName`: substitutions, `git`, directory name; the first
/// that [`convert_to_valid_name`] leaves non-empty wins.
fn first_name(probe: &PathProbe, opts: &NamingOptions, git: String) -> Option<String> {
    let path = &probe.resolved;
    [
        apply_substitutions(path, opts.home, opts.substitutions),
        git,
        last_n_components(path, opts.dir_length),
    ]
    .iter()
    .map(|name| convert_to_valid_name(name))
    .find(|name| !name.is_empty())
}

/// sesh `gitName` for `path`: the anchor's repo name (`anchorRepoName`) plus `path` relative to
/// the anchor. A path outside the anchor (bug #388) is anchored on the top level instead.
fn git_name(path: &str, probe: &PathProbe, opts: &NamingOptions) -> String {
    let toplevel = probe.toplevel.as_deref().filter(|t| !t.is_empty());
    let anchor = if opts.use_worktree_root {
        toplevel.map(String::from)
    } else {
        determine_git_root_path(&probe.porcelain)
    };
    let Some(anchor) = anchor else {
        return String::new();
    };
    [Some(anchor.as_str()), toplevel]
        .into_iter()
        .flatten()
        .find_map(|a| relative(path, a).map(|rel| last_n_components(a, opts.git_dir_length) + rel))
        .unwrap_or_default()
}

/// sesh `gitRootName`, which is `gitName` of the work tree top level (of the main worktree when
/// git reports no top level).
fn git_root_name(probe: &PathProbe, opts: &NamingOptions) -> String {
    let top = probe.toplevel.clone().filter(|t| !t.is_empty());
    top.or_else(|| determine_git_root_path(&probe.porcelain))
        .map(|top| git_name(&top, probe, opts))
        .unwrap_or_default()
}

/// sesh `TrimPrefix(path, anchor)`, but `None` when `path` is not inside `anchor`.
fn relative<'p>(path: &'p str, anchor: &str) -> Option<&'p str> {
    path.strip_prefix(anchor)
        .filter(|rest| rest.is_empty() || rest.starts_with('/') || anchor.ends_with('/'))
}

/// sesh `determineGitRootPath` (`namer/git.go:12-42`): main worktree from the first porcelain
/// block; for a bare repository the `/.bare` or `/.git` suffix is removed.
pub fn determine_git_root_path(porcelain: &str) -> Option<String> {
    let (path, bare) = main_worktree(porcelain);
    let root = if bare {
        path.strip_suffix("/.bare").or_else(|| path.strip_suffix("/.git")).unwrap_or(path)
    } else {
        path
    };
    (!root.is_empty()).then(|| root.to_string())
}

/// Path and `bare` flag of the first porcelain block: the main worktree.
fn main_worktree(porcelain: &str) -> (&str, bool) {
    let (mut path, mut bare) = ("", false);
    for line in porcelain.split('\n') {
        if line.is_empty() {
            // Blank lines before the first `worktree` line do not end the block.
            if !path.is_empty() {
                break;
            }
        } else if let Some(p) = line.strip_prefix("worktree ") {
            path = p;
        } else if line == "bare" {
            bare = true;
        }
    }
    (path, bare)
}

/// sesh `RootDir` (`dir/dir.go:43-89`), the target of `connect --root`. In a bare repository
/// kept in `<top>/.bare` (the porcelain's main worktree; sesh asks `git rev-parse
/// --git-common-dir`): `<top>/` plus the first directory of the path under `<top>`, its
/// worktree. Otherwise the work tree top level; `None` outside git. sesh cuts `<top>` off the
/// argument as typed; zeshij uses the resolved path, so `.` works, a path outside `<top>` gets
/// its top level, and `<top>` itself (a panic in sesh) has no root.
pub fn root_dir(probe: &PathProbe) -> Option<String> {
    let (main, bare) = main_worktree(&probe.porcelain);
    let worktree = main.strip_suffix("/.bare").filter(|_| bare).and_then(|top| {
        let first = relative(&probe.resolved, top)?.split('/').find(|c| !c.is_empty())?;
        Some(format!("{top}/{first}"))
    });
    worktree.or_else(|| probe.toplevel.clone().filter(|t| !t.is_empty()))
}

/// sesh `convertToValidName` (`namer/convert.go:5-10`): `.` and `:` → `_`, runs of whitespace
/// → `_`, trimmed.
pub fn convert_to_valid_name(name: &str) -> String {
    name.replace(['.', ':'], "_").split_whitespace().collect::<Vec<_>>().join("_")
}

/// sesh `lastNComponents` (`namer/dir.go:14-50`).
pub fn last_n_components(path: &str, n: usize) -> String {
    if path.is_empty() {
        return String::new();
    }
    let rooted = path.starts_with('/');
    // The components of Go's `path.Clean(path)`.
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            ".." if rooted => {}
            _ => parts.push(part),
        }
    }
    match parts.len() {
        0 if rooted => "/".into(),
        0 => ".".into(),
        len => parts[len - n.clamp(1, len)..].join("/"),
    }
}

/// sesh `nameSubstitution` (`namer/substitute.go`): rules applied in order to the path with the
/// home shortened to `~` (use `paths::shorten_home`, boundary-aware); "" when no rule changes
/// it or the result is empty.
pub fn apply_substitutions(path: &str, home: &str, rules: &[NameSubstitution]) -> String {
    let short = paths::shorten_home(path, home);
    let name = substitute(&short, rules);
    if name == short { String::new() } else { name }
}

/// sesh `applySubstitutions`: each rule rewrites the output of the previous one; a literal
/// replaces every occurrence, a regex every match (`$1` as in Go); a broken regex is skipped.
fn substitute(name: &str, rules: &[NameSubstitution]) -> String {
    let mut name = name.to_string();
    for rule in rules.iter().filter(|r| !r.find.is_empty()) {
        if !rule.regex {
            name = name.replace(&rule.find, &rule.replace);
        } else if let Ok(re) = Regex::new(&rule.find) {
            name = re.replace_all(&name, rule.replace.as_str()).into_owned();
        }
    }
    name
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

    // `git worktree list --porcelain` outputs from sesh's namer tests.
    const NU: &str = "worktree /Users/hansolo/code/project/nu\n\
        HEAD bb976dcdc\n\
        branch refs/heads/main\n";
    const NU_WK: &str = "worktree /Users/hansolo/code/project/nu\n\
        HEAD bb976dcdc\n\
        branch refs/heads/main\n\
        \n\
        worktree /Users/hansolo/code/project/nu/.wk/5969\n\
        HEAD f31c5985c\n\
        branch refs/heads/jam/5969-something\n";
    const SESH_BARE: &str = "worktree /Users/hansolo/code/project/sesh/.bare\n\
        bare\n\
        \n\
        worktree /Users/hansolo/code/project/sesh/main\n\
        HEAD ba04ca494\n\
        branch refs/heads/main\n";
    // Issue #388: `master` is the main clone, `dev` was added with `git worktree add ../dev`.
    const SIBLINGS: &str = "worktree /Users/semi/work/path/bernoulli/master\n\
        HEAD aaaaaaa\n\
        branch refs/heads/master\n\
        \n\
        worktree /Users/semi/work/path/bernoulli/dev\n\
        HEAD bbbbbbb\n\
        branch refs/heads/dev\n";
    const DEV: &str = "/Users/semi/work/path/bernoulli/dev";

    fn opts<'a>() -> NamingOptions<'a> {
        NamingOptions {
            home: "/home/john",
            dir_length: 1,
            git_dir_length: 1,
            use_worktree_root: false,
            substitutions: &[],
        }
    }

    fn probe(resolved: &str, toplevel: Option<&str>, porcelain: &str) -> PathProbe {
        PathProbe {
            resolved: resolved.into(),
            toplevel: toplevel.map(String::from),
            porcelain: porcelain.into(),
        }
    }

    fn rule(find: &str, replace: &str, regex: bool) -> NameSubstitution {
        NameSubstitution { find: find.into(), replace: replace.into(), regex }
    }

    /// sesh `TestFromPath`. Symlinks are resolved by the probe: only `resolved` reaches the namer.
    #[test]
    fn from_path() {
        let name = |p: PathProbe| session_name(&p, &opts()).unwrap();
        let dotfiles =
            "worktree /Users/josh/config/dotfiles\nHEAD abc123\nbranch refs/heads/main\n";
        let p = probe(
            "/Users/josh/config/dotfiles/.config/neovim",
            Some("/Users/josh/config/dotfiles"),
            dotfiles,
        );
        assert_eq!(name(p), "dotfiles/_config/neovim");
        // Not a git repository: the probe has no git output.
        assert_eq!(name(probe("/Users/josh/.config/neovim", None, "")), "neovim");
        // `/Users/josh/d/.c/neovim`, a symlink into a repository.
        let dotfiles = "worktree /Users/josh/dotfiles\nHEAD abc123\nbranch refs/heads/main\n";
        let p =
            probe("/Users/josh/dotfiles/.config/neovim", Some("/Users/josh/dotfiles"), dotfiles);
        assert_eq!(name(p), "dotfiles/_config/neovim");
        // `/Users/josh/p/sesh/main`, a symlink to a worktree of a bare repository.
        let bare = "worktree /Users/josh/projects/sesh/.bare\nbare\n\n\
            worktree /Users/josh/projects/sesh/main\nHEAD ba04ca494\nbranch refs/heads/main\n";
        let main = "/Users/josh/projects/sesh/main";
        assert_eq!(name(probe(main, Some(main), bare)), "sesh/main");
        let spaces = "worktree /Users/alice/My Projects/cool repo\nHEAD abcdef123\n";
        let p = probe(
            "/Users/alice/My Projects/cool repo/src",
            Some("/Users/alice/My Projects/cool repo"),
            spaces,
        );
        assert_eq!(name(p), "cool_repo/src");
    }

    #[test]
    fn name_from_probe_output() {
        let out =
            "/r/nu/src\n\u{1e}/r/nu\n\u{1e}worktree /r/nu\nHEAD abc\nbranch refs/heads/main\n\n";
        let p = parse_probe(out).unwrap();
        assert_eq!(session_name(&p, &opts()).unwrap(), "nu/src");
        assert_eq!(root_name(&p, &opts()).unwrap(), "nu");
        let p = parse_probe("/r/plain\n\u{1e}\u{1e}").unwrap();
        assert_eq!(session_name(&p, &opts()).unwrap(), "plain");
    }

    /// sesh `TestDetermineGitRootPath`.
    #[test]
    fn git_root_path() {
        let root = |out: &str| determine_git_root_path(out);
        let sesh = Some("/Users/hansolo/code/project/sesh");
        assert_eq!(root(&SESH_BARE.replace("/.bare", "")).as_deref(), sesh, "bare, no suffix");
        assert_eq!(root(SESH_BARE).as_deref(), sesh, ".bare trimmed");
        assert_eq!(root(&SESH_BARE.replace("/.bare", "/.git")).as_deref(), sesh, ".git trimmed");
        assert_eq!(root(NU_WK).as_deref(), Some("/Users/hansolo/code/project/nu"));
        let single = "worktree /Users/hansolo/code/project/regular-repo\nHEAD c1d2e3f45\n";
        assert_eq!(root(single).as_deref(), Some("/Users/hansolo/code/project/regular-repo"));
        let bare_only = "worktree /Users/hansolo/code/project/repo.git\nbare\n";
        assert_eq!(root(bare_only).as_deref(), Some("/Users/hansolo/code/project/repo.git"));
        let spaces = "worktree /Users/alice/My Projects/cool repo\nHEAD abcdef123\n\n\
            worktree /Users/alice/My Projects/cool repo/feature branch\nHEAD 0123456789\n";
        assert_eq!(root(spaces).as_deref(), Some("/Users/alice/My Projects/cool repo"));
        let spaces_bare = "worktree /Users/alice/My Projects/cool repo/.bare\nbare\n\n\
            worktree /Users/alice/My Projects/cool repo/main\nHEAD abcdef123\n";
        assert_eq!(root(spaces_bare).as_deref(), Some("/Users/alice/My Projects/cool repo"));
        assert_eq!(root(""), None);
        assert_eq!(root("   \n  \n   "), None);
        // Leading blank lines are skipped and only the first block counts.
        assert_eq!(root("\n\nworktree /a\n\nworktree /b\nbare\n").as_deref(), Some("/a"));
        assert_eq!(root("worktree /.bare\nbare\n"), None, "nothing left after the suffix");
    }

    /// sesh `RootDir` (no test in sesh), on the outputs git gives in a `.bare` layout (D26).
    #[test]
    fn root_dir_of_a_path() {
        let rd = |path: &str, top_level: Option<&str>, porcelain: &str| root_dir(&probe(path, top_level, porcelain));
        let top = "/Users/hansolo/code/project/sesh";
        let main_dir = format!("{top}/main");
        let main = main_dir.as_str();
        // Bare repository in `.bare`: the directory under `<top>` that holds the path.
        assert_eq!(rd(&format!("{main}/sub/deep"), Some(main), SESH_BARE).as_deref(), Some(main));
        assert_eq!(rd(&format!("{top}/notes/x"), None, SESH_BARE), Some(format!("{top}/notes")), "not a worktree");
        let deeper = format!("{top}/wk/1");
        assert_eq!(rd(&format!("{deeper}/src"), Some(&deeper), SESH_BARE), Some(format!("{top}/wk")), "as sesh: the first directory");
        // Where sesh breaks: `<top>` itself (a panic) and a worktree outside `<top>`.
        assert_eq!(rd(top, None, SESH_BARE), None);
        assert_eq!(rd("/elsewhere/feat/src", Some("/elsewhere/feat"), SESH_BARE).as_deref(), Some("/elsewhere/feat"));
        // Any other repository: the work tree top level.
        let dot_git = SESH_BARE.replace("/.bare", "/.git");
        assert_eq!(rd(&format!("{main}/sub"), Some(main), &dot_git).as_deref(), Some(main));
        assert_eq!(rd(&format!("{top}/notes"), None, &dot_git), None);
        let nu = "/Users/hansolo/code/project/nu";
        let wk = format!("{nu}/.wk/5969");
        assert_eq!(rd(&format!("{wk}/src"), Some(&wk), NU_WK), Some(wk.clone()), "linked worktree");
        assert_eq!(rd(&format!("{nu}/crates"), Some(nu), NU_WK).as_deref(), Some(nu));
        assert_eq!(rd("/srv/plain", None, ""), None, "outside git");
    }

    /// sesh `TestGitName`; its two non-git cases are one here: a probe without git output.
    #[test]
    fn git_names() {
        let git =
            |path: &str, porcelain: &str| git_name(path, &probe(path, None, porcelain), &opts());
        assert_eq!(git("/Users/hansolo/code/project/nu", NU), "nu");
        assert_eq!(git("/Users/hansolo/code/project/nu/server", NU), "nu/server");
        assert_eq!(git("/Users/hansolo/code/project/nu/.wk/5969", NU_WK), "nu/.wk/5969");
        let main = "/Users/hansolo/code/project/sesh/main";
        assert_eq!(git(main, SESH_BARE), "sesh/main");
        assert_eq!(git(main, &SESH_BARE.replace("/.bare", "")), "sesh/main");
        let spaces = "worktree /Users/alice/My Projects/cool repo\nHEAD abcdef123\n";
        assert_eq!(git("/Users/alice/My Projects/cool repo/src", spaces), "cool repo/src");
        assert_eq!(git("/Users/hansolo/.config/nvim", ""), "");
    }

    /// sesh `TestGitRootName`.
    #[test]
    fn git_root_names() {
        let root = |path: &str, top: Option<&str>, porcelain: &str| {
            git_root_name(&probe(path, top, porcelain), &opts())
        };
        let nu = "/Users/hansolo/code/project/nu";
        assert_eq!(root(&format!("{nu}/server/subdir"), Some(nu), NU), "nu");
        let wk = "/Users/hansolo/code/project/nu/.wk/5969";
        assert_eq!(root(&format!("{wk}/src"), Some(wk), NU_WK), "nu/.wk/5969");
        let main = "/Users/hansolo/code/project/sesh/main";
        assert_eq!(root(&format!("{main}/namer"), Some(main), SESH_BARE), "sesh/main");
        let myrepo = "worktree /Users/hansolo/code/myrepo/.git\nbare\n\n\
            worktree /Users/hansolo/code/myrepo/main\nHEAD ba04ca494\n\n\
            worktree /Users/hansolo/code/myrepo/develop\nHEAD c1d2e3f45\n";
        let develop = "/Users/hansolo/code/myrepo/develop";
        assert_eq!(root(develop, Some(develop), myrepo), "myrepo/develop");
        assert_eq!(root(main, None, SESH_BARE), "sesh", "no top level: the repo name alone");
        assert_eq!(root("/Users/hansolo/.config/nvim", None, ""), "");
    }

    /// sesh `TestGitNameWithWorktreeRootOption`, whose first case is bug #388 (fixed here).
    #[test]
    fn git_names_with_worktree_root_option() {
        let git = |p: PathProbe, use_worktree_root, git_dir_length| {
            let o = NamingOptions { use_worktree_root, git_dir_length, ..opts() };
            git_name(&p.resolved, &p, &o)
        };
        let dev = || probe(DEV, Some(DEV), SIBLINGS);
        assert_eq!(git(dev(), false, 1), "dev", "sesh: master/Users/semi/work/path/bernoulli/dev");
        assert_eq!(
            git(probe(DEV, None, SIBLINGS), false, 1),
            "",
            "outside the anchor, no top level"
        );
        assert_eq!(git(dev(), true, 1), "dev");
        assert_eq!(git(dev(), true, 2), "bernoulli/dev");
        let master = "/Users/semi/work/path/bernoulli/master";
        assert_eq!(git(probe(master, Some(master), SIBLINGS), true, 2), "bernoulli/master");
        let pkg = probe(&format!("{DEV}/src/pkg"), Some(DEV), SIBLINGS);
        assert_eq!(git(pkg, true, 2), "bernoulli/dev/src/pkg");
        let wk = "/Users/hansolo/code/project/nu/.wk/5969";
        assert_eq!(git(probe(wk, Some(wk), NU_WK), false, 2), "project/nu/.wk/5969");
        assert_eq!(git(probe("/Users/hansolo/.config/nvim", None, ""), true, 1), "");
    }

    /// sesh `TestGitRootNameWithWorktreeRootOption`.
    #[test]
    fn git_root_names_with_worktree_root_option() {
        let o = NamingOptions { use_worktree_root: true, git_dir_length: 2, ..opts() };
        let p = probe(&format!("{DEV}/src/pkg"), Some(DEV), SIBLINGS);
        assert_eq!(git_root_name(&p, &o), "bernoulli/dev");
        let o = NamingOptions { use_worktree_root: true, ..opts() };
        assert_eq!(git_root_name(&probe("/Users/hansolo/.config/nvim", None, ""), &o), "");
    }

    /// sesh bug #388 is not ported (`git_test.go:374-386`): a sibling worktree is named after its
    /// own top level, or after the directory when git reports none.
    #[test]
    fn sibling_worktree_is_not_named_after_the_main_one() {
        let src = format!("{DEV}/src");
        let p = probe(&src, Some(DEV), SIBLINGS);
        assert_eq!(session_name(&probe(DEV, Some(DEV), SIBLINGS), &opts()).unwrap(), "dev");
        assert_eq!(session_name(&p, &opts()).unwrap(), "dev/src");
        assert_eq!(root_name(&p, &opts()).unwrap(), "dev");
        assert_eq!(session_name(&probe(&src, None, SIBLINGS), &opts()).unwrap(), "src");
        let o = NamingOptions { git_dir_length: 2, ..opts() };
        assert_eq!(session_name(&p, &o).unwrap(), "bernoulli/dev/src");
        assert_eq!(root_name(&p, &o).unwrap(), "bernoulli/dev");
        // Paths inside the main worktree keep it as the anchor.
        let lib = "/Users/semi/work/path/bernoulli/master/lib";
        let p = probe(lib, Some("/Users/semi/work/path/bernoulli/master"), SIBLINGS);
        assert_eq!(session_name(&p, &o).unwrap(), "bernoulli/master/lib");
        // "Inside" is per directory, not per string prefix.
        assert_eq!(relative("/r/nu-fork/src", "/r/nu"), None);
        assert_eq!(relative("/r/nu/src", "/r/nu"), Some("/src"));
        assert_eq!(relative("/r/nu", "/r/nu"), Some(""));
        assert_eq!(relative("/etc", "/"), Some("etc"));
    }

    /// sesh `TestDirName`; sesh's negative `dir_length` becomes 1 in [`NamingOptions::new`].
    #[test]
    fn dir_names() {
        for (path, n, want) in [
            ("/Users/john/projects/sesh", 1, "sesh"),
            ("/Users/john/projects/sesh", 2, "projects/sesh"),
            ("/Users/john/projects/sesh", 3, "john/projects/sesh"),
            ("/folder1/path", 2, "folder1/path"),
            ("/folder2/path", 2, "folder2/path"),
            ("/one/two", 5, "one/two"),
            ("/path", 3, "path"),
            ("/some/path", 0, "path"),
            ("/", 1, "/"),
            ("/Users/john/projects/sesh/", 2, "projects/sesh"),
            ("projects/sesh/subdir", 2, "sesh/subdir"),
            // Go's `path.Clean` comes first.
            ("/a/b/../c//./d", 3, "a/c/d"),
            ("/..", 2, "/"),
            ("a/..", 2, "."),
            ("../x", 2, "../x"),
            ("", 2, ""),
        ] {
            assert_eq!(last_n_components(path, n), want, "{path:?} with {n}");
        }
        let cfg = Config { dir_length: -1, git_dir_length: 0, ..Config::default() };
        let o = NamingOptions::new(&cfg, "/home/john");
        assert_eq!((o.dir_length, o.git_dir_length), (1, 1));
        assert_eq!(last_n_components("/some/path", o.dir_length), "path");
    }

    /// sesh `TestConvertToValidName`.
    #[test]
    fn valid_names() {
        for (name, want) in [
            ("test.name", "test_name"),
            ("test:name", "test_name"),
            ("test.name:with.multiple", "test_name_with_multiple"),
            ("my session", "my_session"),
            ("  name  ", "name"),
            ("a   b", "a_b"),
            ("a\tb", "a_b"),
            ("my project.v2:main", "my_project_v2_main"),
            // Go's `strings.Fields` splits on Unicode whitespace too.
            ("a\u{a0}\u{3000}b\n", "a_b"),
            (" \t ", ""),
        ] {
            assert_eq!(convert_to_valid_name(name), want, "{name:?}");
        }
    }

    /// sesh `TestApplySubstitutions`: the rules alone, on a path already shortened.
    #[test]
    fn substitution_rules() {
        let s = |name: &str, rules: &[NameSubstitution]| substitute(name, rules);
        let nvim = "~/c/dotfiles/.config/nvim";
        assert_eq!(s(nvim, &[]), nvim);
        assert_eq!(s(nvim, &[rule("~/c/dotfiles/.config/", "", false)]), "nvim");
        assert_eq!(s("~/work/work/api", &[rule("work/", "", false)]), "~/api");
        let chain = [rule("~/c/projects/", "proj:", false), rule("proj:", "🚀 ", false)];
        assert_eq!(s("~/c/projects/api", &chain), "🚀 api");
        assert_eq!(s("~/c/api", &[rule("", "ignored", false), rule("~/c/", "", false)]), "api");
        let dot_x = "~/c/dotXconfig/nvim";
        assert_eq!(s(dot_x, &[rule("~/c/dot.config/", "", false)]), dot_x);
        let ws = rule(".*/workspace/[0-9]+_(.*)", "ws-$1", true);
        assert_eq!(s("~/c/workspace/1_docs", &[ws]), "ws-docs");
        assert_eq!(s(dot_x, &[rule("~/c/dot.config/", "", true)]), "nvim");
        assert_eq!(s("~/c/api", &[rule("(unterminated", "x", true)]), "~/c/api");
        // A broken regex does not stop the next rules; an empty regex is skipped too; the
        // template follows Go (`$$`, `${2}`, and `$1x` names the missing group `1x`).
        assert_eq!(s("~/c/api", &[rule("(bad", "x", true), rule("~/c/", "", false)]), "api");
        assert_eq!(s("ab", &[rule("", "x", true)]), "ab");
        assert_eq!(s("~/c/1_docs", &[rule(r"(\d)_(\w+)", "${2}x$$$1x", true)]), "~/c/docsx$");
        assert_eq!(s("a.b", &[rule(".", "$1", false)]), "a$1b", "a literal is not a template");
    }

    /// sesh `TestNameSubstitutionStrategy`, plus the rules of [`apply_substitutions`].
    #[test]
    fn substitution_strategy() {
        let sub =
            |path: &str, rules: &[NameSubstitution]| apply_substitutions(path, "/home/john", rules);
        assert_eq!(sub("/home/john/c/nvim", &[]), "");
        let dotfiles = [rule("~/c/dotfiles/.config/", "", false)];
        assert_eq!(sub("/home/john/c/dotfiles/.config/nvim", &dotfiles), "nvim");
        assert_eq!(sub("/home/john/c/api", &[rule("~/nowhere/", "", false)]), "");
        // The home is shortened at a directory boundary only (sesh: `/home/john2` → `~2`).
        assert_eq!(sub("/home/john2/c/api", &[rule("~2/c/", "", false)]), "");
        assert_eq!(sub("/home/john2/c/api", &[rule("/home/john2/c/", "", false)]), "api");
        // An empty result, or one equal to the shortened path, gives "".
        assert_eq!(sub("/home/john/c/api", &[rule("~/c/api", "", false)]), "");
        let round_trip = [rule("api", "x", false), rule("x", "api", false)];
        assert_eq!(sub("/home/john/c/api", &round_trip), "");
    }

    /// sesh `TestNameUsesSubstitutionBeforeDirStrategy` and
    /// `TestNameFallsThroughWhenSubstitutionCollapses`.
    #[test]
    fn substitution_comes_first() {
        let rules = [rule("~/c/dotfiles/.config/", "cfg ", false)];
        let o = NamingOptions { substitutions: &rules, ..opts() };
        let p = probe(
            "/home/john/c/dotfiles/.config/nvim",
            Some("/home/john/c/dotfiles"),
            "worktree /home/john/c/dotfiles\n\n",
        );
        assert_eq!(session_name(&p, &o).unwrap(), "cfg_nvim");
        assert_eq!(session_name(&p, &opts()).unwrap(), "dotfiles/_config/nvim", "without the rule");
        // Whitespace collapses to "", so the next strategies decide.
        let rules = [rule("~/c/api", " ", false)];
        let o = NamingOptions { substitutions: &rules, ..opts() };
        assert_eq!(session_name(&probe("/home/john/c/api", None, ""), &o).unwrap(), "api");
    }

    /// sesh `RootName`: the git strategy names the work tree, the other two the path.
    #[test]
    fn root_names() {
        let root = |p: PathProbe| root_name(&p, &opts()).unwrap();
        let dotfiles = "worktree /Users/josh/config/dotfiles\nHEAD abc123\n";
        let p = probe(
            "/Users/josh/config/dotfiles/.config/neovim",
            Some("/Users/josh/config/dotfiles"),
            dotfiles,
        );
        assert_eq!(root(p), "dotfiles");
        let wk = "/Users/hansolo/code/project/nu/.wk/5969";
        assert_eq!(root(probe(&format!("{wk}/src"), Some(wk), NU_WK)), "nu/_wk/5969");
        assert_eq!(root(probe("/Users/josh/.config/neovim", None, "")), "neovim");
        let rules = [rule("~/c/", "", false)];
        let o = NamingOptions { substitutions: &rules, ..opts() };
        let p =
            probe("/home/john/c/api/src", Some("/home/john/c/api"), "worktree /home/john/c/api\n");
        assert_eq!(root_name(&p, &o).unwrap(), "api/src");
    }

    #[test]
    fn no_name_is_an_error() {
        let p = probe("/tmp/ ", None, "");
        let e = |s: &str| Err(format!("could not determine {s} from path: /tmp/ "));
        assert_eq!(session_name(&p, &opts()), e("name"));
        assert_eq!(root_name(&p, &opts()), e("root name"));
    }
}
