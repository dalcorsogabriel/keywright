//! Any panic ends the program (a hook that does not answer would hold the
//! whole keyboard), so nothing typed, copied, received or found in a file
//! may cause one. Every reader of foreign text and bytes gets a few
//! thousand made-up inputs, always the same ones.

use keywright_core::*;

/// A small generator with a fixed start: a failure can be repeated.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % below as u64) as usize
    }
}

/// Pieces that mean something to one reader or another.
const PIECES: &[&str] = &[
    "",
    " ",
    "\t",
    "\n",
    "\r\n",
    "\0",
    "\"",
    "'",
    "\\",
    "/",
    ":",
    ";",
    ",",
    ".",
    "..",
    "-",
    "--",
    "+",
    "*",
    "(",
    ")",
    "[",
    "]",
    "[[",
    "]]",
    "{",
    "}",
    "{{",
    "}}",
    "{{clipboard}}",
    "{{date:",
    "{{date:%Y-%m-%d",
    "$|$",
    "%",
    "%%",
    "=",
    "#",
    "@",
    "|",
    "<",
    ">",
    "&",
    "0",
    "1",
    "9",
    "00",
    "255",
    "256",
    "65535",
    "65536",
    "4294967296",
    "99999999999999999999",
    "-1",
    "1e999",
    "0x",
    "ç",
    "ã",
    "É",
    "ß",
    "İ",
    "ﬁ",
    "你好",
    "👩‍💻",
    "\u{301}",
    "\u{202e}",
    "\u{feff}",
    "a",
    "Z",
    "hyper",
    "Hyper+",
    "ctrl+alt+",
    "shift",
    "caps",
    "win",
    "f24",
    "f25",
    "https://",
    "http://[",
    "example.com",
    ".example.com",
    "xn--",
    "192.168.1.10",
    "/24",
    "/33",
    "::1",
    "fe80::1%12",
    "ping",
    "port ",
    "route ",
    "dns ",
    "GB82WEST12345698765432",
    "4111 1111 1111 1111",
    "-----BEGIN PRIVATE KEY-----",
    "eyJ",
    "sk-",
    "#2dd4bf",
    "#fff",
    "KW1;",
    "nav=",
    "acc=#",
    "matches:\n",
    "  - trigger: ",
    "    replace: |\n",
    "    vars:\n",
    "schema_version = 1\n",
    "[general]\n",
    "[home]\nblocks = [",
    "[[snippets]]\n",
    "trigger = \"",
    "true",
    "null",
    "{\"version\":",
    "\"0.7.1\"",
    "true false",
    "sin",
    "sqrt(",
    "pi",
    "^",
    "a\tb\tc\n",
    "1. ",
    "internet",
    "-sound",
    "pc:wide",
    "center",
    "grid",
    "3x2",
    "0x0",
];

fn text(d: &mut Dice) -> String {
    let n = d.roll(9);
    let mut s = String::new();
    for _ in 0..n {
        match d.roll(12) {
            0 => s.push(char::from_u32(d.roll(0x3000) as u32).unwrap_or('x')),
            1 => s.extend(std::iter::repeat_n('a', d.roll(80))),
            _ => s.push_str(PIECES[d.roll(PIECES.len())]),
        }
    }
    s
}

#[test]
fn text_from_anywhere() {
    std::thread::scope(|s| {
        for seed in 1..=4 {
            s.spawn(move || read_texts(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed)));
        }
    });
}

