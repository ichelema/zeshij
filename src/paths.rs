//! Path and command-line helpers ported from sesh (`home/home.go`, `shell/shell.go`).

/// Environment lookup. The plugin passes a closure over `std::env::var`; tests pass a map.
pub type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Go's `os.Expand` with an environment lookup: `$NAME`, `${NAME}` and the one-character
/// special variables (`$1`, `$*`, …). Unknown variables become "", `$` before anything else
/// stays, a malformed `${…` is dropped — all as in Go, which sesh uses through `os.ExpandEnv`.
pub fn expand_env(s: &str, env: Env) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0; // start of the pending literal
    let mut j = 0;
    while j < b.len() {
        if b[j] == b'$' && j + 1 < b.len() {
            out.push_str(&s[i..j]);
            let (name, w) = shell_name(&s[j + 1..]);
            match (name, w) {
                ("", 0) => out.push('$'),
                ("", _) => {}
                (name, _) => out.push_str(&env(name).unwrap_or_default()),
            }
            j += w;
            i = j + 1;
        }
        j += 1;
    }
    out.push_str(&s[i.min(s.len())..]);
    out
}

fn is_special(c: u8) -> bool {
    matches!(c, b'*' | b'#' | b'$' | b'@' | b'!' | b'?' | b'-' | b'0'..=b'9')
}

/// Go's `getShellName`: the name after `$` and the bytes it takes.
fn shell_name(s: &str) -> (&str, usize) {
    let b = s.as_bytes();
    if b[0] == b'{' {
        if b.len() > 2 && is_special(b[1]) && b[2] == b'}' {
            return (&s[1..2], 3);
        }
        return match s[1..].find('}') {
            Some(0) => ("", 2),
            Some(k) => (&s[1..1 + k], k + 2),
            None => ("", 1),
        };
    }
    if is_special(b[0]) {
        return (&s[..1], 1);
    }
    let n = b.iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'_').count();
    (&s[..n], n)
}

/// sesh `ExpandPath`: environment variables first, then a leading `~` becomes `home`.
/// Unlike sesh, `~user/…` is left alone (sesh would produce `<home>user/…`).
pub fn expand_path(path: &str, home: &str, env: Env) -> String {
    let expanded = expand_env(path, env);
    match expanded.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{home}{rest}"),
        _ => expanded,
    }
}

/// sesh `ShortenHome`, but only at a directory boundary (sesh turns `/home/user2` into `~2`).
pub fn shorten_home(path: &str, home: &str) -> String {
    let home = home.trim_end_matches('/');
    match path.strip_prefix(home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => {
            format!("~{rest}")
        }
        _ => path.to_string(),
    }
}

/// POSIX single quoting, as sesh `shellQuote`.
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// sesh `ShellCmd` substitution for commands run through a shell (`preview_command`):
/// every `{}` becomes the shell-quoted value.
pub fn shell_substitute(cmd: &str, value: &str) -> String {
    cmd.replace("{}", &shell_quote(value))
}

/// sesh `PrepareCmd` for the `[frecency]` commands, which run without a shell: split on
/// spaces, expand each token like a path, a token equal to `{}` becomes `value` as one argument.
/// Empty tokens (double spaces) are dropped; sesh would pass them as empty arguments.
pub fn prepare_cmd(cmd: &str, value: &str, home: &str, env: Env) -> Vec<String> {
    cmd.split(' ')
        .filter(|t| !t.is_empty())
        .map(|t| match expand_path(t, home, env) {
            e if e == "{}" => value.to_string(),
            e => e,
        })
        .collect()
}

/// Parent directory of an absolute file path (`/a/b.toml` → `/a`).
pub fn parent_dir(path: &str) -> &str {
    match path.trim_end_matches('/').rfind('/') {
        Some(0) => "/",
        Some(k) => &path[..k],
        None => ".",
    }
}

/// Joins `rel` to `base` unless `rel` is absolute.
pub fn join(base: &str, rel: &str) -> String {
    if rel.starts_with('/') {
        rel.to_string()
    } else {
        format!("{}/{rel}", base.trim_end_matches('/'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> =
            pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |k| m.get(k).cloned()
    }

    #[test]
    fn expand_env_matches_go() {
        let env = env_of(&[("WORK", "/opt/work"), ("A", "x")]);
        let e = |s: &str| expand_env(s, &env);
        assert_eq!(e("/foo/bar"), "/foo/bar");
        assert_eq!(e("$WORK/app"), "/opt/work/app");
        assert_eq!(e("${WORK}/app"), "/opt/work/app");
        assert_eq!(e("$MISSING/app"), "/app");
        assert_eq!(e("a$"), "a$");
        assert_eq!(e("$/x"), "$/x");
        assert_eq!(e("${}x"), "x");
        assert_eq!(e("${A"), "A");
        assert_eq!(e("$A$A"), "xx");
        assert_eq!(e("$1"), "");
        assert_eq!(e("${A}é$A"), "xéx");
    }

    #[test]
    fn expand_path_cases_from_sesh() {
        let env = env_of(&[("WORK", "/opt/work"), ("PREFIX", "~"), ("PROJECT", "myapp")]);
        let h = "/home/user";
        assert_eq!(expand_path("/foo/bar", h, &env), "/foo/bar");
        assert_eq!(expand_path("~/projects", h, &env), "/home/user/projects");
        assert_eq!(expand_path("~", h, &env), "/home/user");
        assert_eq!(expand_path("$WORK/app", h, &env), "/opt/work/app");
        assert_eq!(expand_path("${WORK}/app", h, &env), "/opt/work/app");
        assert_eq!(expand_path("$PREFIX/sub", h, &env), "/home/user/sub");
        assert_eq!(expand_path("~/$PROJECT", h, &env), "/home/user/myapp");
        assert_eq!(expand_path("/foo/~/bar", h, &env), "/foo/~/bar");
        assert_eq!(expand_path("~other/x", h, &env), "~other/x");
    }

    #[test]
    fn shorten_home_only_at_boundary() {
        let h = "/home/user";
        assert_eq!(shorten_home("/home/user/projects", h), "~/projects");
        assert_eq!(shorten_home("/home/user", h), "~");
        assert_eq!(shorten_home("/home/user2/x", h), "/home/user2/x");
        assert_eq!(shorten_home("/var/log", h), "/var/log");
        assert_eq!(shorten_home("/home/user/x", "/home/user/"), "~/x");
        assert_eq!(shorten_home("/x", ""), "/x");
    }

    #[test]
    fn quoting_and_substitution() {
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("it's"), r"'it'\''s'");
        assert_eq!(shell_substitute("ls {} | head", "/a b"), "ls '/a b' | head");
    }

    #[test]
    fn prepare_cmd_like_sesh() {
        let env = env_of(&[]);
        assert_eq!(
            prepare_cmd("zoxide add {}", "/a b", "/h", &env),
            ["zoxide", "add", "/a b"]
        );
        assert_eq!(
            prepare_cmd("~/bin/z  query --list", "", "/h", &env),
            ["/h/bin/z", "query", "--list"]
        );
    }

    #[test]
    fn parent_and_join() {
        assert_eq!(parent_dir("/a/b/sesh.toml"), "/a/b");
        assert_eq!(parent_dir("/sesh.toml"), "/");
        assert_eq!(join("/a/b", "c.toml"), "/a/b/c.toml");
        assert_eq!(join("/a/b/", "../c.toml"), "/a/b/../c.toml");
        assert_eq!(join("/a", "/abs.toml"), "/abs.toml");
    }
}
