//! M7: html5lib tree-construction conformance through the browser's own parser.
//!
//! Every `.dat` case is parsed with `blitz_html::HtmlDocument::from_html` (or, for fragment cases,
//! with the same `HtmlProvider::parse_inner_html` the window uses for `innerHTML`) and the
//! resulting blitz-dom tree is serialized in the html5lib `#document` format. A checked-in
//! expected-failures list records the cases Blitz 0.3.0-beta.7 cannot pass today; the check fails
//! on a regression or on an expected failure that starts passing, so a passing count can only go
//! up when the list is deliberately updated.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use blitz_dom::{DocumentConfig, LocalName, Namespace, Node, NodeData, QualName, ns};
use blitz_html::{HtmlDocument, HtmlProvider};

/// The html5lib tokenizer suite, run through html5ever's own `Tokenizer` (D51).
pub mod tokenizer;

/// Override the vendored WPT tree-construction directory (R19: no network, local files only).
pub const ENV_DIR: &str = "MEOW_HTML5LIB_DIR";
/// Default location of the sparse WPT clone pinned at [`WPT_REVISION`] in this checkout's `ref/` (gitignored). It is
/// relative to the crate, not to one person's home directory (P2-6): on any other machine the data is either
/// cloned here or `ENV_DIR` says where it is, and `scripts/gate.sh` fails on a skip unless `MEOW_ALLOW_SKIP=1`.
pub const DEFAULT_DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../ref/wpt/html/syntax/parsing/resources"
);
pub const WPT_REVISION: &str = "0f9391c3d0e2bcdec494dc0f16118b80fee6b187";
pub const EXPECTED_CASES: usize = 1973;

/// The gate prints lines starting with SKIP CONFORMANCE when either suite is missing.
pub fn skip_message(suite: &str, dir: &Path, env: &str) -> String {
    format!(
        "SKIP CONFORMANCE {suite}=0/0: {} absent (run bash scripts/fetch-conformance-ref.sh \
         for WPT {WPT_REVISION} and tokenizer data, or set {env})",
        dir.display()
    )
}

/// markup5ever's `ns!` table has `svg` and `html` but not MathML.
fn math_ns() -> Namespace {
    Namespace::from("http://www.w3.org/1998/Math/MathML")
}

/// Where the `.dat` files are read from: the env var, else the gitignored WPT clone.
pub fn dat_dir() -> PathBuf {
    std::env::var_os(ENV_DIR).map_or_else(|| PathBuf::from(DEFAULT_DIR), PathBuf::from)
}

