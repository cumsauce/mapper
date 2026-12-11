//! Which modules a generator's script can `require`, read from the sources
//! without running them, so that its cache key covers only those: an edit to a
//! module it never reaches keeps its cached results.
//!
//! A careful scan, not a Luau parser: it steps over comments and string
//! literals and looks at each `require`. A `require` whose argument is not one
//! plain string literal (`require("art/" .. name)`, `require(path)`) could
//! reach anything, so the scan gives up and the caller hashes every module.
use std::collections::{BTreeMap, BTreeSet};

/// The modules `entry` can reach through `require`, by their names in
/// `modules`, or `None` when some reachable source builds a name at run time.
/// A name required but missing from `modules` is in the set too, so that
/// adding it later changes what is reached.
pub(super) fn reachable(
    entry: &str,
    modules: &BTreeMap<String, String>,
) -> Option<BTreeSet<String>> {
    let mut seen = BTreeSet::new();
    // (name the source is required as, source); the entry has no name.
    let mut todo: Vec<(&str, &str)> = vec![("", entry)];
    while let Some((from, source)) = todo.pop() {
        for name in requires(source)? {
            let name = resolve(from, &name);
            if seen.insert(name.clone())
                && let Some((key, source)) = modules.get_key_value(&name)
            {
                todo.push((key, source));
            }
        }
    }
    Some(seen)
}

/// The name `require(name)` reaches from inside the module named `from`:
/// inside `@x/...`, a plain name is `@x/name`; a name with `@` is as written.
fn resolve(from: &str, name: &str) -> String {
    if name.starts_with('@') {
        return name.to_owned();
    }
    match from.strip_prefix('@').and_then(|rest| rest.split_once('/')) {
        Some((plugin, _)) => format!("@{plugin}/{name}"),
        None => name.to_owned(),
    }
}

/// The string literals `source` passes to `require`, or `None` when some
/// `require` is given anything else.
fn requires(source: &str) -> Option<Vec<String>> {
    let s = source.as_bytes();
    let mut found = Vec::new();
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            b'-' if s.get(i + 1) == Some(&b'-') => {
                i += 2;
                // `--[[ ... ]]` (with any `=` level) or to the end of the line.
                i = match long_bracket(s, i) {
                    Some(end) => end,
                    None => s[i..]
                        .iter()
                        .position(|&c| c == b'\n')
                        .map_or(s.len(), |n| i + n),
                };
            }
            b'"' | b'\'' | b'`' => i = quoted(s, i).map_or(s.len(), |(_, end)| end),
            b'[' => i = long_bracket(s, i).unwrap_or(i + 1),
            c if c == b'_' || c.is_ascii_alphanumeric() => {
                let start = i;
                while i < s.len() && (s[i] == b'_' || s[i].is_ascii_alphanumeric()) {
                    i += 1;
                }
                // A field such as `x.require` is not the global.
                let field = start > 0 && matches!(s[start - 1], b'.' | b':');
                if &s[start..i] == b"require" && !field {
                    let (name, end) = argument(s, i)?;
                    found.push(name);
                    i = end;
                }
            }
            _ => i += 1,
        }
    }
    Some(found)
}

/// The literal name of the call after `require` (at `i`): `("name")`,
/// `('name')` or `"name"`, and where the call ends. `None` for anything else.
fn argument(s: &[u8], i: usize) -> Option<(String, usize)> {
    let mut i = blank(s, i);
    let parens = s.get(i) == Some(&b'(');
    if parens {
        i = blank(s, i + 1);
    }
    if !matches!(s.get(i), Some(b'"' | b'\'')) {
        return None;
    }
    let (name, mut i) = quoted(s, i)?;
    // An escape could spell any name; a plain literal has none.
    let name = name.filter(|n| !n.contains('\\'))?;
    if parens {
        i = blank(s, i);
        if s.get(i) != Some(&b')') {
            return None;
        }
        i += 1;
    }
    Some((name, i))
}

/// Past spaces and newlines.
fn blank(s: &[u8], mut i: usize) -> usize {
    while i < s.len() && s[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

/// The quoted string opening at `i` (its text, escapes left as written) and
/// the index past its closing quote; `None` when it is not closed.
fn quoted(s: &[u8], i: usize) -> Option<(Option<String>, usize)> {
    let quote = s[i];
    let mut j = i + 1;
    while j < s.len() {
        match s[j] {
            b'\\' => j += 2,
            c if c == quote => {
                let text = std::str::from_utf8(&s[i + 1..j]).ok().map(str::to_owned);
                return Some((text, j + 1));
            }
            b'\n' if quote != b'`' => return None,
            _ => j += 1,
        }
    }
    None
}

/// The index past the long bracket (`[[ ... ]]`, `[==[ ... ]==]`) opening at
/// `i`, or `None` when none opens there.
fn long_bracket(s: &[u8], i: usize) -> Option<usize> {
    if s.get(i) != Some(&b'[') {
        return None;
    }
    let level = s[i + 1..].iter().take_while(|&&c| c == b'=').count();
    if s.get(i + 1 + level) != Some(&b'[') {
        return None;
    }
    let close: Vec<u8> = std::iter::once(b']')
        .chain(std::iter::repeat_n(b'=', level))
        .chain(std::iter::once(b']'))
        .collect();
    let body = i + 2 + level;
    Some(
        s[body..]
            .windows(close.len())
            .position(|w| w == close.as_slice())
            .map_or(s.len(), |n| body + n + close.len()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modules(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn set(names: &[&str]) -> Option<BTreeSet<String>> {
        Some(names.iter().map(|n| n.to_string()).collect())
    }

    #[test]
    fn follows_requires_through_modules() {
        let m = modules(&[
            ("a", "local b = require('b')"),
            ("b", "return require \"c\""),
            ("c", "return 1"),
            ("unused", "return 2"),
        ]);
        assert_eq!(
            reachable("local a = require( \"a\" )", &m),
            set(&["a", "b", "c"])
        );
    }

    #[test]
    fn plain_names_stay_in_their_plugin() {
        let m = modules(&[
            (
                "@city/road/axis",
                "local v = require('vec') local s = require('@std/vec')",
            ),
            ("@city/vec", ""),
            ("@std/vec", ""),
            ("vec", ""),
        ]);
        assert_eq!(
            reachable("require('@city/road/axis')", &m),
            set(&["@city/road/axis", "@city/vec", "@std/vec"])
        );
    }

    #[test]
    fn built_names_reach_anything() {
        let m = modules(&[("art/tree", "")]);
        assert_eq!(reachable("require('art/' .. name)", &m), None);
        assert_eq!(reachable("require(path)", &m), None);
        assert_eq!(reachable("local r = require", &m), None);
        assert_eq!(reachable("require('a\\x62')", &m), None);
    }

    #[test]
    fn comments_and_strings_are_skipped() {
        let m = modules(&[("a", ""), ("b", "")]);
        let src = "-- require(name)\n--[[ require(x) ]]\nlocal s = \"require(y)\"\n\
                   local t = [[require(z)]]\nlocal u = x.require(w)\nrequire('a')";
        assert_eq!(reachable(src, &m), set(&["a"]));
    }

    #[test]
    fn missing_modules_are_named() {
        assert_eq!(
            reachable("require('gone')", &BTreeMap::new()),
            set(&["gone"])
        );
    }
}
