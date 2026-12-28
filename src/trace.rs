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
//! A script that starts as an earlier one did says so instead: `@0 as the name of that script`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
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

/// Begins the line of a start that an earlier script has too.
const AS: &str = "@0 as ";

pub(crate) fn write(traces: &[Trace]) -> String {
    let mut out = String::new();
    let mut starts: Vec<(&str, &Seen)> = Vec::new();
    for Trace { name, frames } in traces {
        let _ = writeln!(out, "## {name}");
        let mut before = &Seen::default();
        for (n, Frame { note, seen }) in frames.iter().enumerate() {
            if n == 0 && seen.0.len() > 1 {
                if let Some((as_in, _)) = starts.iter().find(|(_, start)| *start == seen) {
                    let _ = writeln!(out, "{AS}{as_in}");
                    before = seen;
                    continue;
                }
                starts.push((name, seen));
            }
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
    if let Some(name) = line.strip_prefix(AS) {
        let (last, earlier) = traces.split_last_mut()?;
        let start = earlier.iter().find(|trace| trace.name == name)?.frames.first()?.clone();
        return last.frames.is_empty().then(|| last.frames.push(start));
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

/// Something that is not the same, and the key it is about. Another value is two lines, was and is.
struct Line {
    key: String,
    text: String,
}

/// What is not the same, a line each. The names of widgets that have an id only if `names`.
fn differences(was: &Seen, is: &Seen, tolerance: f64, names: bool) -> Vec<Line> {
    let show = |sign: char, key: &str, value: &str| match value {
        "" => format!("{sign} {key}"),
        value => format!("{sign} {key} = {value}"),
    };
    let line = |sign: char, key: &str, value: &str| Line { key: key.to_owned(), text: show(sign, key, value) };
    let mut out = Vec::new();
    let matters = |key: &String| names || !is_name(key);
    for (key, before) in was.0.iter().filter(|(key, _)| matters(key)) {
        match is.0.get(key) {
            None => out.push(line('-', key, before)),
            Some(now) if !same_value(before, now, tolerance) => {
                let text = format!("{}\n  {}", show('-', key, before), show('+', key, now));
                out.push(Line { key: key.clone(), text });
            }
            Some(_) => {}
        }
    }
    out.extend(
        is.0.iter()
            .filter(|(key, _)| matters(key) && !was.0.contains_key(*key))
            .map(|(key, value)| line('+', key, value)),
    );
    out
}

/// What changed from one frame to the next, as a trace tells it.
#[cfg(feature = "replay")]
pub(crate) fn changes(before: &Seen, now: &Seen) -> Vec<String> {
    let lines = differences(before, now, 0.0, true).into_iter();
    lines.flat_map(|line| line.text.split("\n  ").map(str::to_owned).collect::<Vec<_>>()).collect()
}

/// A line with the first frame that has it, and what that frame was given.
struct Told {
    frame: usize,
    note: String,
    line: Line,
}

/// How a script does not do as recorded.
pub(crate) struct Wrong {
    name: String,
    /// Each line once.
    lines: Vec<Told>,
    /// What still differs in the last frame.
    end: Vec<String>,
}

/// How `is` differs from `was` in any frame, or in how many there are.
pub(crate) fn compare(was: &Trace, is: &Trace, tolerance: f64, names: bool) -> Option<Wrong> {
    let mut lines = Vec::new();
    let mut known = HashSet::new();
    for (n, (was, is)) in was.frames.iter().zip(&is.frames).enumerate() {
        if was.seen == is.seen {
            continue;
        }
        for line in differences(&was.seen, &is.seen, tolerance, names) {
            if known.insert(line.text.clone()) {
                lines.push(Told { frame: n, note: is.note.clone(), line });
            }
        }
    }
    let (was_len, is_len) = (was.frames.len(), is.frames.len());
    if was_len != is_len {
        let text = format!("settled after {} frames, now after {}", was_len.max(1) - 1, is_len.max(1) - 1);
        let line = Line { key: String::new(), text };
        lines.push(Told { frame: was_len.min(is_len), note: String::new(), line });
    }
    if lines.is_empty() {
        return None;
    }
    let end = match (was.frames.last(), is.frames.last()) {
        (Some(was), Some(is)) => differences(&was.seen, &is.seen, tolerance, names),
        _ => Vec::new(),
    };
    Some(Wrong { name: is.name.clone(), lines, end: end.into_iter().map(|line| line.text).collect() })
}

/// Tell what is wrong with some of the scripts `played`. What several of them have in
/// common is told once, and apart from it what each has of its own: a button that is called
/// something else everywhere does not hide what else is wrong somewhere.
///
/// Every script is named that is wrong. Of a value that is told already, how it goes on to differ
/// is not listed, only that it does.
pub(crate) fn report(wrong: &[Wrong], played: &[Trace]) -> String {
    let mut having: HashMap<&str, Vec<usize>> = HashMap::new();
    for (script, wrong) in wrong.iter().enumerate() {
        for Told { line, .. } in &wrong.lines {
            having.entry(&line.text).or_default().push(script);
        }
    }
    // The lines that the very same scripts have, as the first of them has them.
    let mut groups: BTreeMap<&[usize], Vec<&Told>> = BTreeMap::new();
    for (script, wrong) in wrong.iter().enumerate() {
        for line in &wrong.lines {
            let scripts = &having[line.line.text.as_str()];
            if scripts[0] == script {
                groups.entry(scripts).or_default().push(line);
            }
        }
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by_key(|(scripts, _)| std::cmp::Reverse(scripts.len()));

    let mut out = String::new();
    let mut told: HashSet<(usize, &str)> = HashSet::new();
    let mut further: BTreeMap<Vec<&str>, BTreeSet<usize>> = BTreeMap::new();
    for (scripts, lines) in groups {
        let mut frames: Vec<(usize, &str, Vec<&str>)> = Vec::new();
        let mut settled = None;
        let mut again = BTreeSet::new();
        for of_frame in lines.chunk_by(|a, b| a.frame == b.frame) {
            let new = |key: &str| scripts.iter().any(|&script| !told.contains(&(script, key)));
            let (fresh, known): (Vec<&Line>, Vec<&Line>) =
                of_frame.iter().map(|told| &told.line).partition(|line| new(&line.key));
            again.extend(known.iter().map(|line| line.key.as_str()));
            for line in &fresh {
                told.extend(scripts.iter().map(|&script| (script, line.key.as_str())));
            }
            let (end, fresh): (Vec<&Line>, Vec<&Line>) = fresh.into_iter().partition(|line| line.key.is_empty());
            settled = settled.or(end.first().map(|line| line.text.as_str()));
            if !fresh.is_empty() {
                let texts = fresh.iter().map(|line| line.text.as_str()).collect();
                frames.push((of_frame[0].frame, &of_frame[0].note, texts));
            }
        }
        if frames.is_empty() && settled.is_none() {
            further.entry(again.into_iter().collect()).or_default().extend(scripts);
            continue;
        }

        let first = &wrong[scripts[0]];
        let common = scripts.len() > 1;
        if common {
            let _ = writeln!(out, "## {} of {} scripts alike", scripts.len(), played.len());
        } else {
            let _ = writeln!(out, "## {}", first.name);
        }
        tell_frames(&frames, common.then_some(first.name.as_str()), &mut out);
        if !frames.is_empty() {
            // Of one script, what it shares is told elsewhere.
            let ends = |&&script: &&usize| {
                wrong[script].end.iter().any(|text| common || having.get(text.as_str()).is_none_or(|s| s.len() == 1))
            };
            let _ = match scripts.iter().filter(ends).count() {
                0 if common || first.end.is_empty() => {
                    writeln!(out, "it ends the same: only the way there differs")
                }
                0 => writeln!(out, "it ends the same, but for what it has in common with others"),
                n if n == scripts.len() => writeln!(out, "it ends differently too"),
                n => writeln!(out, "{n} of them end differently too"),
            };
        }
        if let Some(settled) = settled {
            let _ = writeln!(out, "{settled}");
        }
        if common {
            let having: HashSet<_> = scripts.iter().map(|&script| wrong[script].name.as_str()).collect();
            let (having, not): (Vec<_>, Vec<_>) =
                played.iter().map(|trace| trace.name.as_str()).partition(|name| having.contains(name));
            // Whichever is less to read.
            let (which, names) = match not.len() {
                0 => ("in all of them", not),
                n if n < having.len() => ("in all but:", not),
                _ => ("in:", having),
            };
            let _ = writeln!(out, "{which}");
            for name in names {
                let _ = writeln!(out, "  {name}");
            }
        }
        out.push('\n');
    }
    if !further.is_empty() {
        let _ = writeln!(out, "## not listed: these differ in further values too");
        for (keys, scripts) in further {
            let names: Vec<_> = scripts.iter().map(|&script| wrong[script].name.as_str()).collect();
            let keys: Vec<_> =
                keys.iter().map(|key| if key.is_empty() { "the frames to settle" } else { key }).collect();
            let _ = writeln!(out, "  {}\n    in {}", keys.join(", "), names.join("; "));
        }
        out.push('\n');
    }
    out
}

/// The frames that differ, each with the lines that are new in it.
fn tell_frames(frames: &[(usize, &str, Vec<&str>)], of: Option<&str>, out: &mut String) {
    /// So many lines tell what is wrong in a frame; a whole other screen need not be listed.
    const LINES: usize = 20;
    const FRAMES: usize = 4;
    for (at, (n, note, lines)) in frames.iter().take(FRAMES).enumerate() {
        let note = if note.is_empty() { String::new() } else { format!(" ({note})") };
        let _ = match (at, of) {
            (0, Some(name)) => writeln!(out, "first differs in frame {n}{note} of {name}: - recorded, + now"),
            (0, None) => writeln!(out, "first differs in frame {n}{note}: - recorded, + now"),
            _ => writeln!(out, "then in frame {n}{note}:"),
        };
        for line in lines.iter().take(LINES) {
            let _ = writeln!(out, "  {line}");
        }
        if lines.len() > LINES {
            let _ = writeln!(out, "  and {} lines more", lines.len() - LINES);
        }
    }
    if frames.len() > FRAMES {
        let _ = writeln!(out, "and in {} frames more", frames.len() - FRAMES);
    }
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
        let told = |is: &Trace| compare(&was, is, 0.0, true).map(|wrong| report(&[wrong], std::slice::from_ref(is)));
        let other = told(&is).unwrap();
        assert!(other.contains("frame 1") && other.contains("only the way there"), "{other}");
        assert_eq!(told(&was), None);
        let short = trace("t", &[&[("a", "0")], &[("a", "1")]]);
        assert!(told(&short).unwrap().contains("settled after 2 frames, now after 1"));
    }

    #[test]
    fn a_start_that_several_have_is_written_once() {
        let start: &[(&str, &str)] = &[("a", "1"), ("b", "2")];
        let traces = [
            trace("one", &[start, &[("a", "2")]]),
            trace("other", &[&[("a", "1"), ("b", "3")]]),
            trace("as before", &[start, start, &[]]),
        ];
        let text = write(&traces);
        assert!(text.contains("## as before\n@0 as one\n@2\n- a\n- b\n@end 2\n"), "{text}");
        assert_eq!(text.matches("+ b = 2").count(), 1, "{text}");
        assert_eq!(read(&text).unwrap(), traces, "{text}");
        for broken in ["## x\n@0 as y", "## x\n@0 as x", "## y\n@0\n## x\n@0\n@0 as y"] {
            assert!(read(broken).is_err(), "{broken}");
        }
    }

    /// Scripts `0`, `1`.. that were all `a` and `b`, and now are as given.
    fn reported(now: &[&[&[(&str, &str)]]]) -> String {
        let start: &[(&str, &str)] = &[("a", "0"), ("b", "0")];
        let of = |(n, frames): (usize, &&[&[(&str, &str)]])| {
            let name = format!("s{n}");
            (trace(&name, &vec![start; frames.len()]), trace(&name, frames))
        };
        let (was, now): (Vec<_>, Vec<_>) = now.iter().enumerate().map(of).unzip();
        let wrong: Vec<_> = was.iter().zip(&now).filter_map(|(was, now)| compare(was, now, 0.0, true)).collect();
        report(&wrong, &now)
    }

    #[test]
    fn what_scripts_have_in_common_is_told_once_and_hides_nothing() {
        let renamed: &[(&str, &str)] = &[("A", "0"), ("b", "0")];
        let worse: &[(&str, &str)] = &[("A", "0"), ("b", "7")];
        let told =
            reported(&[&[renamed, renamed], &[renamed, worse], &[renamed, renamed], &[&[("a", "0"), ("b", "0")]]]);
        assert_eq!(told.matches("+ A = 0").count(), 1, "{told}");
        assert!(told.contains("## 3 of 4 scripts alike") && told.contains("in all but:\n  s3\n"), "{told}");
        assert!(told.contains("## s1\nfirst differs in frame 1: - recorded, + now\n  - b = 0\n  + b = 7\n"), "{told}");
    }

    #[test]
    fn a_later_difference_shows_though_the_same_scripts_have_it() {
        let renamed: &[(&str, &str)] = &[("A", "0"), ("b", "0")];
        let worse: &[(&str, &str)] = &[("A", "0"), ("b", "7")];
        let told = reported(&[&[renamed, worse], &[renamed, worse]]);
        assert!(told.contains("then in frame 1:\n  - b = 0\n  + b = 7\n"), "{told}");
    }

    #[test]
    fn a_script_that_goes_on_to_differ_in_a_value_told_already_is_named() {
        let one = |b| vec![("a", "0"), ("b", b)];
        let (first, other) = (one("1"), one("9"));
        let told = reported(&[&[&first, &first], &[&first, &other]]);
        assert!(told.contains("differ in further values too\n  b\n    in s1\n"), "{told}");
    }
}