/// Every tree-construction case of every `.dat` file under [`dat_dir`], in file order. The depth guard's
/// property test (R3) reads them, so the format has one reader in the tree rather than two.
pub fn cases() -> Result<Vec<Case>, String> {
    let dir = dat_dir();
    let mut files = std::fs::read_dir(&dir)
        .map_err(|error| format!("cannot read {}: {error}", dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension() == Some(OsStr::new("dat")))
        .collect::<Vec<_>>();
    files.sort();

    let mut cases = Vec::new();
    for path in files {
        let name = path
            .file_name()
            .and_then(OsStr::to_str)
            .ok_or_else(|| format!("non-UTF-8 file name: {}", path.display()))?;
        let bytes = std::fs::read(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        cases.extend(parse_dat(name, &String::from_utf8_lossy(&bytes)));
    }
    Ok(cases)
}

#[derive(Clone, Debug)]
pub struct Case {
    /// Stable id, `file.dat#<n>` with n counting `#data` sections from 1.
    pub id: String,
    pub data: String,
    /// `Some((namespace, tag name))` for `#document-fragment` cases.
    pub fragment: Option<(Namespace, String)>,
    /// The `#document` section, joined with `\n` (text nodes may span lines).
    pub expected: String,
    /// The case is marked `#script-on`: it assumes the parser runs with scripting enabled.
    pub script_on: bool,
}

/// Parse one `.dat` file the way html5lib-tests' own `lint_lib/parser.py` does: lines beginning
/// with `#` start a section, blank lines belong to the current section unless they trail it.
fn parse_dat(file: &str, text: &str) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut current: Option<(String, BTreeMap<String, Vec<&str>>)> = None;
    let mut section = String::new();

    for line in text.lines() {
        if let Some(header) = line.trim_start().strip_prefix('#') {
            let key = header.split_whitespace().next().unwrap_or("");
            if key == "data" {
                if let Some((id, sections)) = current.take() {
                    cases.push(build_case(id, sections));
                }
                section.clear();
                section.push_str(key);
                current = Some((format!("{file}#{}", cases.len() + 1), BTreeMap::new()));
            } else if let Some((_, sections)) = current.as_mut() {
                section.clear();
                section.push_str(key);
                // A header with no lines under it (`#script-on`) is still a marker.
                sections.entry(section.clone()).or_default();
            }
        } else if let Some((_, sections)) = current.as_mut() {
            sections.entry(section.clone()).or_default().push(line);
        }
    }
    if let Some((id, sections)) = current.take() {
        cases.push(build_case(id, sections));
    }
    cases
}

fn build_case(id: String, mut sections: BTreeMap<String, Vec<&str>>) -> Case {
    // html5lib's reader keeps every line of `#data`, blank ones included: a blank line before
    // `#errors` is a newline that ends the input (`<p><code x</code></p>\n`). The other sections end
    // in a tag or a closing quote, so their trailing blank lines are only separators and are dropped.
    let script_on = sections.contains_key("script-on");
    let mut take = |key: &str| -> String {
        sections.remove(key).map_or_else(String::new, |mut lines| {
            if key != "data" {
                while lines.last().is_some_and(|line| line.trim().is_empty()) {
                    lines.pop();
                }
            }
            lines.join("\n")
        })
    };
    let data = take("data");
    let expected = take("document");
    let fragment = take("document-fragment");
    let fragment = fragment.split_whitespace().collect::<Vec<_>>();
    let fragment = match fragment.as_slice() {
        [] => None,
        [name] => Some((ns!(html), (*name).to_owned())),
        [prefix, name] => {
            let namespace = match *prefix {
                "svg" => ns!(svg).clone(),
                "math" => math_ns(),
                "html" => ns!(html).clone(),
                other => Namespace::from(other),
            };
            Some((namespace, (*name).to_owned()))
        }
        _ => None,
    };
    Case {
        id,
        data,
        fragment,
        expected,
        script_on,
    }
}

/// The html5lib tree dump writes foreign elements as `<prefix localname>`; attributes and text
/// are raw (the fixtures contain no escaping beyond the surrounding quotes).
fn namespace_label(namespace: &Namespace) -> String {
    if namespace == &ns!(svg) {
        "svg".to_owned()
    } else if namespace == &math_ns() {
        "math".to_owned()
    } else if namespace == &ns!(html) {
        "html".to_owned()
    } else {
        namespace.as_str().to_owned()
    }
}

/// `local` for a plain attribute, `prefix local` for one html5ever put in a namespace (`xlink:href`,
/// `xml:lang`, `xmlns:xlink`); the prefix falls back to the namespace's usual one.
fn attribute_label(name: &QualName) -> String {
    if name.ns == ns!() {
        return name.local.to_string();
    }
    let prefix = name.prefix.as_ref().map_or_else(
        || match name.ns.as_ref() {
            "http://www.w3.org/XML/1998/namespace" => "xml".to_owned(),
            "http://www.w3.org/1999/xlink" => "xlink".to_owned(),
            "http://www.w3.org/2000/xmlns/" => "xmlns".to_owned(),
            other => other.to_owned(),
        },
        |prefix| prefix.to_string(),
    );
    format!("{prefix} {}", name.local)
}

fn serialize_node(node: &Node, depth: usize, out: &mut String) {
    let indent = "  ".repeat(depth);
    match &node.data {
        NodeData::Document(_) => serialize_children(node, depth, out),
        NodeData::Element(data) | NodeData::AnonymousBlock(data) => {
            let name = if data.name.ns == ns!(html) || data.name.ns == ns!() {
                data.name.local.to_string()
            } else {
                format!("{} {}", namespace_label(&data.name.ns), data.name.local)
            };
            let _ = writeln!(out, "| {indent}<{name}>");
            // html5lib prints an attribute in a foreign namespace as `prefix name` (`xlink href`,
            // `xml lang`) and lists attributes sorted by that displayed name, not by the whole line.
            let mut attrs = data
                .attrs()
                .iter()
                .map(|attr| (attribute_label(&attr.name), attr.value.as_str()))
                .collect::<Vec<_>>();
            attrs.sort_unstable_by(|a, b| a.0.cmp(&b.0));
            for (name, value) in attrs {
                let _ = writeln!(out, "|   {indent}{name}=\"{value}\"");
            }
            // html5lib shows a <template>'s separate contents node as a `content` child, even
            // when the template is empty and Blitz never allocated the contents node.
            if data.name.ns == ns!(html) && data.name.local.as_str() == "template" {
                let _ = writeln!(out, "|   {indent}content");
                if let Some(contents) = data.template_contents {
                    serialize_children(node.with(contents), depth + 2, out);
                }
            }
            serialize_children(node, depth + 1, out);
        }
        NodeData::Text(data) => {
            let _ = writeln!(out, "| {indent}\"{}\"", data.content);
        }
        NodeData::Comment { contents } => {
            let _ = writeln!(out, "| {indent}<!-- {contents} -->");
        }
    }
}

fn serialize_children(node: &Node, depth: usize, out: &mut String) {
    for child in &node.children {
        serialize_node(node.with(*child), depth, out);
    }
}

/// The exact call the window makes (`meow-shell::build_page`), minus the JS and sub-resource
/// providers: parsing the tree is all the conformance count measures.
fn config() -> DocumentConfig {
    DocumentConfig {
        // Fragment cases use the same innerHTML path as the browser; no font scan per case.
        html_parser_provider: Some(Arc::new(HtmlProvider)),
        font_ctx: Some(blitz_dom::build_single_font_ctx(blitz_dom::BULLET_FONT)),
        ..DocumentConfig::default()
    }
}

fn serialized(case: &Case) -> Result<String, String> {
    catch_unwind(AssertUnwindSafe(|| {
        let mut doc = HtmlDocument::from_html(&case.data, config());
        let mut out = String::new();
        if let Some((namespace, local)) = &case.fragment {
            let name = QualName::new(None, namespace.clone(), LocalName::from(local.as_str()));
            let body = doc
                .find_body_node()
                .map_or_else(|| doc.root_node().id, |n| n.id);
            let mut mutator = doc.mutate();
            let context = mutator.create_element(name, Vec::new());
            mutator.append_children(body, &[context]);
            mutator.set_inner_html(context, &case.data);
            drop(mutator);
            serialize_children(doc.get_node(context).expect("context node"), 0, &mut out);
        } else {
            serialize_children(doc.root_node(), 0, &mut out);
        }
        out.strip_suffix('\n').unwrap_or(&out).to_owned()
    }))
    .map_err(|payload| {
        let message = payload
            .downcast_ref::<String>()
            .map_or_else(|| "unknown panic".to_owned(), ToString::to_string);
        format!("parser panicked: {message}")
    })
}

fn first_difference(expected: &str, actual: &str) -> String {
    let mut lines = expected.lines().zip(actual.lines());
    for (index, (want, got)) in lines.by_ref().enumerate() {
        if want != got {
            return format!("line {}: want {:?}, got {:?}", index + 1, want, got);
        }
    }
    let want = expected.lines().count();
    let got = actual.lines().count();
    format!("line count: want {want}, got {got}")
}

/// The expectation with its `| <!DOCTYPE ...>` lines removed: blitz-html never builds them.
fn without_doctype(expected: &str) -> String {
    expected
        .lines()
        .filter(|line| !line.starts_with("| <!DOCTYPE"))
        .collect::<Vec<_>>()
        .join("\n")
}

const CAUSE_DOCTYPE: &str = "doctype: blitz-html drops it (append_doctype_to_document is a no-op)";
const CAUSE_PI: &str = "processing instruction: blitz-html's sink turns <?..> into a comment";
const CAUSE_SCRIPT: &str = "scripting: blitz-html parses with scripting_enabled=false";
const CAUSE_LOSSY: &str = "input has non-UTF-8 bytes; the &str parser path decodes them lossily";
const CAUSE_OTHER: &str = "tree differs: blitz-html/html5ever builds another tree";

/// Why `case` fails, as a stable cause line (the first word before `:` is the group the cause table
/// counts) plus, for the catch-all cause, the first differing line.
fn classify(case: &Case, actual: Result<&str, &str>) -> String {
    let actual = match actual {
        Err(reason) => return reason.to_owned(),
        Ok(actual) => actual,
    };
    let dropped_doctype = case.expected.contains("<!DOCTYPE") && !actual.contains("<!DOCTYPE");
    let expected = if dropped_doctype {
        without_doctype(&case.expected)
    } else {
        case.expected.clone()
    };
    if dropped_doctype && expected == actual {
        return CAUSE_DOCTYPE.to_owned();
    }
    if expected
        .lines()
        .any(|line| line.trim_start_matches(['|', ' ']).starts_with("<?"))
    {
        CAUSE_PI.to_owned()
    } else if case.script_on || case.id.starts_with("scripted_") {
        CAUSE_SCRIPT.to_owned()
    } else if case.data.contains('\u{fffd}') {
        CAUSE_LOSSY.to_owned()
    } else {
        let doctype = if dropped_doctype {
            " (and the doctype)"
        } else {
            ""
        };
        format!(
            "{CAUSE_OTHER}{doctype}; {}",
            first_difference(&expected, actual)
        )
    }
}

/// The cause table: failing cases grouped by cause, most common first.
pub fn causes() -> Result<Vec<(String, usize)>, String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for line in failures()?.lines() {
        let reason = line.split_once('|').map_or("?", |(_, reason)| reason);
        let cause = reason.split_once("; ").map_or(reason, |(cause, _)| cause);
        *counts.entry(cause.to_owned()).or_default() += 1;
    }
    let mut rows: Vec<_> = counts.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(rows)
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub passed: usize,
    pub total: usize,
    /// Listed in expected-failures.txt but passing now: update the list.
    pub unexpected_passes: Vec<String>,
    /// Failing but not listed in expected-failures.txt.
    pub regressions: Vec<String>,
}

