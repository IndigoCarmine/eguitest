//! Scripts to look at: every frame that is played, drawn, in a page that shows them one by one.
//!
//! What is drawn is the very harness that the test plays, not the app run once more. Without the
//! feature `replay` nothing can be drawn, and asking for it is an error.

use std::path::PathBuf;

use egui_kittest::Harness;

use crate::seen::Seen;

/// Set to a part of a script's name (or `all`), the scripts so named are drawn to a page instead
/// of being compared. It needs the feature `replay`.
pub const REPLAY_ENV_VAR: &str = "EGUITEST_REPLAY";

/// The scripts of one suite that are to be looked at.
pub(crate) struct Replay {
    wanted: String,
    #[cfg_attr(not(feature = "replay"), allow(dead_code))]
    file: PathBuf,
    names: Vec<String>,
    #[cfg(feature = "replay")]
    film: film::Film,
}

impl Replay {
    /// `suite` tells it from others: `my_app/tests/traces/ui.txt`.
    pub fn new(wanted: String, suite: &str) -> Self {
        let name = suite.trim_end_matches(".txt").replace(|c: char| !c.is_alphanumeric() && c != '-', "_");
        Self {
            wanted,
            file: directory().join(format!("{name}.html")),
            names: Vec::new(),
            #[cfg(feature = "replay")]
            film: film::Film::default(),
        }
    }

    pub fn from_env(suite: &str) -> Option<Self> {
        let wanted = std::env::var(REPLAY_ENV_VAR).ok()?;
        (!wanted.is_empty() && wanted != "0").then(|| Self::new(wanted, suite))
    }

    /// Whether the script of this name is to be drawn. The others are played all the same: a test
    /// may go on from where they end.
    pub fn begin(&mut self, script: &str) -> bool {
        self.names.push(script.to_owned());
        let wanted = self.wanted == "all" || script.to_lowercase().contains(&self.wanted.to_lowercase());
        #[cfg(feature = "replay")]
        if wanted {
            self.film.begin(script);
        }
        wanted && cfg!(feature = "replay")
    }

    /// Draw the frame that was just run, and note what changed in it. `skipped` were run before it
    /// and not recorded.
    #[cfg_attr(not(feature = "replay"), expect(unused_variables, clippy::unused_self))]
    pub fn frame<State>(
        &mut self,
        note: &str,
        skipped: usize,
        before: Option<&Seen>,
        now: &Seen,
        harness: &mut Harness<'_, State>,
    ) {
        #[cfg(feature = "replay")]
        self.film.shoot(note, skipped, before, now, harness);
    }

    /// Write the page. Always an error, so that a test which has compared nothing does not pass:
    /// it tells where the page is.
    pub fn finish(self) -> String {
        if !cfg!(feature = "replay") {
            return format!("{REPLAY_ENV_VAR} is set, but eguitest is built without the feature `replay`");
        }
        #[cfg(feature = "replay")]
        if !self.film.is_empty() {
            let page = self.film.page();
            let written = self.file.parent().map_or(Ok(()), std::fs::create_dir_all);
            return match written.and_then(|()| std::fs::write(&self.file, page)) {
                Ok(()) => format!(
                    "This is no failure of the UI: {REPLAY_ENV_VAR} is set, so nothing was compared.\n\
                     To look at in a browser, {} of {} scripts:\n{}",
                    self.film.len(),
                    self.names.len(),
                    self.file.display()
                ),
                Err(e) => format!("{}: {e}", self.file.display()),
            };
        }
        format!(
            "no script here has {:?} in its name ({REPLAY_ENV_VAR}), only:\n  {}",
            self.wanted,
            self.names.join("\n  ")
        )
    }
}

/// Beside what is built, wherever that is: `target/eguitest-replay`.
fn directory() -> PathBuf {
    let test = std::env::current_exe().unwrap_or_default();
    // target/debug/deps/test-0123.exe
    let deps = test.ancestors().find(|dir| dir.ends_with("deps"));
    let target = deps.and_then(|deps| deps.parent()?.parent()).map_or_else(|| PathBuf::from("target"), PathBuf::from);
    target.join("eguitest-replay")
}

#[cfg(feature = "replay")]
mod film {
    use std::collections::HashMap;
    use std::fmt::Write as _;

    use egui::{Event, PointerButton};
    use egui_kittest::Harness;
    use image::{ImageFormat, RgbaImage};

    use crate::seen::Seen;
    use crate::trace::changes;

    /// Lines of what changed in a frame; a whole other screen need not be listed.
    const LINES: usize = 60;

    #[derive(Default)]
    pub(super) struct Film {
        /// As PNG, each once: most scripts start alike.
        images: Vec<Vec<u8>>,
        known: HashMap<Vec<u8>, usize>,
        /// The scripts in JSON, all but the last closed.
        scripts: Vec<String>,
        frames: usize,
        /// What the next frame is painted over.
        last: Option<RgbaImage>,
    }

