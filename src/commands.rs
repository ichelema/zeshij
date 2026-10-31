//! Shared by the plugin and the `zeshij` binary (`cli/`, included with `#[path]`, D35.6): no
//! dependencies, so the binary gets no plugin code and the `.wasm` no binary code.

/// The commands of the pipe payload (`<command> <args>`). The binary's subcommands are these plus
/// its local ones; a test on each side keeps the two lists equal.
#[cfg(test)]
pub const COMMANDS: [&str; 6] = ["connect", "last", "list", "mkdir", "preview", "root"];

/// Sessions the binary creates outside Zellij for one command (D35.3): never in the history, in
/// `/cache/paths`, in `list` or in the picker (P28).
pub const BRIDGE_PREFIX: &str = "zeshij-bridge-";

/// The boolean flags of sesh `connect` (`letters` = "rs") and `mkdir` ("s") in the payload,
/// also combined as cobra allows (`-rs`); the other words are the target. `-s`/`--switch` is
/// dropped: the pipe always moves the client. The bool tells whether `-r`/`--root` was there.
/// Flags first, as the binary sends them, leave the target as typed (two spaces stay two), and
/// `--` ends them, as in cobra. Flags after the target, or a `--` there, give the other words
/// joined by one space, as cobra's arguments.
pub fn without_flags(arg: &str, letters: &str) -> (bool, String) {
    fn short(w: &str) -> &str {
        match w {
            "--switch" => "s",
            "--root" => "r",
            w if w.len() > 1 && w.starts_with('-') && !w.starts_with("--") => &w[1..],
            _ => "",
        }
    }
    let is_flag = |w: &&str| !short(w).is_empty() && short(w).chars().all(|c| letters.contains(c));
    let (mut rest, mut root) = (arg.trim_start(), false);
    while let Some(w) = rest.split_whitespace().next().filter(is_flag) {
        root |= short(w).contains('r');
        rest = rest[w.len()..].trim_start();
    }
    if let Some(target) = end_of_flags(rest) {
        return (root, target.to_string());
    }
    if !rest.split_whitespace().any(|w| is_flag(&w) || w == "--") {
        return (root, rest.to_string());
    }
    let (mut words, mut ended) = (Vec::new(), false);
    for w in rest.split_whitespace() {
        match w {
            "--" if !ended => ended = true,
            w if !ended && is_flag(&w) => root |= short(w).contains('r'),
            w => words.push(w),
        }
    }
    (root, words.join(" "))
}

/// What follows a leading `--` word: the rest as it is.
fn end_of_flags(rest: &str) -> Option<&str> {
    (rest.split_whitespace().next() == Some("--")).then(|| rest[2..].trim_start())
}

/// `list` arguments and the `--format` value. `zellij pipe` sends one payload string (P19), so
/// `--format` (or `--format=`) takes the rest of it, without one pair of surrounding quotes. A
/// bare `--format` at the end stays in the arguments: cobra's "flag needs an argument".
pub fn split_format(args: &str) -> (&str, Option<&str>) {
    let at = args.match_indices("--format").map(|(i, _)| i).find(|&i| i == 0 || args[..i].ends_with(char::is_whitespace));
    let Some(i) = at else {
        return (args, None);
    };
    let rest = &args[i + "--format".len()..];
    if !(rest.starts_with(char::is_whitespace) || rest.starts_with('=')) {
        return (args, None);
    }
    let value = rest.strip_prefix('=').unwrap_or(rest).trim_start();
    let unquoted = ['"', '\''].into_iter().find_map(|q| value.strip_prefix(q)?.strip_suffix(q));
    (&args[..i], Some(unquoted.unwrap_or(value)))
}

/// The name in `preview` arguments, without sesh's `-w`/`--watch` and `--interval <d>`, which
/// change nothing here (one frame, D29.4). Leading flags keep the name as typed, as in
/// [`without_flags`].
pub fn without_preview_flags(arg: &str) -> Result<String, String> {
    const MISSING: &str = "preview: flag needs an argument: --interval";
    let with_value = |w: &str| ["--interval=", "--watch=", "-w="].iter().any(|f| w.starts_with(f));
    let mut rest = arg.trim_start();
    while let Some(w) = rest.split_whitespace().next() {
        let used = match w {
            "-w" | "--watch" => w.len(),
            w if with_value(w) => w.len(),
            "--interval" => {
                let after = rest[w.len()..].trim_start();
                let value = after.split_whitespace().next().ok_or(MISSING)?;
                rest.len() - after.len() + value.len()
            }
            _ => break,
        };
        rest = rest[used..].trim_start();
    }
    if let Some(name) = end_of_flags(rest) {
        return Ok(name.to_string());
    }
    let mut words = rest.split_whitespace();
    let (mut name, mut flagged) = (Vec::new(), false);
    while let Some(w) = words.next() {
        match w {
            "-w" | "--watch" => flagged = true,
            "--interval" => {
                words.next().ok_or(MISSING)?;
                flagged = true;
            }
            w if with_value(w) => flagged = true,
            "--" => {
                name.extend(words.by_ref());
                flagged = true;
            }
            w => name.push(w),
        }
    }
    Ok(if flagged { name.join(" ") } else { rest.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leading_flags_keep_the_target_as_typed() {
        let cases: &[(&str, &str, (bool, &str))] = &[
            ("/srv/a  b", "rs", (false, "/srv/a  b")),
            ("-r /srv/a  b", "rs", (true, "/srv/a  b")),
            ("-s -r x", "rs", (true, "x")),
            ("-rs x", "rs", (true, "x")),
            ("--switch --root x y", "rs", (true, "x y")),
            ("-s new  dir", "s", (false, "new  dir")),
            ("-r x", "s", (false, "-r x")),
            ("-x y", "rs", (false, "-x y")),
            ("proj -r", "rs", (true, "proj")),
            ("-s a  b -r", "rs", (true, "a b")),
            ("-r", "rs", (true, "")),
            ("-r -- notes -r  old", "rs", (true, "notes -r  old")),
            ("-- -weird", "rs", (false, "-weird")),
            ("-s --", "s", (false, "")),
            ("x -- y", "rs", (false, "x y")),
            ("x -r -- y", "rs", (true, "x y")),
            ("x -- -r  y", "rs", (false, "x -r y")),
        ];
        for (arg, letters, (root, target)) in cases {
            assert_eq!(without_flags(arg, letters), (*root, target.to_string()), "{arg:?} {letters}");
        }
    }

    #[test]
    fn preview_flags_are_dropped() {
        let cases: &[(&str, Result<&str, &str>)] = &[
            ("x  y", Ok("x  y")),
            ("-w --interval 1s x  y", Ok("x  y")),
            ("--watch --interval=2s -w= proj", Ok("proj")),
            ("x -w", Ok("x")),
            ("x  y --interval 1s", Ok("x y")),
            ("-w", Ok("")),
            ("-w --interval 1s -- -w  x", Ok("-w  x")),
            ("-- --interval", Ok("--interval")),
            ("x -- -w", Ok("x -w")),
            ("x -w -- --interval", Ok("x --interval")),
            ("--interval", Err("preview: flag needs an argument: --interval")),
            ("x --interval", Err("preview: flag needs an argument: --interval")),
        ];
        for (arg, want) in cases {
            assert_eq!(without_preview_flags(arg), want.map(String::from).map_err(String::from), "{arg:?}");
        }
    }
}
