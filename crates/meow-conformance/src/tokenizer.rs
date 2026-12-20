//! M7: the html5lib *tokenizer* suite through html5ever's own `Tokenizer` (D51).
//!
//! `lib.rs` measures the tree the browser builds; this module measures the token stream on the same
//! corpus's tokenizer half — the `tokenizer/*.test` JSON files of the html5lib-tests clone pinned at
//! `c5495c5` (D14 recorded that tree construction moved out of html5lib-tests to WPT and the
//! tokenizer's 6824 cases stayed behind). Each case feeds its `input` to `Tokenizer` in each of its
//! `initialStates` (`Data state` when it names none), sets the case's `lastStartTag` so the
//! "appropriate end tag" rules apply, and compares the resulting token list with the case's `output`.
//!
//! Three shortcuts, all recorded in `docs/DECISIONS.md`:
//! * Parse errors are not compared. The corpus lists them as `code`/`line`/`col` in a separate
//!   `errors` field, the tokenizer reports them as `ParseError` tokens with wording of its own, and no
//!   table mapping the two is worth its size here: a case counts as passed on its tokens alone.
//! * The tree builder is not emulated. It answers a start tag with `TokenSinkResult::RawData` in
//!   production, but the corpus states each raw-text case's `initialStates` explicitly, so the
//!   tokenizer's own `initial_state` and `last_start_tag_name` cover it: measured with the switch
//!   emulated and without, the same 31 cases fail.
//! * A lone surrogate in a JSON string becomes U+FFFD: a Rust `String` cannot hold one, and both the
//!   input and the expectation go through the same mapping, so the pair still compares equal.
//!
//! The checked-in `tokenizer-expected-failures.txt` works like the tree suite's list: the check fails on
//! a case that passes now but is listed, and on one that fails without being listed, so the passing
//! count can only go up when the list is deliberately updated.

use std::cell::RefCell;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::path::PathBuf;

use html5ever::TokenizerResult;
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::{RawKind, State};
use html5ever::tokenizer::{
    BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};

/// Override the vendored html5lib-tests tokenizer directory (R19: no network, local files only).
pub const ENV_DIR: &str = "MEOW_HTML5LIB_TOKENIZER_DIR";
/// Default location of the html5lib-tests clone in this checkout's `ref/` (gitignored), the tree D14 counted.
/// Relative to the crate (P2-6), like the tree-construction default.
pub const DEFAULT_DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../ref/html5lib-tests/tokenizer"
);
/// The clone's revision.
pub const REVISION: &str = "c5495c5";
/// Every case the 14 `.test` files hold at that revision.
pub const EXPECTED_CASES: usize = 6824;

/// Where the `.test` files are read from: the env var, else the gitignored clone.
pub fn tokenizer_dir() -> PathBuf {
    std::env::var_os(ENV_DIR).map_or_else(|| PathBuf::from(DEFAULT_DIR), PathBuf::from)
}

// --- a JSON reader for the corpus's shape -------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(members) => members.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(s) => Some(s),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }
}

