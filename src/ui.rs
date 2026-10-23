//! Pure formatting helpers of the picker, ported from sesh `picker/tui.go`, `picker/confirm.go`
//! and `icon/cell.go` (memorie/reference/sesh-liste-ui.md §4.1, §6.2). The screen itself is
//! composed in `app.rs`. Output is ANSI text for a Zellij plugin pane: every function must
//! respect the column budget it is given (P8: a line wider than the pane wraps and scrolls).
//! Widths are terminal columns (`unicode-width`), escape sequences count 0.

use unicode_width::UnicodeWidthChar;

const RESET: &str = "\x1b[0m";
/// sesh `maxListWidth` and `minListWidth` (`tui.go:991-1000`).
const MAX_LIST: usize = 60;
const MIN_LIST: usize = 40;
/// sesh `previewChrome` with a divider: the divider and one column of padding.
const PREVIEW_CHROME: usize = 2;
/// sesh `confirmMaxWidth`: the widest text inside the dialog.
const CONFIRM_MAX: usize = 60;

/// Terminal text is a run of escape sequences and characters.
enum Piece<'a> {
    Esc(&'a str),
    Char(char),
}

fn pieces(s: &str) -> impl Iterator<Item = Piece<'_>> {
    let mut rest = s;
    std::iter::from_fn(move || {
        let c = rest.chars().next()?;
        let len = if c == '\x1b' { esc_len(rest) } else { c.len_utf8() };
        let (head, tail) = rest.split_at_checked(len).unwrap_or((rest, ""));
        rest = tail;
        Some(if c == '\x1b' { Piece::Esc(head) } else { Piece::Char(c) })
    })
}

/// Byte length of the escape sequence at the start of `s`, which begins with ESC.
fn esc_len(s: &str) -> usize {
    let mut chars = s.char_indices().skip(1);
    match chars.next() {
        None => 1,
        // CSI: parameter and intermediate bytes, then a final byte.
        Some((_, '[')) => {
            for (i, c) in chars {
                match c {
                    '@'..='~' => return i + 1,
                    ' '..='?' => {}
                    _ => return i,
                }
            }
            s.len()
        }
        // OSC and the other strings (DCS, SOS, PM, APC) run to BEL or ST (`ESC \`); as in a
        // terminal any other ESC ends them too.
        Some((_, ']' | 'P' | 'X' | '^' | '_')) => {
            let mut esc = None;
            for (i, c) in chars {
                if let Some(at) = esc {
                    return if c == '\\' { i + 1 } else { at };
                }
                match c {
                    '\x07' => return i + 1,
                    '\x1b' => esc = Some(i),
                    _ => {}
                }
            }
            esc.unwrap_or(s.len())
        }
        // Intermediate bytes before the final one: `ESC ( B` is part of `tput sgr0`.
        Some((_, ' '..='/')) => {
            for (i, c) in chars {
                match c {
                    ' '..='/' => {}
                    '0'..='~' => return i + 1,
                    _ => return i,
                }
            }
            s.len()
        }
        Some((i, '0'..='~')) => i + 1,
        // Before a control or non-ASCII character the ESC stands alone.
        Some((i, _)) => i,
    }
}

fn is_sgr(esc: &str) -> bool {
    esc.strip_prefix("\x1b[")
        .and_then(|p| p.strip_suffix('m'))
        .is_some_and(|p| p.bytes().all(|b| b.is_ascii_digit() || b == b';' || b == b':'))
}

/// One character at a time, as Zellij's grid places them (it drops zero-width characters):
/// `⬆️` is 1 column here, 2 in lipgloss, which measures grapheme clusters.
fn char_width(c: char) -> usize {
    c.width().unwrap_or(0)
}

/// Display width of `s`, ignoring escape sequences (CSI such as SGR, and OSC).
pub fn display_width(s: &str) -> usize {
    pieces(s)
        .map(|p| match p {
            Piece::Char(c) => char_width(c),
            Piece::Esc(_) => 0,
        })
        .sum()
}

/// `s` cut to at most `max` columns, escape sequences kept; when something is cut the last
/// column is `…`. A wide character that does not fit is dropped (never half-printed). If the
/// result contains escape sequences it ends with `\x1b[0m`.
pub fn truncate(s: &str, max: usize) -> String {
    let mut out = String::new();
    if display_width(s) <= max {
        out.push_str(s);
    } else if max > 0 {
        let mut room = max - 1; // the last column is the ellipsis
        let mut cut = false;
        for p in pieces(s) {
            match p {
                Piece::Esc(e) => out.push_str(e),
                Piece::Char(_) if cut => {}
                Piece::Char(c) if char_width(c) <= room => {
                    room -= char_width(c);
                    out.push(c);
                }
                Piece::Char(_) => {
                    out.push('…');
                    cut = true;
                }
            }
        }
    }
    if out.contains('\x1b') && !out.ends_with(RESET) {
        out.push_str(RESET);
    }
    out
}

/// `s` unchanged when it fits in `max` columns, else [`truncate`]d.
fn fit(s: String, max: usize) -> String {
    if display_width(&s) <= max { s } else { truncate(&s, max) }
}

/// `s` followed by spaces up to `width` columns (unchanged when already wider).
pub fn pad(s: &str, width: usize) -> String {
    format!("{s}{}", " ".repeat(width.saturating_sub(display_width(s))))
}

/// A name (session, path, tab, message) for display: every control character, ESC included,
/// becomes `?`, one for one, so match positions stay valid and a crafted directory name cannot
/// send escape sequences (OSC 52…) through the pane.
pub fn visible(name: &str) -> String {
    name.chars().map(|c| if c.is_control() { '?' } else { c }).collect()
}

