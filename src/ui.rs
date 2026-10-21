//! Pure formatting helpers of the picker, ported from sesh `picker/tui.go`, `picker/confirm.go`
//! and `icon/cell.go` (memorie/reference/sesh-liste-ui.md §4.1, §6.2). The screen itself is
//! composed in `app.rs`. Output is ANSI text for a Zellij plugin pane: every function must
//! respect the column budget it is given (P8: a line wider than the pane wraps and scrolls).
//! Widths are terminal columns (`unicode-width`), escape sequences count 0.

/// Display width of `s`, ignoring escape sequences (CSI such as SGR, and OSC).
pub fn display_width(s: &str) -> usize {
    let _ = s;
    todo!("A5")
}

/// `s` cut to at most `max` columns, escape sequences kept; when something is cut the last
/// column is `…`. A wide character that does not fit is dropped (never half-printed). If the
/// result contains escape sequences it ends with `\x1b[0m`.
pub fn truncate(s: &str, max: usize) -> String {
    let _ = (s, max);
    todo!("A5")
}

/// `s` followed by spaces up to `width` columns (unchanged when already wider).
pub fn pad(s: &str, width: usize) -> String {
    let _ = (s, width);
    todo!("A5")
}

/// One line of command output made safe for the pane: SGR sequences kept, every other escape
/// or control sequence removed (cursor moves, OSC, `\r`, bell…), tabs expanded to the next
/// multiple of 8 columns.
pub fn sanitize(line: &str) -> String {
    let _ = line;
    todo!("A5")
}

/// Preview text as at most `rows` lines, each [`sanitize`]d and [`truncate`]d to `cols`
/// (sesh `tui.go:1246-1265`).
pub fn clip_lines(text: &str, rows: usize, cols: usize) -> Vec<String> {
    let _ = (text, rows, cols);
    todo!("A5")
}

/// `name` with the characters at `positions` (character indices; out of range ignored) wrapped
/// in `on` … `off`, contiguous runs coalesced (sesh `highlightMatches`, `tui.go:1311-1343`).
pub fn highlight(name: &str, positions: &[usize], on: &str, off: &str) -> String {
    let _ = (name, positions, on, off);
    todo!("A5")
}

/// Windows column of a row (sesh `tui.go:1269-1309`), plain text: as many names as fit in
/// `budget` columns, each preceded by a space, then ` +N` for the rest; "" when not even the
/// first name (or `+N`) fits. Test from sesh: `["editor","server","logs"]`, budget 14 →
/// `" editor +2"`.
pub fn windows_text(names: &[String], budget: usize) -> String {
    let _ = (names, budget);
    todo!("A5")
}

/// sesh `icon.Width`: width of a configured icon, trailing spaces excluded.
pub fn icon_width(icon: &str) -> usize {
    let _ = icon;
    todo!("A5")
}

/// sesh `Glyphs.Cell` (`icon/cell.go:55-62`): `width + 1` columns; a custom icon unstyled, else
/// the source `glyph` in SGR foreground `color` (30–37, 90–97), then spaces.
pub fn icon_cell(custom: Option<&str>, glyph: &str, color: u8, width: usize) -> String {
    let _ = (custom, glyph, color, width);
    todo!("A5")
}

/// sesh alias chip (`tui.go:258-307`): with icons `\u{E0B6}` + alias in reverse video +
/// `\u{E0B4}` + space; without `[alias] `; the first `matched` characters of the alias green.
pub fn alias_chip(alias: &str, matched: usize, icons: bool) -> String {
    let _ = (alias, matched, icons);
    todo!("A5")
}

/// sesh preview geometry (`tui.go:1030-1064`, `picker_test.go:1802-1827`): `None` below
/// `min_cols`; else `(list_cols, preview_cols)` with preview = `width * pct / 100`, raised so
/// the list never exceeds 60 columns, lowered so the list keeps at least 40.
/// Cases: (100, 60) → (40, 60); (120, 60) → (48, 72); (200, 60) → (60, 140);
/// (200, 20) → (60, 140); (120, 90) → (40, 80).
pub fn preview_split(width: usize, pct: usize, min_cols: usize) -> Option<(usize, usize)> {
    let _ = (width, pct, min_cols);
    todo!("A5")
}

/// Divider of `[tui] preview_border`: `line` `│`, `thick` `┃`, `double` `║`, `none` `None`.
pub fn border_char(kind: &str) -> Option<char> {
    let _ = kind;
    todo!("A5")
}

/// sesh confirmation dialog (`picker/confirm.go:186-273`) as lines no wider than `max_width`:
/// rounded blue box, question, name in bold, optional faint `detail`, ` Yes ` / ` No ` with the
/// focused one in reverse bold.
pub fn confirm_box(question: &str, name: &str, detail: Option<&str>, yes_focused: bool, max_width: usize) -> Vec<String> {
    let _ = (question, name, detail, yes_focused, max_width);
    todo!("A5")
}