/// A strict, dependency-free reader for the subset of JSON the corpus uses. It exists because the
/// corpus is the only JSON this crate ever reads and a parser dependency for one file format is a
/// dependency the project would have to justify and pin (CONTRIBUTING.md).
///
/// It holds the document as a `&str`, so a multi-byte character is one `chars().next()` from `at`.
/// The bytes it scans come from `text.as_bytes()`: validating `&bytes[at..]` as UTF-8 for every raw
/// non-ASCII character re-read the whole tail each time, which is quadratic on a corpus string that
/// is mostly non-ASCII.
struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn parse(text: &'a str) -> Result<Json, String> {
        let mut reader = Reader { text, at: 0 };
        let value = reader.value()?;
        reader.space();
        if reader.at != reader.text.len() {
            return Err(format!("trailing text at byte {}", reader.at));
        }
        Ok(value)
    }

    fn here(&self) -> String {
        format!("byte {}", self.at)
    }

    fn space(&mut self) {
        while self
            .text
            .as_bytes()
            .get(self.at)
            .is_some_and(|b| b.is_ascii_whitespace())
        {
            self.at += 1;
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        self.space();
        match self.text.as_bytes().get(self.at) {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => self.string().map(Json::String),
            Some(b't') => self.literal("true", Json::Bool(true)),
            Some(b'f') => self.literal("false", Json::Bool(false)),
            Some(b'n') => self.literal("null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(_) => Err(format!("unexpected value at {}", self.here())),
            None => Err("unexpected end of input".to_owned()),
        }
    }

    fn literal(&mut self, word: &str, value: Json) -> Result<Json, String> {
        if self.text.as_bytes()[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(value)
        } else {
            Err(format!("expected {word} at {}", self.here()))
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.at += 1; // `{`
        let mut members = Vec::new();
        loop {
            self.space();
            if self.text.as_bytes().get(self.at) == Some(&b'}') {
                self.at += 1;
                return Ok(Json::Object(members));
            }
            let key = self.string()?;
            self.space();
            if self.text.as_bytes().get(self.at) != Some(&b':') {
                return Err(format!("expected `:` at {}", self.here()));
            }
            self.at += 1;
            members.push((key, self.value()?));
            self.space();
            match self.text.as_bytes().get(self.at) {
                Some(b',') => self.at += 1,
                Some(b'}') => {
                    self.at += 1;
                    return Ok(Json::Object(members));
                }
                _ => return Err(format!("expected `,` or `}}` at {}", self.here())),
            }
        }
    }

    fn array(&mut self) -> Result<Json, String> {
        self.at += 1; // `[`
        let mut items = Vec::new();
        loop {
            self.space();
            if self.text.as_bytes().get(self.at) == Some(&b']') {
                self.at += 1;
                return Ok(Json::Array(items));
            }
            items.push(self.value()?);
            self.space();
            match self.text.as_bytes().get(self.at) {
                Some(b',') => self.at += 1,
                Some(b']') => {
                    self.at += 1;
                    return Ok(Json::Array(items));
                }
                _ => return Err(format!("expected `,` or `]` at {}", self.here())),
            }
        }
    }

    /// A JSON string, with `\uXXXX` surrogate pairs combined. A lone surrogate becomes U+FFFD, the
    /// only character a Rust `String` can hold for it.
    fn string(&mut self) -> Result<String, String> {
        if self.text.as_bytes().get(self.at) != Some(&b'"') {
            return Err(format!("expected a string at {}", self.here()));
        }
        self.at += 1;
        let mut out = String::new();
        loop {
            let byte = *self
                .text
                .as_bytes()
                .get(self.at)
                .ok_or_else(|| "unterminated string".to_owned())?;
            match byte {
                b'"' => {
                    self.at += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.at += 1;
                    let escape = *self
                        .text
                        .as_bytes()
                        .get(self.at)
                        .ok_or_else(|| "unterminated escape".to_owned())?;
                    self.at += 1;
                    match escape {
                        b'"' | b'\\' | b'/' => out.push(escape as char),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let first = self.hex4()?;
                            let cp = if (0xd800..0xdc00).contains(&first) {
                                // A high surrogate needs its low half to be a character at all.
                                let low = self.low_surrogate()?;
                                match low {
                                    Some(low) => {
                                        0x10000 + ((first - 0xd800) << 10) + (low - 0xdc00)
                                    }
                                    None => 0xfffd,
                                }
                            } else if (0xdc00..0xe000).contains(&first) {
                                0xfffd
                            } else {
                                first
                            };
                            out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                        }
                        other => return Err(format!("unknown escape `\\{}`", other as char)),
                    }
                }
                _ if byte.is_ascii() => {
                    out.push(byte as char);
                    self.at += 1;
                }
                _ => {
                    // Multi-byte UTF-8: one character, taken from the `&str` itself.
                    let ch = self.text[self.at..]
                        .chars()
                        .next()
                        .ok_or_else(|| format!("invalid UTF-8 at {}", self.here()))?;
                    out.push(ch);
                    self.at += ch.len_utf8();
                }
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let end = self.at + 4;
        let digits = self
            .text
            .get(self.at..end)
            .ok_or_else(|| format!("truncated \\u escape at {}", self.here()))?;
        let value =
            u32::from_str_radix(digits, 16).map_err(|_| format!("bad \\u escape {digits:?}"))?;
        self.at = end;
        Ok(value)
    }

    /// The `\uXXXX` that must follow a high surrogate, if it is there.
    fn low_surrogate(&mut self) -> Result<Option<u32>, String> {
        if self.text.as_bytes().get(self.at..self.at + 2) == Some(b"\\u") {
            let save = self.at;
            self.at += 2;
            let low = self.hex4()?;
            if (0xdc00..0xe000).contains(&low) {
                return Ok(Some(low));
            }
            self.at = save;
        }
        Ok(None)
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.at;
        while self
            .text
            .as_bytes()
            .get(self.at)
            .is_some_and(|b| b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.' | b'e' | b'E'))
        {
            self.at += 1;
        }
        let number = &self.text[start..self.at];
        number
            .parse::<f64>()
            .map(Json::Number)
            .map_err(|_| format!("bad number {number:?}"))
    }
}

// --- the corpus's cases -------------------------------------------------------

/// One token as the corpus's `output` list writes it.
#[derive(Clone, Debug, PartialEq)]
enum Expected {
    Doctype {
        name: Option<String>,
        public_id: Option<String>,
        system_id: Option<String>,
        correct: bool,
    },
    StartTag {
        name: String,
        /// Sorted by name, so the corpus's map and the tokenizer's list compare directly.
        attrs: Vec<(String, String)>,
        self_closing: bool,
    },
    EndTag {
        name: String,
    },
    Comment {
        data: String,
    },
    Character {
        data: String,
    },
    /// The corpus's xml-violation mode expects these; html5ever's tokenizer never emits one.
    ProcessingInstruction {
        target: String,
        data: String,
    },
}

impl Expected {
    /// A short form for a failure line: a character token can be a hundred characters long.
    fn brief(&self) -> String {
        let short = |s: &str| {
            if s.chars().count() > 24 {
                format!("{}…", s.chars().take(24).collect::<String>())
            } else {
                s.to_owned()
            }
        };
        match self {
            Expected::Doctype {
                name,
                correct,
                public_id,
                system_id,
            } => format!("DOCTYPE {name:?} {public_id:?} {system_id:?} correct={correct}"),
            Expected::StartTag {
                name,
                attrs,
                self_closing,
            } => format!("StartTag {name:?} {attrs:?} self_closing={self_closing}"),
            Expected::EndTag { name } => format!("EndTag {name:?}"),
            Expected::Comment { data } => format!("Comment {:?}", short(data)),
            Expected::Character { data } => format!("Character {:?}", short(data)),
            Expected::ProcessingInstruction { target, data } => {
                format!("ProcessingInstruction {target:?} {:?}", short(data))
            }
        }
    }
}

#[derive(Clone, Debug)]
struct Case {
    /// Stable id, `file.test#<n>` with n counting cases from 1.
    id: String,
    input: String,
    expected: Vec<Expected>,
    /// The case's `initialStates`, as written; empty means one run in `Data state`.
    states: Vec<String>,
    /// The `lastStartTag` the case names, for the raw-text end-tag rules.
    last_start_tag: Option<String>,
}

/// One more decoding pass for a `doubleEscaped` string: the corpus stores `\uXXXX`, `\n` and friends
/// as text in those cases.
fn unescape_double(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('u') => {
                let digits: String = chars.by_ref().take(4).collect();
                let cp = u32::from_str_radix(&digits, 16).unwrap_or(0xfffd);
                out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
            }
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn expected_token(token: &Json, double: bool, id: &str) -> Result<Expected, String> {
    let parts = token
        .as_array()
        .ok_or_else(|| format!("{id}: a token is not a list"))?;
    let kind = parts
        .first()
        .and_then(Json::as_str)
        .ok_or_else(|| format!("{id}: a token has no kind"))?;
    // `None` for a JSON null (a DOCTYPE with no public id), `Some` for a string.
    let optional = |index: usize| -> Result<Option<String>, String> {
        match parts.get(index) {
            None | Some(Json::Null) => Ok(None),
            Some(Json::String(s)) => Ok(Some(if double {
                unescape_double(s)
            } else {
                s.clone()
            })),
            Some(_) => Err(format!("{id}: token {kind} field {index} is not a string")),
        }
    };
    let required =
        |index: usize| -> Result<String, String> { Ok(optional(index)?.unwrap_or_default()) };
    Ok(match kind {
        "DOCTYPE" => Expected::Doctype {
            name: optional(1)?,
            public_id: optional(2)?,
            system_id: optional(3)?,
            correct: parts.get(4).and_then(Json::as_bool).unwrap_or(false),
        },
        "StartTag" => {
            let mut attrs = Vec::new();
            match parts.get(2) {
                None | Some(Json::Array(_)) => {}
                Some(Json::Object(members)) => {
                    for (name, value) in members {
                        attrs.push((
                            name.clone(),
                            if double {
                                unescape_double(value.as_str().unwrap_or_default())
                            } else {
                                value.as_str().unwrap_or_default().to_owned()
                            },
                        ));
                    }
                }
                Some(_) => return Err(format!("{id}: StartTag attributes are not an object")),
            }
            attrs.sort_unstable();
            Expected::StartTag {
                name: required(1)?,
                attrs,
                self_closing: parts.get(3).and_then(Json::as_bool).unwrap_or(false),
            }
        }
        "EndTag" => Expected::EndTag { name: required(1)? },
        "Comment" => Expected::Comment { data: required(1)? },
        "Character" => Expected::Character { data: required(1)? },
        "ProcessingInstruction" => Expected::ProcessingInstruction {
            target: required(1)?,
            data: required(2)?,
        },
        other => return Err(format!("{id}: unknown token kind {other:?}")),
    })
}

fn parse_case(value: &Json, id: String) -> Result<Case, String> {
    let double = value
        .get("doubleEscaped")
        .and_then(Json::as_bool)
        .unwrap_or(false);
    let text = |name: &str| -> Result<Option<String>, String> {
        match value.get(name) {
            None => Ok(None),
            Some(Json::String(s)) => Ok(Some(if double {
                unescape_double(s)
            } else {
                s.clone()
            })),
            Some(_) => Err(format!("{id}: {name} is not a string")),
        }
    };
    let input = text("input")?.unwrap_or_default();
    let last_start_tag = text("lastStartTag")?;
    let states = value
        .get("initialStates")
        .and_then(Json::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|state| state.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let output = value
        .get("output")
        .and_then(Json::as_array)
        .ok_or_else(|| format!("{id}: no output list"))?;
    let expected = output
        .iter()
        .map(|token| expected_token(token, double, &id))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Case {
        id,
        input,
        expected,
        states,
        last_start_tag,
    })
}

/// The state a case's `initialStates` name, or `Err` for one this mapping does not know (the case is
/// then listed as a failure, so a corpus that grows a state is visible rather than silently skipped).
fn state_for(name: &str) -> Result<State, String> {
    Ok(match name {
        "Data state" => State::Data,
        "RCDATA state" => State::RawData(RawKind::Rcdata),
        "RAWTEXT state" => State::RawData(RawKind::Rawtext),
        "Script data state" => State::RawData(RawKind::ScriptData),
        "PLAINTEXT state" => State::Plaintext,
        "CDATA section state" => State::CdataSection,
        other => return Err(format!("unknown initial state {other:?}")),
    })
}

// --- running one case ---------------------------------------------------------

/// Collects the tokenizer's tokens. `process_token` takes `&self`, so the list is behind a `RefCell`.
#[derive(Default)]
struct Collect {
    tokens: RefCell<Vec<Expected>>,
    errors: RefCell<usize>,
}

impl Collect {
    fn into_tokens(self) -> Vec<Expected> {
        self.tokens.into_inner()
    }

    /// Appends text, merging it into a preceding character token: the tokenizer emits characters in
    /// chunks and the corpus expects one token per run of text.
    fn text(out: &mut Vec<Expected>, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(Expected::Character { data }) = out.last_mut() {
            data.push_str(text);
            return;
        }
        out.push(Expected::Character {
            data: text.to_owned(),
        });
    }

    fn record(&self, token: Token) {
        let mut out = self.tokens.borrow_mut();
        match token {
            Token::ParseError(_) => *self.errors.borrow_mut() += 1,
            Token::EOFToken => {}
            Token::NullCharacterToken => Collect::text(&mut out, "\0"),
            Token::CharacterTokens(text) => Collect::text(&mut out, &text),
            Token::CommentToken(data) => out.push(Expected::Comment {
                data: data.to_string(),
            }),
            Token::DoctypeToken(doctype) => out.push(Expected::Doctype {
                name: doctype.name.as_ref().map(|name| name.to_string()),
                public_id: doctype.public_id.as_ref().map(|id| id.to_string()),
                system_id: doctype.system_id.as_ref().map(|id| id.to_string()),
                correct: !doctype.force_quirks,
            }),
            Token::TagToken(tag) => {
                let name = tag.name.to_string();
                let start = tag.kind == TagKind::StartTag;
                let mut attrs: Vec<(String, String)> = tag
                    .attrs
                    .iter()
                    .map(|attr| (attr.name.local.to_string(), attr.value.to_string()))
                    .collect();
                attrs.sort_unstable();
                out.push(if start {
                    Expected::StartTag {
                        name: name.clone(),
                        attrs,
                        self_closing: tag.self_closing,
                    }
                } else {
                    Expected::EndTag { name: name.clone() }
                });
            }
        }
    }
}

impl TokenSink for Collect {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        self.record(token);
        TokenSinkResult::Continue
    }
}

/// The tokens the tokenizer produces for `case` starting in `state`.
fn tokenize(case: &Case, state: State) -> Vec<Expected> {
    let tokenizer = Tokenizer::new(
        Collect::default(),
        TokenizerOpts {
            initial_state: Some(state),
            last_start_tag_name: case.last_start_tag.clone(),
            // The input is already decoded text, so a leading U+FEFF is data, not a byte order mark
            // to strip — which is also what the corpus expects (`domjs.test`'s "leading U+FEFF must
            // pass through").
            discard_bom: false,
            ..TokenizerOpts::default()
        },
    );
    let input = BufferQueue::default();
    input.push_back(StrTendril::from(case.input.as_str()));
    while !matches!(tokenizer.feed(&input), TokenizerResult::Done) {}
    tokenizer.end();
    tokenizer.sink.into_tokens()
}

/// Why the two token lists differ, as one line.
fn first_difference(want: &[Expected], got: &[Expected]) -> String {
    for (index, (want, got)) in want.iter().zip(got).enumerate() {
        if want != got {
            return format!(
                "token {}: want {}, got {}",
                index + 1,
                want.brief(),
                got.brief()
            );
        }
    }
    format!("token count: want {}, got {}", want.len(), got.len())
}

/// Runs every state the case names; `Err(reason)` when one of them differs.
fn run_case(case: &Case) -> Result<(), String> {
    let states: Vec<State> = if case.states.is_empty() {
        vec![State::Data]
    } else {
        case.states
            .iter()
            .map(|name| state_for(name))
            .collect::<Result<_, _>>()?
    };
    for (index, state) in states.iter().enumerate() {
        let got = tokenize(case, *state);
        if got != case.expected {
            let which = case
                .states
                .get(index)
                .map_or_else(String::new, |name| format!(" in {name}"));
            return Err(format!(
                "{}{which}: {}",
                brief(&case.input),
                first_difference(&case.expected, &got)
            ));
        }
    }
    Ok(())
}

/// A one-line form of a case's input, for a failure line: 24 characters and an ellipsis.
fn brief(input: &str) -> String {
    let short: String = input.chars().take(24).collect();
    let ellipsis = if input.chars().count() > 24 {
        "…"
    } else {
        ""
    };
    format!("{short:?}{ellipsis}")
}

// --- the suite's report and baseline -----------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub passed: usize,
    pub total: usize,
    /// Listed in `tokenizer-expected-failures.txt` but passing now: update the list.
    pub unexpected_passes: Vec<String>,
    /// Failing but not listed in `tokenizer-expected-failures.txt`.
    pub regressions: Vec<String>,
}

impl Report {
    pub fn clean(&self) -> bool {
        self.unexpected_passes.is_empty() && self.regressions.is_empty()
    }

    pub fn line(&self) -> String {
        if self.clean() {
            format!(
                "CONFORMANCE ok html5lib-tokenizer={}/{}",
                self.passed, self.total
            )
        } else {
            format!(
                "CONFORMANCE fail html5lib-tokenizer={}/{} ({} regressions, {} unexpected passes)",
                self.passed,
                self.total,
                self.regressions.len(),
                self.unexpected_passes.len()
            )
        }
    }
}

/// The ids listed in the checked-in baseline. Only the id matters to the check; the reason after the
/// `|` is there for whoever reads the file after a regression.
fn listed() -> Vec<String> {
    include_str!("../tokenizer-expected-failures.txt")
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.split_once('|'))
        .map(|(id, _)| id.to_owned())
        .collect()
}

/// The `.test` files, sorted, with the cases of each.
fn read_cases() -> Result<Vec<Case>, String> {
    let dir = tokenizer_dir();
    let mut files = std::fs::read_dir(&dir)
        .map_err(|error| format!("cannot read {}: {error}", dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension() == Some(OsStr::new("test")))
        .collect::<Vec<_>>();
    files.sort();

    let mut cases = Vec::new();
    for path in files {
        let name = path
            .file_name()
            .and_then(OsStr::to_str)
            .ok_or_else(|| format!("non-UTF-8 file name: {}", path.display()))?
            .to_owned();
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let json = Reader::parse(&text).map_err(|error| format!("{name}: {error}"))?;
        // A tokenizer case file is `{"tests": [...]}`; the xml-violation file is
        // `{"xmlViolationTests": [...]}`, a mode html5ever's tokenizer has no switch for, so its
        // cases fail and are expected failures.
        let tests = json
            .get("tests")
            .or_else(|| json.get("xmlViolationTests"))
            .and_then(Json::as_array)
            .ok_or_else(|| format!("{name}: no tests list"))?;
        for (index, test) in tests.iter().enumerate() {
            let id = format!("{name}#{}", index + 1);
            cases.push(parse_case(test, id)?);
        }
    }
    Ok(cases)
}

/// Run every case, then compare the outcome with the checked-in baseline.
pub fn check() -> Result<Report, String> {
    let known = listed();
    let mut report = Report::default();
    for case in read_cases()? {
        report.total += 1;
        match run_case(&case) {
            Ok(()) => {
                report.passed += 1;
                if known.contains(&case.id) {
                    report.unexpected_passes.push(case.id.clone());
                }
            }
            Err(reason) => {
                if !known.contains(&case.id) {
                    report.regressions.push(format!("{}: {reason}", case.id));
                }
            }
        }
    }
    if report.total != EXPECTED_CASES {
        report
            .regressions
            .push(format!("case count {} != {EXPECTED_CASES}", report.total));
    }
    Ok(report)
}

/// Print the failing cases as `id|reason` lines, to regenerate `tokenizer-expected-failures.txt`.
pub fn failures() -> Result<String, String> {
    let mut out = String::new();
    for case in read_cases()? {
        if let Err(reason) = run_case(&case) {
            let _ = writeln!(out, "{}|{}", case.id, reason.replace(['|', '\n'], " "));
        }
    }
    Ok(out)
}

/// One case as text: its input, the corpus's expectation and what the tokenizer produces.
pub fn show(id: &str) -> Result<String, String> {
    let case = read_cases()?
        .into_iter()
        .find(|case| case.id == id)
        .ok_or("no such case")?;
    let states = if case.states.is_empty() {
        vec!["Data state".to_owned()]
    } else {
        case.states.clone()
    };
    let mut out = format!(
        "--- input {}\n--- fragment states {states:?} lastStartTag {:?}\n--- expected\n",
        brief(&case.input),
        case.last_start_tag
    );
    for token in &case.expected {
        let _ = writeln!(out, "{}", token.brief());
    }
    for name in states {
        let _ = writeln!(out, "--- actual in {name}");
        for token in tokenize(&case, state_for(&name)?) {
            let _ = writeln!(out, "{}", token.brief());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Json {
        Reader::parse(s).unwrap()
    }

    #[test]
    fn the_json_reader_handles_the_corpus_shape() {
        let value = text(r#"{"a": [1, true, null, "x"], "b": {"c": "d"}}"#);
        assert_eq!(value.get("a").unwrap().as_array().unwrap().len(), 4);
        assert_eq!(
            value.get("b").unwrap().get("c").unwrap().as_str(),
            Some("d")
        );
        // Escapes, including a surrogate pair (\ud835\udc9c is U+1D49C).
        let value = text(r#""a\n\u00e9\ud835\udc9c\\\"""#);
        assert_eq!(value.as_str(), Some("a\né𝒜\\\""));
        // A lone low surrogate has no character: U+FFFD, as the corpus's own runner cannot do better.
        assert_eq!(text(r#""\udc9c""#).as_str(), Some("\u{fffd}"));
        // Strictness: trailing text, an unterminated string and a bad escape are errors.
        assert!(Reader::parse("{} x").is_err());
        assert!(Reader::parse(r#"{"a": "unterminated}"#).is_err());
        assert!(Reader::parse(r#""\q""#).is_err());
    }

    #[test]
    fn double_escaped_strings_get_one_more_decoding_pass() {
        assert_eq!(unescape_double("\\u0000]]>"), "\0]]>");
        assert_eq!(unescape_double("a\\nb"), "a\nb");
        assert_eq!(unescape_double("\\udfff"), "\u{fffd}");
        assert_eq!(unescape_double("nothing to do"), "nothing to do");
    }

    #[test]
    fn a_case_runs_in_every_state_it_names() {
        let case = Case {
            id: "t.test#1".to_owned(),
            input: "<b>x</b>".to_owned(),
            expected: vec![
                Expected::StartTag {
                    name: "b".to_owned(),
                    attrs: Vec::new(),
                    self_closing: false,
                },
                Expected::Character {
                    data: "x".to_owned(),
                },
                Expected::EndTag {
                    name: "b".to_owned(),
                },
            ],
            states: vec!["Data state".to_owned()],
            last_start_tag: None,
        };
        assert_eq!(run_case(&case), Ok(()));

        // The same input read as RCDATA is one text token, so the expectation has to change with the
        // state, and the case passes only when every state it names matches.
        let mut rcdata = case.clone();
        rcdata.states = vec!["RCDATA state".to_owned()];
        rcdata.expected = vec![Expected::Character {
            data: "<b>x</b>".to_owned(),
        }];
        assert_eq!(run_case(&rcdata), Ok(()));

        let mut both = case.clone();
        both.states = vec!["Data state".to_owned(), "RCDATA state".to_owned()];
        let reason = run_case(&both).unwrap_err();
        assert!(reason.contains("in RCDATA state"), "{reason}");

        // A state name this mapping does not know fails the case instead of being skipped.
        let mut unknown = case;
        unknown.states = vec!["No such state".to_owned()];
        assert!(
            run_case(&unknown)
                .unwrap_err()
                .contains("unknown initial state")
        );
    }

    #[test]
    fn the_expected_token_mapping_covers_every_kind_in_the_corpus() {
        let start = expected_token(
            &text(r#"["StartTag","a",{"z":"1","a":"2"},true]"#),
            false,
            "t",
        )
        .unwrap();
        assert_eq!(
            start,
            Expected::StartTag {
                name: "a".to_owned(),
                attrs: vec![
                    ("a".to_owned(), "2".to_owned()),
                    ("z".to_owned(), "1".to_owned()),
                ],
                self_closing: true,
            }
        );
        let doctype =
            expected_token(&text(r#"["DOCTYPE","html",null,null,true]"#), false, "t").unwrap();
        assert_eq!(
            doctype,
            Expected::Doctype {
                name: Some("html".to_owned()),
                public_id: None,
                system_id: None,
                correct: true,
            }
        );
        assert_eq!(
            expected_token(&text(r#"["Character","x"]"#), false, "t").unwrap(),
            Expected::Character {
                data: "x".to_owned()
            }
        );
        assert!(expected_token(&text(r#"["Nonsense"]"#), false, "t").is_err());
    }
}