/// One line of command output made safe for the pane: SGR sequences kept, every other escape
/// or control sequence removed (cursor moves, OSC, `\r`, bell…), tabs expanded to the next
/// multiple of 8 columns.
pub fn sanitize(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut col = 0;
    for p in pieces(line) {
        match p {
            Piece::Esc(e) if is_sgr(e) => out.push_str(e),
            Piece::Esc(_) => {}
            Piece::Char('\t') => {
                let n = 8 - col % 8;
                out.push_str(&" ".repeat(n));
                col += n;
            }
            Piece::Char(c) if c.is_control() => {}
            Piece::Char(c) => {
                out.push(c);
                col += char_width(c);
            }
        }
    }
    out
}

/// Preview text as at most `rows` lines, each [`sanitize`]d and [`truncate`]d to `cols`
/// (sesh `tui.go:1246-1265`).
pub fn clip_lines(text: &str, rows: usize, cols: usize) -> Vec<String> {
    if cols == 0 {
        return Vec::new();
    }
    text.lines().take(rows).map(|l| truncate(&sanitize(l), cols)).collect()
}

/// No visible character: only spaces, control characters and escape sequences.
fn is_blank(s: &str) -> bool {
    pieces(s).all(|p| match p {
        Piece::Esc(_) => true,
        Piece::Char(c) => c.is_whitespace() || c.is_control(),
    })
}

/// A tiled terminal pane of the tab a preview draws: its id and outer geometry in the tab
/// (`PaneInfo` `pane_x`, `pane_y`, `pane_columns`, `pane_rows`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PaneBox {
    pub id: u32,
    pub x: usize,
    pub y: usize,
    pub cols: usize,
    pub rows: usize,
}

/// A tab drawn as tmux `choose-tree` draws a window: the screens of its panes (`dump-screen`
/// text) laid out in at most `rows` × `cols`, scaled down when the tab is larger, never up.
/// A box shows the last non-blank lines of its screen, [`sanitize`]d and [`truncate`]d. A box
/// that does not end the tab on the right or at the bottom gives that edge to a `│`/`─` line,
/// where Zellij draws pane boundaries: at scale 1 a box is as large as its pane's content.
pub fn thumbnail(panes: &[(PaneBox, String)], rows: usize, cols: usize) -> Vec<String> {
    let boxes = || panes.iter().map(|(b, _)| b);
    let (Some(ax), Some(ay)) = (boxes().map(|b| b.x).min(), boxes().map(|b| b.y).min()) else {
        return Vec::new();
    };
    let aw = boxes().map(|b| b.x + b.cols).max().unwrap_or(ax) - ax;
    let ah = boxes().map(|b| b.y + b.rows).max().unwrap_or(ay) - ay;
    let (w, h) = (cols.min(aw), rows.min(ah));
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let sx = |x: usize| (x - ax) * w / aw;
    let sy = |y: usize| (y - ay) * h / ah;
    let mut edge = vec![vec![false; w]; h];
    let mut text = Vec::new(); // (x, y, width, height, lines) of every box
    for (b, screen) in panes {
        let (x0, x1, y0, y1) = (sx(b.x), sx(b.x + b.cols), sy(b.y), sy(b.y + b.rows));
        let (right, bottom) = (x1 < w && x1 > x0, y1 < h && y1 > y0);
        if right {
            (y0..y1).for_each(|y| edge[y][x1 - 1] = true);
        }
        if bottom {
            (x0..x1).for_each(|x| edge[y1 - 1][x] = true);
        }
        let (iw, ih) = ((x1 - right as usize).saturating_sub(x0), (y1 - bottom as usize).saturating_sub(y0));
        let lines: Vec<&str> = screen.lines().collect();
        let end = lines.iter().rposition(|l| !is_blank(l)).map_or(0, |i| i + 1);
        let shown = lines[end.saturating_sub(ih)..end].iter().map(|l| pad(&truncate(&sanitize(l), iw), iw)).collect::<Vec<_>>();
        text.push((x0, y0, iw, ih, shown));
    }
    let on = |x: usize, y: usize| edge.get(y).and_then(|r| r.get(x)).copied().unwrap_or(false);
    (0..h)
        .map(|y| {
            let mut out = String::new();
            let mut x = 0;
            while x < w {
                if on(x, y) {
                    let up = y > 0 && on(x, y - 1);
                    let left = x > 0 && on(x - 1, y);
                    let glyph = match (up, on(x, y + 1), left, on(x + 1, y)) {
                        (true, true, true, true) => '┼',
                        (true, true, false, true) => '├',
                        (true, true, true, false) => '┤',
                        (false, true, true, true) => '┬',
                        (true, false, true, true) => '┴',
                        (false, true, false, true) => '┌',
                        (false, true, true, false) => '┐',
                        (true, false, false, true) => '└',
                        (true, false, true, false) => '┘',
                        (_, _, false, false) => '│',
                        _ => '─',
                    };
                    out.push_str(&format!("\x1b[90m{glyph}\x1b[39m"));
                    x += 1;
                } else if let Some((_, y0, iw, _, shown)) =
                    text.iter().find(|(x0, y0, iw, ih, _)| *x0 == x && *iw > 0 && (*y0..y0 + ih).contains(&y))
                {
                    match shown.get(y - y0) {
                        Some(line) => out.push_str(line),
                        None => out.push_str(&" ".repeat(*iw)),
                    }
                    x += iw;
                } else {
                    out.push(' ');
                    x += 1;
                }
            }
            out
        })
        .collect()
}

/// `name` with the characters at `positions` (character indices; out of range ignored) wrapped
/// in `on` … `off`, contiguous runs coalesced (sesh `highlightMatches`, `tui.go:1311-1343`).
pub fn highlight(name: &str, positions: &[usize], on: &str, off: &str) -> String {
    let mut hit = vec![false; name.chars().count()];
    for &p in positions {
        if let Some(h) = hit.get_mut(p) {
            *h = true;
        }
    }
    let mut out = String::with_capacity(name.len());
    let mut inside = false;
    for (c, &h) in name.chars().zip(&hit) {
        if h != inside {
            out.push_str(if h { on } else { off });
            inside = h;
        }
        out.push(c);
    }
    if inside {
        out.push_str(off);
    }
    out
}

