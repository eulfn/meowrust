//! M7/D14/D28: html5lib tree-construction conformance through the browser's own parser.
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
use std::path::PathBuf;
use std::sync::Arc;

use blitz_dom::{DocumentConfig, LocalName, Namespace, Node, NodeData, QualName, ns};
use blitz_html::{HtmlDocument, HtmlProvider};

/// Override the vendored WPT tree-construction directory (R19: no network, local files only).
pub const ENV_DIR: &str = "MEOW_HTML5LIB_DIR";
/// Default location of the sparse WPT clone pinned at `0f9391c` in `ref/` (gitignored).
pub const DEFAULT_DIR: &str = "/home/eulfen/meowrust/ref/wpt/html/syntax/parsing/resources";
pub const WPT_REVISION: &str = "0f9391c";
pub const EXPECTED_CASES: usize = 1973;

/// markup5ever's `ns!` table has `svg` and `html` but not MathML.
fn math_ns() -> Namespace {
    Namespace::from("http://www.w3.org/1998/Math/MathML")
}

/// Where the `.dat` files are read from: the env var, else the gitignored WPT clone.
pub fn dat_dir() -> PathBuf {
    std::env::var_os(ENV_DIR).map_or_else(|| PathBuf::from(DEFAULT_DIR), PathBuf::from)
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
            } else if current.is_some() {
                section.clear();
                section.push_str(key);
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
    let mut take = |key: &str| -> String {
        sections.remove(key).map_or_else(String::new, |mut lines| {
            while lines.last().is_some_and(|line| line.trim().is_empty()) {
                lines.pop();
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
        [name] => Some((ns!(html), (*name).to_ascii_lowercase())),
        [prefix, name] => {
            let namespace = match *prefix {
                "svg" => ns!(svg).clone(),
                "math" => math_ns(),
                "html" => ns!(html).clone(),
                other => Namespace::from(other),
            };
            Some((namespace, (*name).to_ascii_lowercase()))
        }
        _ => None,
    };
    Case {
        id,
        data,
        fragment,
        expected,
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
            let mut attrs = data
                .attrs()
                .iter()
                .map(|attr| format!("{}=\"{}\"", attr.name.local, attr.value))
                .collect::<Vec<_>>();
            attrs.sort();
            for attr in attrs {
                let _ = writeln!(out, "|   {indent}{attr}");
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

fn classify(case: &Case, actual: Result<&str, &str>) -> String {
    match actual {
        Err(reason) => reason.to_owned(),
        Ok(actual) => {
            if case.expected.contains("<!DOCTYPE") && !actual.contains("<!DOCTYPE") {
                "blitz-html drops doctypes (append_doctype_to_document is a no-op)".to_owned()
            } else if case.data.chars().any(|c| c == '\u{fffd}') {
                "input has non-UTF-8 bytes; the &str parser path decodes them lossily".to_owned()
            } else {
                first_difference(&case.expected, actual)
            }
        }
    }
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
    let dir = dat_dir();
    let mut files = std::fs::read_dir(&dir)
        .map_err(|error| format!("cannot read {}: {error}", dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension() == Some(OsStr::new("dat")))
        .collect::<Vec<_>>();
    files.sort();

    let listed = baseline();
    let mut report = Report::default();
    for path in files {
        let name = path
            .file_name()
            .and_then(OsStr::to_str)
            .ok_or_else(|| format!("non-UTF-8 file name: {}", path.display()))?;
        let bytes = std::fs::read(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let text = String::from_utf8_lossy(&bytes);
        for case in parse_dat(name, &text) {
            report.total += 1;
            let result = serialized(&case);
            let pass = result.as_deref() == Ok(case.expected.as_str());
            if pass {
                report.passed += 1;
                if listed.contains_key(&case.id) {
                    report.unexpected_passes.push(case.id.clone());
                }
            } else {
                let reason = classify(
                    &case,
                    result.as_deref().map_err(std::string::String::as_str),
                );
                if !listed.contains_key(&case.id) {
                    report.regressions.push(format!("{}: {}", case.id, reason));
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

/// Print the failing cases as `id|reason` lines, to regenerate `expected-failures.txt`.
pub fn failures() -> Result<String, String> {
    let dir = dat_dir();
    let mut files = std::fs::read_dir(&dir)
        .map_err(|error| format!("cannot read {}: {error}", dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension() == Some(OsStr::new("dat")))
        .collect::<Vec<_>>();
    files.sort();
    let mut out = String::new();
    for path in files {
        let name = path.file_name().and_then(OsStr::to_str).unwrap_or("?");
        let bytes = std::fs::read(&path).map_err(|error| error.to_string())?;
        for case in parse_dat(name, &String::from_utf8_lossy(&bytes)) {
            let result = serialized(&case);
            if result.as_deref() != Ok(case.expected.as_str()) {
                let reason = classify(
                    &case,
                    result.as_deref().map_err(std::string::String::as_str),
                );
                let _ = writeln!(out, "{}|{}", case.id, reason.replace(['|', '\n'], " "));
            }
        }
    }
    Ok(out)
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
        };
        assert_eq!(serialized(&fragment).unwrap(), "| \"X\"");
    }
}