impl Report {
    pub fn clean(&self) -> bool {
        self.unexpected_passes.is_empty() && self.regressions.is_empty()
    }

    pub fn line(&self) -> String {
        if self.clean() {
            format!("CONFORMANCE ok html5lib={}/{}", self.passed, self.total)
        } else {
            format!(
                "CONFORMANCE fail html5lib={}/{} ({} regressions, {} unexpected passes)",
                self.passed,
                self.total,
                self.regressions.len(),
                self.unexpected_passes.len()
            )
        }
    }
}

fn baseline() -> BTreeMap<String, String> {
    include_str!("../expected-failures.txt")
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.split_once('|'))
        .map(|(id, reason)| (id.to_owned(), reason.to_owned()))
        .collect()
}

/// Run every case, then compare the outcome with the checked-in baseline.
pub fn check() -> Result<Report, String> {
    let listed = baseline();
    let mut report = Report::default();
    for (case, outcome) in outcomes()? {
        report.total += 1;
        if outcome.as_deref() == Ok(case.expected.as_str()) {
            report.passed += 1;
            if listed.contains_key(&case.id) {
                report.unexpected_passes.push(case.id.clone());
            }
        } else if !listed.contains_key(&case.id) {
            report
                .regressions
                .push(format!("{}: {}", case.id, reason(&case, &outcome)));
        }
    }
    if report.total != EXPECTED_CASES {
        report
            .regressions
            .push(format!("case count {} != {EXPECTED_CASES}", report.total));
    }
    Ok(report)
}