/// Windows column of a row (sesh `tui.go:1269-1309`), plain text: as many names as fit in
/// `budget` columns, each preceded by a space, then ` +N` for the rest; "" when not even the
/// first name (or `+N`) fits. Test from sesh: `["editor","server","logs"]`, budget 14 →
/// `" editor +2"`.
pub fn windows_text(names: &[String], budget: usize) -> String {
    let label = |hidden: usize| format!(" +{hidden}");
    let mut out = String::new();
    let mut used = 0;
    let mut shown = 0;
    for (i, name) in names.iter().enumerate() {
        let entry = 1 + display_width(name);
        // Room for the label in case a later name does not fit.
        let rest = names.len() - i - 1;
        let reserve = if rest > 0 { label(rest).len() } else { 0 };
        if used + entry + reserve > budget {
            break;
        }
        out.push(' ');
        out.push_str(name);
        used += entry;
        shown += 1;
    }
    let hidden = names.len() - shown;
    if hidden > 0 && used + label(hidden).len() <= budget {
        out.push_str(&label(hidden));
    }
    out
}

/// sesh `icon.Width`: width of a configured icon, trailing spaces excluded.
pub fn icon_width(icon: &str) -> usize {
    display_width(icon.trim_end_matches(' '))
}

/// sesh `Glyphs.Cell` (`icon/cell.go:55-62`): `width + 1` columns; a custom icon unstyled, else
/// the source `glyph` in SGR foreground `color` (30–37, 90–97), then spaces.
pub fn icon_cell(custom: Option<&str>, glyph: &str, color: u8, width: usize) -> String {
    match custom.filter(|c| !c.is_empty()) {
        // Trailing spaces are the user's width override: added to the cell, not counted.
        Some(c) => format!("{c} {}", " ".repeat(width.saturating_sub(icon_width(c)))),
        None => {
            let pad = " ".repeat(width.saturating_sub(display_width(glyph)));
            match color {
                30..=37 | 90..=97 => format!("\x1b[{color}m{glyph}\x1b[39m {pad}"),
                _ => format!("{glyph} {pad}"),
            }
        }
    }
}

/// `text` in reverse video and/or green (sesh `aliasMatchColor`, ANSI 2); "" stays "".
fn chip_part(text: &str, reverse: bool, green: bool) -> String {
    match (text.is_empty(), reverse, green) {
        (true, ..) | (_, false, false) => text.to_string(),
        (_, true, false) => format!("\x1b[7m{text}\x1b[27m"),
        (_, false, true) => format!("\x1b[32m{text}\x1b[39m"),
        (_, true, true) => format!("\x1b[7;32m{text}\x1b[27;39m"),
    }
}

/// sesh alias chip (`tui.go:258-307`): with icons `\u{E0B6}` + alias in reverse video +
/// `\u{E0B4}` + space; without `[alias] `; the first `matched` characters of the alias green.
pub fn alias_chip(alias: &str, matched: usize, icons: bool) -> String {
    if alias.is_empty() {
        return String::new();
    }
    let len = alias.chars().count();
    let matched = matched.min(len);
    let split = alias.char_indices().nth(matched).map_or(alias.len(), |(i, _)| i);
    let (hit, rest) = alias.split_at(split);
    // Without a Nerd Font the half circles are tofu: brackets, reversed with the label. A cap
    // turns green with the letter beside it, so a full match reads as one block.
    let (left, right) = if icons { ("\u{E0B6}", "\u{E0B4}") } else { ("[", "]") };
    [
        chip_part(left, !icons, matched > 0),
        chip_part(hit, true, true),
        chip_part(rest, true, false),
        chip_part(right, !icons, matched == len),
    ]
    .concat()
        + " "
}

/// sesh preview geometry (`tui.go:1030-1064`, `picker_test.go:1802-1827`): `None` below
/// `min_cols`; else `(list_cols, preview_cols)` with preview = `width * pct / 100`, raised so
/// the list never exceeds 60 columns, lowered so the list keeps at least 40.
/// Cases: (100, 60) → (40, 60); (120, 60) → (48, 72); (200, 60) → (60, 140);
/// (200, 20) → (60, 140); (120, 90) → (40, 80).
/// `preview_cols` includes the divider and its padding; `None` too when no text column is left.
pub fn preview_split(width: usize, pct: usize, min_cols: usize) -> Option<(usize, usize)> {
    if width < min_cols {
        return None;
    }
    let preview = (width.saturating_mul(pct) / 100)
        .max(width.saturating_sub(MAX_LIST))
        .min(width.saturating_sub(MIN_LIST));
    // ponytail: assumes a divider, so with `preview_border = none` a 2-column pane (1 column of
    // text in sesh) is dropped; pass the border in if that ever matters.
    (preview > PREVIEW_CHROME).then_some((width - preview, preview))
}

/// Divider of `[tui] preview_border`: `line` `│`, `thick` `┃`, `double` `║`, `none` `None`.
pub fn border_char(kind: &str) -> Option<char> {
    match kind {
        "none" => None,
        "thick" => Some('┃'),
        "double" => Some('║'),
        // sesh `previewBorderStyle`: unset or unknown is a line.
        _ => Some('│'),
    }
}

/// Greedy word wrap at spaces, as lipgloss wraps a block with a width; a word wider than
/// `width` keeps a line of its own.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ').filter(|w| !w.is_empty()) {
        if !line.is_empty() && display_width(&line) + 1 + display_width(word) > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    lines.push(line);
    lines
}

