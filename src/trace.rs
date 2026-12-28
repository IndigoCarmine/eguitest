//! What a script did, as it is written to a file, read and compared.
//!
//! ```text
//! ## the name of the script
//! @0
//! + Button "+1"
//! + Label "Count: 0"
//! + zoom = 1.0000
//! @4 release Primary
//! - Label "Count: 0"
//! + Label "Count: 1"
//! ~ zoom = 1.5000
//! @end 12
//! ```
//!
//! Only the frames that change something are there, with what they add, change and take away.

use std::fmt::Write as _;

use crate::seen::{Seen, is_name};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Frame {
    /// The input it was given. For the reader only: it is not compared.
    pub note: String,
    pub seen: Seen,
}

/// Frame 0 is before any input.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Trace {
    pub name: String,
    pub frames: Vec<Frame>,
}

pub(crate) fn write(traces: &[Trace]) -> String {
    let mut out = String::new();
    for Trace { name, frames } in traces {
        let _ = writeln!(out, "## {name}");
        let mut before = &Seen::default();
        for (n, Frame { note, seen }) in frames.iter().enumerate() {
            if n == 0 || seen != before {
                let _ = writeln!(out, "{}", format!("@{n} {note}").trim_end());
                for key in before.0.keys().filter(|key| !seen.0.contains_key(*key)) {
                    let _ = writeln!(out, "- {key}");
                }
                for (key, value) in &seen.0 {
                    let sign = match before.0.get(key) {
                        None => '+',
                        Some(was) if was != value => '~',
                        Some(_) => continue,
                    };
                    let _ = match value.as_str() {
                        "" => writeln!(out, "{sign} {key}"),
                        value => writeln!(out, "{sign} {key} = {value}"),
                    };
                }
            }
            before = seen;
        }
        let _ = writeln!(out, "@end {}\n", frames.len().saturating_sub(1));
    }
    out
}

pub(crate) fn read(text: &str) -> Result<Vec<Trace>, String> {
    let mut traces: Vec<Trace> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        read_line(line, &mut traces).ok_or_else(|| format!("line {} cannot be read: {line}", n + 1))?;
    }
    Ok(traces)
}

fn read_line(line: &str, traces: &mut Vec<Trace>) -> Option<()> {
    if line.trim().is_empty() {
        return Some(());
    }
    if let Some(name) = line.strip_prefix("## ") {
        traces.push(Trace { name: name.to_owned(), frames: Vec::new() });
        return Some(());
    }
    let frames = &mut traces.last_mut()?.frames;
    // The frames that are not written are as the last one.
    let fill = |frames: &mut Vec<Frame>, len: usize| {
        let seen = frames.last().map(|frame| frame.seen.clone()).unwrap_or_default();
        while frames.len() < len {
            frames.push(Frame { note: String::new(), seen: seen.clone() });
        }
    };
    if let Some(last) = line.strip_prefix("@end ") {
        fill(frames, last.trim().parse::<usize>().ok()?.checked_add(1)?);
    } else if let Some(frame) = line.strip_prefix('@') {
        let (n, note) = frame.split_once(' ').unwrap_or((frame, ""));
        let n: usize = n.parse().ok()?;
        if n < frames.len() {
            return None;
        }
        fill(frames, n + 1);
        frames.last_mut()?.note = note.to_owned();
    } else {
        let seen = &mut frames.last_mut()?.seen.0;
        let (sign, rest) = line.split_once(' ')?;
        let (key, value) = split(rest);
        match sign {
            "-" => drop(seen.remove(key)?),
            "+" | "~" => drop(seen.insert(key.to_owned(), value.to_owned())),
            _ => return None,
        }
    }
    Some(())
}

/// The key and the value: apart at the first ` = ` that is not in quotes.
fn split(line: &str) -> (&str, &str) {
    let (mut quoted, mut escaped) = (false, false);
    for (at, c) in line.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ' ' if !quoted && line[at..].starts_with(" = ") => return (&line[..at], &line[at + 3..]),
            _ => {}
        }
    }
    (line, "")
}