    impl Film {
        pub fn is_empty(&self) -> bool {
            self.scripts.is_empty()
        }

        pub fn len(&self) -> usize {
            self.scripts.len()
        }

        pub fn begin(&mut self, name: &str) {
            self.scripts.push(format!("{{\"name\":{},\"frames\":[", json(name)));
            self.frames = 0;
            self.last = None;
        }

        pub fn shoot<State>(
            &mut self,
            note: &str,
            skipped: usize,
            before: Option<&Seen>,
            now: &Seen,
            harness: &mut Harness<'_, State>,
        ) {
            let image = harness.render().unwrap_or_else(|e| panic!("the frame cannot be drawn: {e}"));
            let mut changed = before.map(|before| changes(before, now)).unwrap_or_default();
            if changed.len() > LINES {
                let more = changed.len() - LINES;
                changed.truncate(LINES);
                changed.push(format!("… {more} more"));
            }
            let input = harness.ctx.input(|i| {
                let mut buttons = Vec::new();
                for button in [PointerButton::Primary, PointerButton::Secondary, PointerButton::Middle] {
                    if i.pointer.button_down(button) {
                        buttons.push(format!("{button:?}"));
                    }
                }
                let m = i.modifiers;
                let mut held: Vec<String> = [(m.ctrl, "Ctrl"), (m.shift, "Shift"), (m.alt, "Alt"), (m.mac_cmd, "Cmd")]
                    .into_iter()
                    .filter(|(is, _)| *is)
                    .map(|(_, name)| name.to_owned())
                    .collect();
                held.extend(i.keys_down.iter().map(|key| format!("{key:?}")));
                let (mut keys, mut presses) = (Vec::new(), Vec::new());
                for event in &i.events {
                    match event {
                        Event::Key { key, pressed: true, .. } => keys.push(format!("{key:?}")),
                        Event::Text(text) => keys.push(format!("“{text}”")),
                        Event::PointerButton { pos, pressed: true, button, .. } => {
                            presses.push(format!("[{},{},{}]", pos.x, pos.y, json(&format!("{button:?}"))));
                        }
                        _ => {}
                    }
                }
                let at = i.pointer.latest_pos().map_or("null".to_owned(), |p| format!("[{},{}]", p.x, p.y));
                let list = |all: &[String]| all.iter().map(|s| json(s)).collect::<Vec<_>>().join(",");
                format!(
                    "\"at\":{at},\"buttons\":[{}],\"held\":[{}],\"keys\":[{}],\"presses\":[{}]",
                    list(&buttons),
                    list(&held),
                    list(&keys),
                    presses.join(",")
                )
            });
            let changed: Vec<_> = changed.iter().map(|line| json(line)).collect();
            let more = format!(
                "\"scale\":{},\"note\":{},\"skipped\":{skipped},{input},\"changed\":[{}]",
                harness.ctx.pixels_per_point(),
                json(note),
                changed.join(",")
            );
            self.add(image, &more);
        }

        /// A frame of this picture: only what is another than in the one before is kept.
        pub(super) fn add(&mut self, image: RgbaImage, more: &str) {
            let patch = match &self.last {
                Some(last) => different(last, &image),
                None => Some([0, 0, image.width(), image.height()]),
            };
            let patch = patch.map_or("null".to_owned(), |[x, y, w, h]| {
                let part = image::imageops::crop_imm(&image, x, y, w, h).to_image();
                let mut png = std::io::Cursor::new(Vec::new());
                part.write_to(&mut png, ImageFormat::Png).expect("a picture in memory can be written");
                let png = png.into_inner();
                let n = *self.known.entry(png).or_insert_with_key(|png| {
                    self.images.push(png.clone());
                    self.images.len() - 1
                });
                format!("[{n},{x},{y},{w},{h}]")
            });
            let script = self.scripts.last_mut().expect("a script has begun");
            let comma = if self.frames > 0 { "," } else { "" };
            let _ = write!(script, "{comma}\n{{\"patch\":{patch},{more}}}");
            self.frames += 1;
            self.last = Some(image);
        }

        pub fn page(&self) -> String {
            let images: Vec<_> = self.images.iter().map(|png| format!("\"{}\"", base64(png))).collect();
            let scripts: Vec<_> = self.scripts.iter().map(|script| format!("{script}]}}")).collect();
            let data = format!("{{\"images\":[{}],\n\"scripts\":[{}]}}", images.join(",\n"), scripts.join(",\n"));
            include_str!("replay.html").replacen("/*DATA*/null", &data, 1)
        }
    }