/// sesh confirmation dialog (`picker/confirm.go:186-273`) as lines no wider than `max_width`:
/// rounded blue box, question, name in bold, optional faint `detail`, ` Yes ` / ` No ` with the
/// focused one in reverse bold.
pub fn confirm_box(question: &str, name: &str, detail: Option<&str>, yes_focused: bool, max_width: usize) -> Vec<String> {
    // sesh: 60 columns inside, fewer in a narrow terminal; its 40-column floor would overflow
    // the pane, so here the pane wins.
    let inner = CONFIRM_MAX.min(max_width.saturating_sub(6));
    let button = |label: &str, focused: bool| {
        if focused { format!("\x1b[7;1m{label}\x1b[27;22m") } else { format!("\x1b[2m{label}\x1b[22m") }
    };
    let mut body: Vec<String> = wrap(question, inner).iter().map(|l| truncate(l, inner)).collect();
    body.push(String::new());
    body.push(format!("\x1b[1m{}\x1b[22m", truncate(name, inner)));
    if let Some(d) = detail.filter(|d| !d.is_empty()) {
        body.push(format!("\x1b[2m{}\x1b[22m", truncate(d, inner)));
    }
    body.push(String::new());
    body.push(fit(format!("{}   {}", button(" Yes ", yes_focused), button(" No ", !yes_focused)), inner));

    let side = "\x1b[34m│\x1b[39m";
    // Border, two columns of padding, the text centered with the odd column on the right
    // (lipgloss `Align(Center)`).
    let row = |s: String| {
        let gap = inner.saturating_sub(display_width(&s));
        format!("{side}  {}{s}{}  {side}", " ".repeat(gap / 2), " ".repeat(gap - gap / 2))
    };
    let rule = "─".repeat(inner + 4);
    let mut lines = vec![format!("\x1b[34m╭{rule}╮\x1b[39m"), row(String::new())];
    lines.extend(body.into_iter().map(&row));
    lines.push(row(String::new()));
    lines.push(format!("\x1b[34m╰{rule}╯\x1b[39m"));
    lines.into_iter().map(|l| fit(l, max_width)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: &str = "\x1b[1;32m";
    const OFF: &str = "\x1b[22;39m";
    const REMOVE_Q: &str = "Do you want to remove this directory from zoxide?";

    /// Strings for the budget checks: ASCII, CJK, emoji, combining marks, SGR, OSC.
    const SAMPLES: &[&str] = &[
        "",
        "hello world",
        "日本語のテキスト",
        "a中b文c",
        "📁 🚀 ✨ folders",
        "e\u{301}te\u{301} cafe\u{301}",
        "Z\u{351}\u{34f}a\u{300}\u{301}l\u{302}go",
        "\x1b[1;31mred\x1b[0m and \x1b[32mgreen\x1b[39m",
        "\x1b]8;;https://example.com\x07link\x1b]8;;\x07 text",
        "\x1b[38;5;208m中\x1b[0m📁e\u{301}x",
    ];

    /// Visible text (sesh tests use `ansi.Strip`).
    fn strip(s: &str) -> String {
        pieces(s)
            .filter_map(|p| match p {
                Piece::Char(c) => Some(c),
                Piece::Esc(_) => None,
            })
            .collect()
    }

    /// sesh `styleOf`: the escape sequence right before `glyph`, i.e. its style.
    fn style_of<'a>(s: &'a str, glyph: &str) -> &'a str {
        let Some((before, _)) = s.split_once(glyph) else { return "" };
        before.rfind("\x1b[").map_or("", |i| &before[i..])
    }

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn display_width_ignores_escapes() {
        assert_eq!(display_width("hello"), 5);
        assert_eq!(display_width("日本語"), 6);
        assert_eq!(display_width("📁 a"), 4);
        assert_eq!(display_width("e\u{301}"), 1);
        assert_eq!(display_width("\x1b[1;31mred\x1b[0m"), 3);
        assert_eq!(display_width("\x1b]8;;http://x.y\x07link\x1b]8;;\x1b\\"), 4);
        assert_eq!(display_width("\x1b7a\x1b(Bb\x1b"), 2);
        assert_eq!(display_width("\x1b[38;5;208"), 0, "an unterminated CSI runs to the end");
        assert_eq!(display_width("a\tb\r\n"), 2, "controls are 0 columns: sanitize expands tabs");
        assert_eq!(display_width("⬆\u{FE0F}"), 1, "per character, as Zellij's grid");
    }

    #[test]
    fn truncate_cases() {
        // confirm_test.go TestTruncate
        assert_eq!(truncate("short", 10), "short");
        assert_eq!(truncate("abcdefgh", 5), "abcd…");
        assert_eq!(truncate("abc", 3), "abc");
        assert_eq!(truncate("abc", 0), "");
        assert_eq!(truncate("", 0), "");
        // A wide character that does not fit is dropped, never half-printed.
        assert_eq!(truncate("ab中文", 4), "ab…");
        assert_eq!(truncate("中文", 3), "中…");
        assert_eq!(truncate("中文", 2), "…");
        assert_eq!(truncate("📁📁", 3), "📁…");
        assert_eq!(truncate("e\u{301}e\u{301}e\u{301}", 2), "e\u{301}…");
        // Escapes are kept, also past the cut, and the result ends reset.
        assert_eq!(truncate("\x1b[31mred text here\x1b[0m", 6), "\x1b[31mred t…\x1b[0m");
        assert_eq!(truncate("\x1b[1mab\x1b[22mcd", 3), "\x1b[1mab\x1b[22m…\x1b[0m");
        assert_eq!(truncate("\x1b[31mred\x1b[39m!", 10), "\x1b[31mred\x1b[39m!\x1b[0m");
    }

    #[test]
    fn truncate_respects_budget() {
        for s in SAMPLES {
            let w = display_width(s);
            for max in 0..=w + 2 {
                let t = truncate(s, max);
                assert!(display_width(&t) <= max, "{s:?} at {max}: {t:?}");
                if w <= max {
                    assert_eq!(strip(&t), strip(s));
                } else if max > 0 {
                    assert!(strip(&t).ends_with('…'), "{s:?} at {max}: {t:?}");
                }
                assert!(!t.contains('\x1b') || t.ends_with(RESET), "{t:?}");
            }
        }
    }

    #[test]
    fn pad_fills_to_width() {
        assert_eq!(pad("ab", 5), "ab   ");
        assert_eq!(pad("中", 3), "中 ");
        assert_eq!(pad("\x1b[1mab\x1b[0m", 4), "\x1b[1mab\x1b[0m  ");
        assert_eq!(pad("abcdef", 3), "abcdef");
        for s in SAMPLES {
            for w in 0..20 {
                assert_eq!(display_width(&pad(&truncate(s, w), w)), w, "{s:?} at {w}");
            }
        }
    }

    #[test]
    fn visible_replaces_control_characters_one_for_one() {
        assert_eq!(visible("a\x1b]52;c;eA==\x07b\tc\u{9b}d"), "a?]52;c;eA==?b?c?d");
        assert_eq!(visible("plain ünï 文"), "plain ünï 文");
    }

    #[test]
    fn sanitize_keeps_only_sgr() {
        let sgr = "\x1b[31mred\x1b[0m \x1b[4:3mx\x1b[m";
        assert_eq!(sanitize(sgr), sgr);
        assert_eq!(sanitize("\x1b[2J\x1b[Hhello\x1b[10;5H\x1b[?25l\x1b[>4;2m!"), "hello!");
        assert_eq!(sanitize("\x1b]0;title\x07a\x1b]8;;http://x\x1b\\link\x1b]8;;\x1b\\"), "alink");
        assert_eq!(sanitize("\x1bPq#0;2;0;0;0\x1b\\img\x1b_Gf=100;AAAA\x1b\\"), "img");
        assert_eq!(sanitize("\x1b7a\x1b8\x1b(Bb\x1bc"), "ab");
        assert_eq!(sanitize("a\rb\x07c\x08d\x7fe\u{9b}f\n"), "abcdef");
        assert_eq!(sanitize("\x1b]0;t\x1b[31mred"), "\x1b[31mred", "an ESC ends an OSC");
        assert_eq!(sanitize("abc\x1b[12"), "abc");
        assert_eq!(sanitize("abc\x1b]0;never ends"), "abc");
        assert_eq!(sanitize("\x1bé\x1b"), "é");
        for s in SAMPLES {
            assert_eq!(strip(&sanitize(s)), strip(s), "{s:?}");
        }
    }

    #[test]
    fn sanitize_expands_tabs() {
        let sp = |n| " ".repeat(n);
        assert_eq!(sanitize("a\tb"), format!("a{}b", sp(7)));
        assert_eq!(sanitize("\tx"), format!("{}x", sp(8)));
        assert_eq!(sanitize("12345678\tx"), format!("12345678{}x", sp(8)));
        assert_eq!(sanitize("中\tx"), format!("中{}x", sp(6)));
        assert_eq!(sanitize("\x1b[1mab\x1b[0m\tc"), format!("\x1b[1mab\x1b[0m{}c", sp(6)));
    }

    #[test]
    fn arbitrary_input_keeps_the_invariants() {
        const ALPHABET: &[&str] = &[
            "\x1b", "[", "]", "\\", "\x07", "(", "P", "_", "m", ";", "3", "?", "a", " ", "\t", "\r",
            "é", "中", "📁", "\u{301}", "…", "\u{9b}",
        ];
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as usize
        };
        for _ in 0..5000 {
            let s: String = (0..next() % 24).map(|_| ALPHABET[next() % ALPHABET.len()]).collect();
            for (i, _) in s.match_indices('\x1b') {
                assert!(s[i..].is_char_boundary(esc_len(&s[i..])), "{s:?} at {i}");
            }
            let max = next() % 12;
            assert!(display_width(&truncate(&s, max)) <= max, "{s:?} at {max}");
            let clean = sanitize(&s);
            assert_eq!(sanitize(&clean), clean, "{s:?}");
            let only_sgr = pieces(&clean).all(|p| match p {
                Piece::Esc(e) => is_sgr(e),
                Piece::Char(c) => !c.is_control(),
            });
            assert!(only_sgr, "{s:?} -> {clean:?}");
            let lines = clip_lines(&s, 3, max);
            assert!(lines.len() <= 3 && lines.iter().all(|l| display_width(l) <= max), "{s:?}");
        }
    }

    #[test]
    fn clip_lines_cases_from_sesh() {
        // picker_test.go TestClipLines
        assert_eq!(clip_lines("a\nb", 5, 10), ["a", "b"]);
        assert_eq!(clip_lines("a\nb\nc", 2, 10), ["a", "b"]);
        // sesh cuts without a mark; here the cut shows `…`, as everywhere else.
        assert_eq!(clip_lines("abcdef", 1, 3), ["ab…"]);
        assert!(clip_lines("abc", 1, 0).is_empty());
        assert!(clip_lines("abc", 0, 10).is_empty());
        assert_eq!(clip_lines("a\r\nb", 2, 10), ["a", "b"]);
    }

    #[test]
    fn clip_lines_keeps_color_and_resets_each_line() {
        // picker_test.go TestClipLines_PreservesColorAndResets
        let got = clip_lines("\x1b[31mred text here\x1b[0m", 1, 6);
        assert!(got[0].contains("\x1b[31m") && got[0].ends_with("\x1b[0m"), "{got:?}");
        assert_eq!(display_width(&got[0]), 6);
        assert_eq!(clip_lines("\x1b[32mgreen\nplain", 2, 10), ["\x1b[32mgreen\x1b[0m", "plain"]);
        assert_eq!(clip_lines("\x1b[2Ja\tb\x1b]0;t\x07", 1, 20), [format!("a{}b", " ".repeat(7))]);
    }

    #[test]
    fn clip_lines_respects_budget() {
        // picker_test.go TestPreview_LongContentIsClipped
        let text = format!("{}\n", "x".repeat(400)).repeat(200);
        let lines = clip_lines(&text, 22, 57);
        assert_eq!(lines.len(), 22);
        assert!(lines.iter().all(|l| display_width(l) == 57));
        let text = SAMPLES.join("\n");
        for rows in 0..=SAMPLES.len() + 1 {
            for cols in 0..30 {
                let lines = clip_lines(&text, rows, cols);
                assert!(lines.len() <= rows);
                assert!(lines.iter().all(|l| display_width(l) <= cols), "{rows}x{cols}: {lines:?}");
            }
        }
    }

    fn pane_box(id: u32, x: usize, y: usize, cols: usize, rows: usize) -> PaneBox {
        PaneBox { id, x, y, cols, rows }
    }

    #[test]
    fn thumbnail_draws_the_tab_at_scale_one() {
        // A 4x4 pane on the left, two 3x2 panes stacked on the right; the tab starts at row 1.
        let tab = [
            (pane_box(0, 0, 1, 4, 4), "a1\na2".to_string()),
            (pane_box(1, 4, 1, 3, 2), "b1".to_string()),
            (pane_box(2, 4, 3, 3, 2), "c1\nc2\nc3\n\n".to_string()),
        ];
        let got: Vec<String> = thumbnail(&tab, 10, 10).iter().map(|l| strip(l)).collect();
        assert_eq!(got, ["a1 │b1 ", "a2 ├───", "   │c2 ", "   │c3 "], "the last non-blank lines");
        assert_eq!(thumbnail(&tab[1..2], 10, 10).iter().map(|l| strip(l)).collect::<Vec<_>>(), ["b1 ", "   "], "never enlarged");
        assert!(thumbnail(&[], 10, 10).is_empty());
        assert!(thumbnail(&tab, 0, 10).is_empty() && thumbnail(&tab, 10, 0).is_empty());
    }

    #[test]
    fn thumbnail_scales_a_large_tab_down() {
        // The tab of the 2026-10-23 report: 245x52 below the tab bar, three panes.
        let left = (0..60).map(|i| format!("L{i}")).collect::<Vec<_>>().join("\n") + "\n\n\n";
        let tab = [
            (pane_box(0, 0, 1, 123, 52), left),
            (pane_box(1, 123, 1, 122, 26), "\x1b[32mecho ciao\x1b[0m\nciao".to_string()),
            (pane_box(2, 123, 27, 122, 26), format!("ls\n{}", "x".repeat(200))),
        ];
        let lines = thumbnail(&tab, 40, 168);
        assert_eq!(lines.len(), 40);
        assert!(lines.iter().all(|l| display_width(l) == 168), "{lines:?}");
        let row = |r: usize| strip(&lines[r]).chars().collect::<Vec<_>>();
        let text = |r: usize, from: usize| row(r)[from..].iter().collect::<String>();
        // 123 of 245 columns → 84 of 168: the left box is 83 wide, its edge at column 83.
        assert!(text(0, 0).starts_with("L20 ") && text(39, 0).starts_with("L59 "), "{:?}", text(0, 0));
        assert_eq!((row(0)[83], row(19)[83], row(19)[84], row(39)[83]), ('│', '├', '─', '│'));
        assert!(text(0, 84).starts_with("echo ciao") && text(1, 84).starts_with("ciao"));
        assert!(text(20, 84).starts_with("ls") && text(21, 84).ends_with("x…"), "{:?}", text(21, 84));
        assert!(lines[0].contains("\x1b[32mecho ciao"), "colors kept: {:?}", lines[0]);
        let screens = tab.iter().zip(SAMPLES).map(|((b, _), s)| (*b, s.repeat(9))).collect::<Vec<_>>();
        for rows in [1, 2, 3, 27, 52, 99] {
            for cols in [1, 2, 3, 84, 85, 245, 500] {
                let lines = thumbnail(&screens, rows, cols);
                assert_eq!(lines.len(), rows.min(52), "{rows}x{cols}");
                assert!(lines.iter().all(|l| display_width(l) == cols.min(245)), "{rows}x{cols}: {lines:?}");
            }
        }
    }

    #[test]
    fn highlight_cases_from_sesh() {
        // picker_test.go TestHighlightMatches_*
        assert_eq!(highlight("hello", &[], ON, OFF), "hello");
        assert!(!highlight("hello", &[0, 2], ON, OFF).is_empty());
        assert_eq!(highlight("hello", &[0, 1, 3], ON, OFF), format!("{ON}he{OFF}l{ON}l{OFF}o"));
        assert_eq!(highlight("héllo", &[1, 2], ON, OFF), format!("h{ON}él{OFF}lo"));
        assert_eq!(highlight("hi", &[usize::MAX, 0, 9], ON, OFF), format!("{ON}h{OFF}i"));
        assert_eq!(highlight("abc", &[2, 1, 2], ON, OFF), format!("a{ON}bc{OFF}"));
    }

    #[test]
    fn highlight_keeps_the_width() {
        for name in SAMPLES.iter().map(|s| strip(s)) {
            let all: Vec<usize> = (0..name.chars().count()).collect();
            for positions in [&all[..], &[0, 2, 3]] {
                let h = highlight(&name, positions, ON, OFF);
                assert_eq!(display_width(&h), display_width(&name), "{name:?}");
                assert_eq!(strip(&h), name);
            }
        }
    }

    #[test]
    fn windows_text_cases_from_sesh() {
        // picker_test.go TestWindowsText (a negative budget is not representable here)
        let cases: &[(&[&str], usize, &str)] = &[
            (&[], 40, ""),
            (&["editor"], 0, ""),
            (&["editor", "server"], 40, " editor server"),
            (&["editor", "server", "logs"], 14, " editor +2"),
            (&["editorwindow"], 6, " +1"),
            (&["editorwindow"], 2, ""),
            (&["editor"], 7, " editor"),
        ];
        for &(names, budget, want) in cases {
            let got = windows_text(&strings(names), budget);
            assert_eq!(got, want, "{names:?} in {budget}");
            assert!(display_width(&got) <= budget);
        }
        // Wide characters count 2: " 日本" (5) + " +1" (3) is the whole budget.
        assert_eq!(windows_text(&strings(&["日本", "📁📁"]), 8), " 日本 +1");
        assert_eq!(windows_text(&strings(&["日本", "📁📁"]), 7), " +2");
    }

    #[test]
    fn windows_text_respects_budget() {
        let names = strings(SAMPLES);
        for budget in 0..120 {
            assert!(display_width(&windows_text(&names, budget)) <= budget, "{budget}");
        }
    }

    #[test]
    fn composed_row_fits_the_list() {
        // TestView_ShowWindows_RowsFitContentWidth, TestView_CustomIcon_RowsFitContentWidth,
        // TestView_AliasChip_RowsFitContentWidth: the windows get what the row leaves.
        let tabs = strings(&[
            "editor", "server", "logs", "database", "tests", "docs", "shell", "migrations", "worker",
            "queue", "metrics",
        ]);
        for (icon, alias) in [(None, ""), (Some("📓"), ""), (None, "sh"), (Some("📓"), "日本")] {
            let cell = icon_cell(icon, "\u{EBC8}", 34, 2);
            let head = format!("  {cell}{}{}", alias_chip(alias, 0, true), highlight("sesh", &[0], ON, OFF));
            let windows = windows_text(&tabs, 60 - display_width(&head));
            assert!(display_width(&format!("{head}{windows}")) <= 60, "{head:?}{windows:?}");
            assert!(windows.contains('+'), "elided windows are summarized as +N");
        }
    }

    #[test]
    fn icon_width_cases_from_sesh() {
        // icon_test.go TestColumnWidth_SourceIcons, icons_test.go TestIconColWidth
        assert_eq!(icon_width("\u{EBC8}"), 1, "the source glyphs need one cell");
        assert_eq!(icon_width("\u{E627}"), 1, "a nerd font glyph keeps the column");
        assert_eq!(icon_width("📁"), 2);
        assert_eq!(icon_width("📓"), 2);
        assert_eq!(icon_width("🏠"), 2);
        assert_eq!(icon_width("ab  "), 2, "trailing spaces are not counted");
        assert_eq!(icon_width(""), 0);
        assert_eq!(icon_width("⬆\u{FE0F} "), 1, "lipgloss says 2: Zellij draws one column");
    }

    #[test]
    fn icon_cell_cases_from_sesh() {
        // icon_test.go TestAddIcon_ConfiguredColor
        assert_eq!(icon_cell(None, "T", 31, 1) + "dotfiles", "\x1b[31mT\x1b[39m dotfiles");
        // picker_test.go TestView_CustomIcon*
        assert_eq!(icon_cell(Some("📓"), "\u{EBC8}", 34, 2) + "notes", "📓 notes");
        assert_eq!(icon_cell(Some(""), "T", 31, 1), "\x1b[31mT\x1b[39m ", "an empty icon is none");
        let w = |custom| display_width(&icon_cell(custom, "\u{EBC8}", 34, 2));
        assert_eq!(w(Some("📓")), 3, "a wide icon does not push its name");
        assert_eq!(w(None), 3);
        assert_eq!(w(Some("⬆\u{FE0F} ")), w(Some("📓")) + 1, "the trailing space widens that cell");
        assert_eq!(icon_cell(None, "x", 7, 1), "x ", "not a foreground color: unstyled");
    }

    #[test]
    fn icon_cell_respects_budget() {
        let icons = ["\u{EBC8}", "📁", "e\u{301}", "中", "a"];
        let width = icons.iter().map(|i| icon_width(i)).max().unwrap_or(1);
        for icon in icons {
            assert_eq!(display_width(&icon_cell(Some(icon), "\u{EBC8}", 34, width)), width + 1);
            assert_eq!(display_width(&icon_cell(None, icon, 90, width)), width + 1);
        }
    }

    #[test]
    fn alias_chip_cases_from_sesh() {
        // picker_test.go TestAliasChip
        let chip = alias_chip("wp", 0, true);
        assert!(chip.contains("wp") && chip.contains('\u{E0B6}') && chip.contains('\u{E0B4}'));
        assert!(chip.contains("\x1b[7m"), "the label is inverted to stay legible");
        assert_eq!(alias_chip("", 0, true), "", "no alias, no chip");
        let plain = alias_chip("wp", 0, false);
        assert!(strip(&plain).contains("[wp]") && plain.contains("\x1b[7m"));
        assert!(!plain.contains('\u{E0B6}'), "nerd font glyphs only with icons");
        // TestAliasChip_HighlightsMatchedPrefix
        assert_ne!(alias_chip("wp", 0, false), alias_chip("wp", 1, false));
        assert_eq!(strip(&alias_chip("wp", 1, false)), "[wp] ");
        assert_eq!(alias_chip("wp", 2, false), alias_chip("wp", 99, false));
        assert!(alias_chip("wp", 1, true).contains("\x1b[7;32mw\x1b[27;39m\x1b[7mp"));
        // TestAliasChip_HighlightsCaps
        assert_ne!(alias_chip("wp", 0, true), alias_chip("wp", 1, true));
        let (partial, full) = (alias_chip("wp", 1, true), alias_chip("wp", 2, true));
        assert_eq!(full.matches('\u{E0B4}').count(), 1);
        assert_ne!(style_of(&partial, "\u{E0B4}"), style_of(&full, "\u{E0B4}"));
        assert_eq!(style_of(&partial, "\u{E0B6}"), style_of(&full, "\u{E0B6}"));
        assert_eq!(strip(&alias_chip("wp", 2, false)), "[wp] ");
        assert_ne!(style_of(&alias_chip("wp", 0, false), "]"), style_of(&alias_chip("wp", 2, false), "]"));
        // TestView_AliasChip
        let row = |alias, name| format!("{}{name}", strip(&alias_chip(alias, 0, false)));
        assert_eq!(row("wp", "my-project"), "[wp] my-project");
        assert_eq!(row("dot", "dotfiles"), "[dot] dotfiles");
    }

    #[test]
    fn alias_chip_width() {
        for alias in ["wp", "日本", "📁x", "e\u{301}t"] {
            for matched in 0..=alias.chars().count() + 1 {
                for icons in [true, false] {
                    let chip = alias_chip(alias, matched, icons);
                    assert_eq!(display_width(&chip), display_width(alias) + 3, "{alias:?} {matched}");
                }
            }
        }
    }

    #[test]
    fn preview_split_cases_from_sesh() {
        // picker_test.go TestPreview_SplitWidths: (width, pct) → (list, preview)
        for (width, pct, list, preview) in
            [(100, 60, 40, 60), (120, 60, 48, 72), (200, 60, 60, 140), (200, 20, 60, 140), (120, 90, 40, 80)]
        {
            assert_eq!(preview_split(width, pct, 100), Some((list, preview)), "{width} {pct}");
        }
        // TestPreview_NarrowTerminalFallsBackToListOnly
        assert_eq!(preview_split(99, 60, 100), None);
        assert!(preview_split(120, 60, 100).is_some());
        // sesh `cols <= previewChrome()`: no room for the divider, the padding and one column.
        assert_eq!(preview_split(42, 60, 0), None);
        assert_eq!(preview_split(43, 60, 0), Some((40, 3)));
        assert_eq!(preview_split(30, 60, 0), None);
    }

    #[test]
    fn preview_split_respects_budget() {
        for width in 0..=300 {
            for pct in [0, 10, 20, 60, 90, 100, 1000] {
                if let Some((list, preview)) = preview_split(width, pct, 0) {
                    assert_eq!(list + preview, width, "{width} {pct}");
                    assert!((MIN_LIST..=MAX_LIST).contains(&list), "{width} {pct}");
                    assert!(preview > PREVIEW_CHROME);
                }
            }
        }
    }

    #[test]
    fn border_chars() {
        // picker_test.go TestPreview_BorderStyles, TestPreviewBorder_Resolution
        assert_eq!(border_char("line"), Some('│'));
        assert_eq!(border_char("thick"), Some('┃'));
        assert_eq!(border_char("double"), Some('║'));
        assert_eq!(border_char("none"), None);
        assert_eq!(border_char(""), Some('│'), "unset draws a line");
        assert_eq!(border_char("squiggly"), Some('│'), "unknown falls back to the default");
    }

    #[test]
    fn confirm_box_shows_prompt_name_and_buttons() {
        // confirm_test.go TestConfirmView_ShowsThePromptAndButtons (80 columns)
        let lines = confirm_box(REMOVE_Q, "~/code/app", Some("/home/user/code/app"), true, 80);
        let text = lines.iter().map(|l| strip(l)).collect::<Vec<_>>().join("\n");
        for part in [REMOVE_Q, "~/code/app", "/home/user/code/app", " Yes ", " No "] {
            assert!(text.contains(part), "{part:?} in\n{text}");
        }
        assert_eq!(lines.len(), 10);
        assert!(lines.iter().all(|l| display_width(l) == 66), "60 inside, border and padding");
        assert!(lines[0].starts_with("\x1b[34m╭") && lines[9].starts_with("\x1b[34m╰"));
        assert_eq!(strip(&lines[1]), format!("│{}│", " ".repeat(64)));
        // TestConfirmView_AsksAboutKillingOnATmuxRow: a kill shows no path
        let kill = confirm_box("Do you want to kill this session?", "my-project", None, true, 80);
        let text = kill.iter().map(|l| strip(l)).collect::<String>();
        assert!(text.contains("Do you want to kill this session?") && !text.contains("/home"));
        assert_eq!(kill.len(), 9);
        assert_eq!(confirm_box("Q?", "n", Some(""), true, 80).len(), 9, "an empty detail is none");
    }

    #[test]
    fn confirm_box_styles() {
        let yes = confirm_box("Q?", "name", Some("detail"), true, 80).concat();
        assert!(yes.contains("\x1b[1mname\x1b[22m"), "name in bold");
        assert!(yes.contains("\x1b[2mdetail\x1b[22m"), "detail faint");
        assert_eq!(style_of(&yes, " Yes "), "\x1b[7;1m", "focused: reverse and bold");
        assert_eq!(style_of(&yes, " No "), "\x1b[2m", "blurred: faint");
        let no = confirm_box("Q?", "name", None, false, 80).concat();
        assert_eq!(style_of(&no, " Yes "), "\x1b[2m");
        assert_eq!(style_of(&no, " No "), "\x1b[7;1m");
        let line = &confirm_box("Q?", "ab", None, true, 13)[4];
        // Inner 7: padding 2, then the 5 free columns split 2 left, 3 right.
        assert_eq!(strip(line), format!("│{}ab{}│", " ".repeat(4), " ".repeat(5)));
    }

    #[test]
    fn confirm_box_wraps_and_fits_narrow_panes() {
        let lines = confirm_box(REMOVE_Q, "~/code/app", None, true, 30);
        assert!(lines.iter().all(|l| display_width(l) == 30));
        let rows: Vec<String> = lines.iter().map(|l| strip(l).trim_matches(['│', ' ']).to_string()).collect();
        assert_eq!(rows[2..5], ["Do you want to remove", "this directory from", "zoxide?"]);
        let long = confirm_box(REMOVE_Q, &"x".repeat(100), None, true, 80);
        assert!(long.iter().any(|l| strip(l).contains(&format!("{}…", "x".repeat(59)))), "{long:?}");
    }

    #[test]
    fn confirm_box_respects_budget() {
        for name in SAMPLES {
            for max in 0..=80 {
                for line in confirm_box(REMOVE_Q, name, Some(name), max % 2 == 0, max) {
                    assert!(display_width(&line) <= max, "{name:?} at {max}: {line:?}");
                }
            }
        }
    }
}