/// Print the failing cases as `id|reason` lines, to regenerate `expected-failures.txt`.
pub fn failures() -> Result<String, String> {
    let mut out = String::new();
    for (case, outcome) in outcomes()? {
        if outcome.as_deref() != Ok(case.expected.as_str()) {
            let reason = reason(&case, &outcome).replace(['|', '\n'], " ");
            let _ = writeln!(out, "{}|{}", case.id, reason);
        }
    }
    Ok(out)
}

/// What the browser's tree serializes to for one case: the text, or why it could not be built.
type Outcome = Result<String, String>;

/// Every case with its outcome, in file order: the walk [`check`] and [`failures`] both need, so
/// neither reads the `.dat` files itself.
fn outcomes() -> Result<Vec<(Case, Outcome)>, String> {
    Ok(cases()?
        .into_iter()
        .map(|case| {
            let outcome = serialized(&case);
            (case, outcome)
        })
        .collect())
}

/// Why a case that does not match its expectation fails, as `expected-failures.txt` records it.
fn reason(case: &Case, outcome: &Outcome) -> String {
    classify(
        case,
        outcome.as_deref().map_err(std::string::String::as_str),
    )
}

/// One case as text: its input, the html5lib expectation and what the browser's tree serializes to.
/// For diagnosing a baseline entry: `cargo run -q -p meow-conformance -- --show comments01.dat#12`.
pub fn show(id: &str) -> Result<String, String> {
    let (file, _) = id.split_once('#').ok_or("id is file.dat#n")?;
    let path = dat_dir().join(file);
    let bytes = std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let case = parse_dat(file, &String::from_utf8_lossy(&bytes))
        .into_iter()
        .find(|case| case.id == id)
        .ok_or("no such case")?;
    let actual = serialized(&case).unwrap_or_else(|error| error);
    Ok(format!(
        "--- data (fragment {:?})\n{}\n--- expected\n{}\n--- actual\n{actual}\n",
        case.fragment, case.data, case.expected
    ))
}