/// The words of a value; what is in quotes is one.
fn words(value: &str) -> Vec<&str> {
    let (mut quoted, mut escaped, mut start) = (false, false, 0);
    let mut words = Vec::new();
    for (at, c) in value.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ' ' if !quoted => {
                words.push(&value[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    words.push(&value[start..]);
    words
}

/// Whether two values are the same, word by word, numbers within `tolerance`.
fn same_value(a: &str, b: &str, tolerance: f64) -> bool {
    if a == b {
        return true;
    }
    let (a, b) = (words(a), words(b));
    a.len() == b.len()
        && a.iter().zip(&b).all(|(a, b)| {
            a == b || matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(a), Ok(b)) if (a - b).abs() <= tolerance)
        })
}

/// What is not the same, a line each. The names of widgets that have an id only if `names`.
fn differences(was: &Seen, is: &Seen, tolerance: f64, names: bool) -> Vec<String> {
    let show = |key: &str, value: &str| match value {
        "" => key.to_owned(),
        value => format!("{key} = {value}"),
    };
    let mut out = Vec::new();
    let matters = |key: &String| names || !is_name(key);
    for (key, before) in was.0.iter().filter(|(key, _)| matters(key)) {
        match is.0.get(key) {
            None => out.push(format!("- {}", show(key, before))),
            Some(now) if !same_value(before, now, tolerance) => {
                out.push(format!("- {}", show(key, before)));
                out.push(format!("+ {}", show(key, now)));
            }
            Some(_) => {}
        }
    }
    out.extend(
        is.0.iter()
            .filter(|(key, _)| matters(key) && !was.0.contains_key(*key))
            .map(|(k, v)| format!("+ {}", show(k, v))),
    );
    out
}

/// How `is` differs from `was`: the first frame that does, and whether they end alike.
pub(crate) fn compare(was: &Trace, is: &Trace, tolerance: f64, names: bool) -> Option<String> {
    /// So many lines tell what is wrong; a whole other screen need not be listed.
    const LINES: usize = 20;
    let frames = was.frames.iter().zip(&is.frames).enumerate();
    let first = frames
        .map(|(n, (was, is))| (n, &is.note, differences(&was.seen, &is.seen, tolerance, names)))
        .find(|(.., wrong)| !wrong.is_empty());
    let (was_len, is_len) = (was.frames.len(), is.frames.len());
    if first.is_none() && was_len == is_len {
        return None;
    }
    let mut out = format!("## {}\n", is.name);
    if let Some((n, note, wrong)) = first {
        let note = if note.is_empty() { String::new() } else { format!(" ({note})") };
        let _ = writeln!(out, "first differs in frame {n}{note}: - recorded, + now");
        for line in wrong.iter().take(LINES) {
            let _ = writeln!(out, "  {line}");
        }
        if wrong.len() > LINES {
            let _ = writeln!(out, "  and {} lines more", wrong.len() - LINES);
        }
        if let (Some(was), Some(is)) = (was.frames.last(), is.frames.last()) {
            let alike = differences(&was.seen, &is.seen, tolerance, names).is_empty();
            let _ = writeln!(
                out,
                "{}",
                if alike { "it ends the same: only the way there differs" } else { "it ends differently too" }
            );
        }
    }
    if was_len != is_len {
        let _ = writeln!(out, "settled after {} frames, now after {}", was_len - 1, is_len - 1);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trace(name: &str, frames: &[&[(&str, &str)]]) -> Trace {
        let frame = |values: &&[(&str, &str)]| {
            let mut seen = Seen::default();
            for (key, value) in *values {
                seen.set(key, value);
            }
            Frame { note: String::new(), seen }
        };
        Trace { name: name.to_owned(), frames: frames.iter().map(frame).collect() }
    }

    #[test]
    fn a_trace_reads_back_as_written() {
        let odd = "a \"b\" = c\\\nd";
        let traces = [
            trace("one = two", &[&[("a", "1"), (odd, odd)], &[("a", "1"), (odd, odd)], &[("a", "")], &[], &[]]),
            trace("nothing", &[&[]]),
        ];
        let text = write(&traces);
        assert_eq!(read(&text).unwrap(), traces, "{text}");
        assert_eq!(read(&text.replace('\n', "\r\n")).unwrap(), traces, "as git may check it out on Windows");
    }

    #[test]
    fn a_broken_file_is_an_error() {
        for text in ["+ a = 1", "## x\n+ a = 1", "## x\n@0\n- a", "## x\n@0\n? a", "## x\n@3\n@1", "## x\n@end y"] {
            assert!(read(text).is_err(), "{text}");
        }
    }

    #[test]
    fn numbers_have_a_tolerance_and_texts_do_not() {
        assert!(same_value("on 1.0000 2.0", "on 1.0010 2.0", 2e-3));
        assert!(!same_value("1.0000", "1.0030", 2e-3));
        assert!(!same_value("\"x 1.0000 y\"", "\"x 1.0010 y\"", 2e-3));
        assert!(!same_value("1 2", "1", 2e-3));
        assert!(same_value("NaN inf", "NaN inf", 2e-3));
        assert!(!same_value("NaN", "1", 2e-3));
    }

    #[test]
    fn another_way_to_the_same_end_is_told() {
        let was = trace("t", &[&[("a", "0")], &[("a", "1")], &[("a", "2")]]);
        let is = trace("t", &[&[("a", "0")], &[("a", "2")], &[("a", "2")]]);
        let told = compare(&was, &is, 0.0, true).unwrap();
        assert!(told.contains("frame 1") && told.contains("only the way there"), "{told}");
        assert_eq!(compare(&was, &was, 0.0, true), None);
        let short = trace("t", &[&[("a", "0")], &[("a", "1")]]);
        assert!(compare(&was, &short, 0.0, true).unwrap().contains("settled after 2 frames, now after 1"));
    }
}