fn read_texts(seed: u64) {
    let mut d = Dice(seed);
    let default = settings::Settings::default();
    for turn in 0..1500 {
        let t = text(&mut d);
        let t = t.as_str();
        let u = text(&mut d);

        let _ = accents::Cycle::default().press(&default.keyboard.accent_map, t, false);
        let _ = (actions::find(t), actions::split(t));
        let _ = actions::label(t, i18n::Lang::Pt, |_| None);
        let _ = actions::acts_behind_popup(t);
        let _ = calc::eval(t).map(calc::format);
        let _ = cli::parse(["keywright".to_string(), t.to_string(), u.clone()]);
        let _ = cli::is_setup_file(t);

        let _ = (clip::special(t), clip::sensitive(t), clip::file_name(t));
        let _ = clip::sensitive_inside(t);
        let mut h = clip::History::default();
        for c in [
            clip::Content::Text(t.into()),
            clip::Content::Files(vec![t.into(), u.clone()]),
        ] {
            let _ = c.summary();
            h.push(c, d.roll(100) as u64, Some(u.clone()), d.roll(3));
        }
        let _: Vec<_> = h.view(&u, None).iter().map(|i| i.title()).collect();

        let _ = dns::parse_servers(t);
        let _ = (dns::servers(t, &[]), dns::label(t, true));
        let _ = dnsq::query(1, t, dnsq::Kind::A);
        let _ = find::typed_in(t, &u);
        // It compares with every setting there is, so not every time.
        if turn % 25 == 0 {
            let _ = find::find(t).commands.len();
        }
        let _ = find::at(t);
        let _ = fuzzy::rank(t, &[u.as_str(), t], |s| s);
        let _ = home::write(&home::read(&[t.to_string(), u.clone()]));
        let _ = (i18n::known(t, true), i18n::Lang::from_tag(t));
        let _ = (ipc::Request::parse(t).is_ok(), ipc::Response::parse(t));

        let _ = keyboard::Chord::parse(t).map(|c| c.label());
        let _ = (keyboard::key_label(t), keyboard::reserved(t));
        let _ = keyboard::validate_remap(t, &u);
        let _ = (look::parse_hex(t), look::LookCfg::from_code(t));
        let _ = (look::style_name(t), look::free_name(t, &[]));
        let _ = macros::WaitWindow::new(t, &u, 1).map(|w| w.matches(&u, t));
        let _ = ocr::parse_area(t);
        let _ = ocr::join(&[t.to_string(), u.clone()], false);
        let _ = place::Places::from_toml(t);
        let _ = (profiles::file_name(t), profiles::names([u.clone()]));
        let _ = (route::owner_number(t), route::owner_name(t));
        let _ = settings::Settings::from_toml(t).map(|s| s.to_toml());

        let _ = snippets::SnippetFile::from_toml(t);
        let _ = snippets::import_espanso(t);
        let _ = snippets::format_date(t, 2026, 12, 31);
        let list = [snippets::Snippet::new(t, &u)];
        let _ = snippets::find(&list, &u);

        let _ = (text::title_case(t), text::sentence_case(t), text::stats(t));
        for name in text::TRANSFORMS {
            let _ = text::transform(name, t);
        }
        for f in text::paste_as_options(t) {
            let _ = text::paste_as(f, t);
        }
        for f in ["table_markdown", "table_csv", "bullets", "numbered"] {
            let _ = text::paste_as(f, t);
        }

        let _ = tools::parse(t).map(|x| x.title(true));
        let _ = (tools::host_port(t), tools::web(t), tools::host(t));
        let _ = tools::ports(t, 100);
        let _ = tools::subnet(t).map(|s| s.lines(true));
        let _ = update::Version::parse(t);
        let _ = update::published(t, &u).is_ok();
        let _ = update::newest(t, "0.7.1", true).is_ok();
        let _ = update::sum_for(t, &u);
        let _ = usage::counted_id(t);
        let _ = watch::target(t);
        let work = zones::Rect::new(0, 0, 1366, 728);
        let _ = (zones::layout(t, work, 8), zones::parse_grid(t));
    }
}

#[test]
fn settings_with_strange_values() {
    // Any single value of the file replaced by something else: it is either
    // refused or brought back into its limits.
    let whole = settings::Settings::default().to_toml();
    let lines: Vec<&str> = whole.lines().collect();
    let mut accepted = 0;
    for (i, line) in lines.iter().enumerate() {
        let Some((key, _)) = line.split_once(" = ") else {
            continue;
        };
        for v in [
            "0",
            "-1",
            "4294967295",
            "1e30",
            "nan",
            "\"\"",
            "\"👩‍💻\"",
            "[]",
            "[\"\"]",
            "true",
        ] {
            let mut file = lines.clone();
            let line = format!("{key} = {v}");
            file[i] = &line;
            if let Ok(s) = settings::Settings::from_toml(&file.join("\n")) {
                accepted += 1;
                let again = settings::Settings::from_toml(&s.to_toml());
                assert_eq!(again.as_ref(), Ok(&s), "{line} does not settle");
                let _ = keyboard::keys_toml(&s.keyboard, &s.shortcuts);
                let _ = home::read(&s.home.blocks);
            }
        }
    }
    assert!(accepted > 100, "{accepted}");
}

#[test]
fn bytes_from_anywhere() {
    let mut d = Dice(0xD1B5_4A32_D192_ED03);
    let v = vault::Vault::new(&[7; 32]);
    let sealed = v.seal(b"[]").unwrap();
    let question = dnsq::query(0x1234, "example.com", dnsq::Kind::Mx).unwrap();
    for _ in 0..20_000 {
        let mut b: Vec<u8> = match d.roll(3) {
            0 => sealed.clone(),
            1 => question.clone(),
            _ => (0..d.roll(120)).map(|_| d.roll(256) as u8).collect(),
        };
        for _ in 0..d.roll(6) {
            if !b.is_empty() {
                let i = d.roll(b.len());
                b[i] = d.roll(256) as u8;
            }
        }
        // An answer, not a question, or the reader stops at once.
        if d.roll(2) == 0 && b.len() > 12 {
            b[..12].copy_from_slice(&[0x12, 0x34, 0x81, 0x80, 0, 1, 0, 3, 0, 1, 0, 1]);
        }
        b.truncate(d.roll(b.len() + 1));
        let _ = dnsq::parse(&b, 0x1234);
        let _ = v.open(&b);
        let _ = files::decode(&b);
    }
}