    /// The smallest rectangle with all that differs: x, y, width, height.
    pub(super) fn different(a: &RgbaImage, b: &RgbaImage) -> Option<[u32; 4]> {
        let (w, h) = b.dimensions();
        if a.dimensions() != (w, h) {
            return Some([0, 0, w, h]);
        }
        let row = |image: &RgbaImage, y: u32| -> Vec<[u8; 4]> { (0..w).map(|x| image.get_pixel(x, y).0).collect() };
        let bytes = w as usize * 4;
        let (mut left, mut right, mut top, mut bottom) = (w, 0, h, 0);
        for (y, (was, is)) in a.as_raw().chunks(bytes).zip(b.as_raw().chunks(bytes)).enumerate() {
            if was == is {
                continue;
            }
            let y = y as u32;
            let (was, is) = (row(a, y), row(b, y));
            let mut differ = (0..w).filter(|&x| was[x as usize] != is[x as usize]);
            let first = differ.next()?;
            left = left.min(first);
            right = right.max(differ.next_back().unwrap_or(first) + 1);
            top = top.min(y);
            bottom = y + 1;
        }
        (top < bottom).then(|| [left, top, right - left, bottom - top])
    }

    /// A string of JSON that may be put into a script of HTML.
    pub(super) fn json(text: &str) -> String {
        let mut out = String::from("\"");
        for c in text.chars() {
            match c {
                '"' | '\\' => out.extend(['\\', c]),
                c if c < ' ' || matches!(c, '<' | '\u{2028}' | '\u{2029}') => {
                    let _ = write!(out, "\\u{:04x}", c as u32);
                }
                c => out.push(c),
            }
        }
        out + "\""
    }

    pub(super) fn base64(bytes: &[u8]) -> String {
        const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
        for three in bytes.chunks(3) {
            let n = three.iter().fold(0, |n, &b| n << 8 | u32::from(b)) << (8 * (3 - three.len()));
            for digit in 0..4 {
                let is = digit <= three.len();
                out.push(if is { DIGITS[(n >> (18 - 6 * digit)) as usize & 63] as char } else { '=' });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_are_chosen_by_a_part_of_their_name() {
        let mut replay = Replay::new("Undo: M".to_owned(), "app/tests/ui.txt");
        assert_eq!(replay.begin("undo: menu"), cfg!(feature = "replay"));
        assert!(!replay.begin("undo: keys"));
        assert_eq!(Replay::new("all".to_owned(), "x").begin("anything"), cfg!(feature = "replay"));
        assert!(replay.file.ends_with("eguitest-replay/app_tests_ui.html"), "{:?}", replay.file);
    }

    #[cfg(not(feature = "replay"))]
    #[test]
    fn without_the_feature_it_is_said_what_is_missing() {
        assert!(Replay::new("x".to_owned(), "x").finish().contains("without the feature `replay`"));
    }

    #[cfg(feature = "replay")]
    #[test]
    fn a_name_that_no_script_has_tells_those_there_are() {
        let mut replay = Replay::new("x".to_owned(), "never");
        replay.begin("one");
        assert!(replay.finish().contains("\"x\" in its name (EGUITEST_REPLAY), only:\n  one"));
    }

    #[cfg(feature = "replay")]
    #[test]
    fn only_what_differs_is_kept_and_each_picture_once() {
        use image::{Rgba, RgbaImage};
        let plain = RgbaImage::from_pixel(9, 7, Rgba([1, 2, 3, 255]));
        let mut dotted = plain.clone();
        dotted.put_pixel(2, 3, Rgba([9; 4]));
        dotted.put_pixel(5, 4, Rgba([9; 4]));
        assert_eq!(film::different(&plain, &plain), None);
        assert_eq!(film::different(&plain, &dotted), Some([2, 3, 4, 2]));

        let mut film = film::Film::default();
        for name in ["a", "</script>"] {
            film.begin(name);
            film.add(plain.clone(), "\"n\":0");
            film.add(plain.clone(), "\"n\":1");
            film.add(dotted.clone(), "\"n\":2");
        }
        let page = film.page();
        assert_eq!(page.matches("{\"patch\":[0,0,0,9,7],\"n\":0}").count(), 2);
        assert_eq!(page.matches("{\"patch\":null,\"n\":1}").count(), 2);
        assert_eq!(page.matches("{\"patch\":[1,2,3,4,2],\"n\":2}").count(), 2);
        assert_eq!(page.matches("</script>").count(), 1, "a name does not end the page's script");
    }

    #[cfg(feature = "replay")]
    #[test]
    fn text_and_bytes_are_encoded() {
        assert_eq!(film::json("a\"\\\n<é"), "\"a\\\"\\\\\\u000a\\u003cé\"");
        let known = [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg==")];
        for (plain, encoded) in known {
            assert_eq!(film::base64(plain.as_bytes()), encoded);
        }
        assert_eq!(film::base64(&[0xff, 0xfe, 0xfb]), "//77");
    }
}