/// The reason recorded for a case in the baseline, for diagnostics.
pub fn baseline_reason(id: &str) -> Option<&'static str> {
    include_str!("../expected-failures.txt")
        .lines()
        .filter_map(|line| line.split_once('|'))
        .find(|(key, _)| *key == id)
        .map(|(_, reason)| reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conformance_fetch_pin_and_skip_message_agree() {
        assert_eq!(WPT_REVISION.len(), 40);
        assert!(WPT_REVISION.bytes().all(|byte| byte.is_ascii_hexdigit()));
        let script = include_str!("../../../scripts/fetch-conformance-ref.sh");
        let pin = format!("readonly WPT_REVISION={WPT_REVISION}");
        assert!(script.lines().any(|line| line == pin));
        let message = skip_message("html5lib", &dat_dir(), ENV_DIR);
        assert!(message.starts_with("SKIP CONFORMANCE html5lib=0/0"));
        assert!(message.contains("bash scripts/fetch-conformance-ref.sh"));
        assert!(message.contains(WPT_REVISION));
    }

    #[test]
    fn dat_cases_count_and_first_case() {
        if !dat_dir().is_dir() {
            return;
        }
        let bytes = std::fs::read(dat_dir().join("inbody01.dat")).unwrap();
        let cases = parse_dat("inbody01.dat", &String::from_utf8_lossy(&bytes));
        assert_eq!(cases.len(), 4);
        assert_eq!(cases[0].id, "inbody01.dat#1");
        assert_eq!(cases[0].data, "<button>1</foo>");
        assert_eq!(
            cases[0].expected,
            concat!(
                "| <html>\n",
                "|   <head>\n",
                "|   <body>\n",
                "|     <button>\n",
                "|       \"1\"",
            )
        );
    }

    #[test]
    fn html5lib_documents_and_fragments_parse_without_a_document() {
        if !dat_dir().is_dir() {
            return;
        }
        let bytes = std::fs::read(dat_dir().join("inbody01.dat")).unwrap();
        let case = parse_dat("inbody01.dat", &String::from_utf8_lossy(&bytes))
            .into_iter()
            .next()
            .unwrap();
        assert_eq!(serialized(&case).unwrap(), case.expected);

        let fragment = Case {
            id: "fragment#1".to_owned(),
            data: "X".to_owned(),
            fragment: Some((ns!(svg), "path".to_owned())),
            expected: String::new(),
            script_on: false,
        };
        assert_eq!(serialized(&fragment).unwrap(), "| \"X\"");
    }

    fn case(data: &str) -> Case {
        Case {
            id: "t#1".to_owned(),
            data: data.to_owned(),
            fragment: None,
            expected: String::new(),
            script_on: false,
        }
    }

    /// A blank line before `#errors` is a newline of the input; blank lines after `#document` are not
    /// part of the tree. Without the first rule `<p><code x</code></p>\n` loses the text node
    /// html5lib expects (tests26.dat#10).
    #[test]
    fn data_keeps_its_trailing_newline_and_the_tree_loses_its_blank_lines() {
        let dat = "#data\n<p>x</p>\n\n#errors\n#document\n| <html>\n\n#data\ny\n#errors\n#document\n| <b>\n";
        let cases = parse_dat("t.dat", dat);
        assert_eq!(cases.len(), 2);
        assert_eq!(cases[0].data, "<p>x</p>\n");
        assert_eq!(cases[0].expected, "| <html>");
        assert_eq!(cases[1].data, "y");
    }

    #[test]
    fn script_on_is_a_marker_and_svg_context_names_keep_their_case() {
        let dat = "#data\nx\n#errors\n#document-fragment\nsvg foreignObject\n#script-on\n#document\n| \"x\"\n";
        let case = &parse_dat("t.dat", dat)[0];
        assert!(case.script_on);
        assert_eq!(case.fragment.as_ref().unwrap().1, "foreignObject");
    }

    /// html5lib prints foreign attributes as `prefix name` and sorts by that name: `a` before `a1`
    /// (sorting the whole `name="value"` line puts `a1` first because `1` < `=`), `xlink href` before
    /// `xml:base`.
    #[test]
    fn attributes_are_labelled_with_their_prefix_and_sorted_by_name() {
        let out = serialized(&case("<svg a1=1 a=2 xml:base=b xlink:href=h xml:lang=en>")).unwrap();
        let attrs: Vec<&str> = out
            .lines()
            .filter(|line| line.contains("=\""))
            .map(|line| line.trim_start_matches(['|', ' ']))
            .collect();
        assert_eq!(
            attrs,
            [
                "a=\"2\"",
                "a1=\"1\"",
                "xlink href=\"h\"",
                "xml lang=\"en\"",
                "xml:base=\"b\""
            ]
        );
    }
}
