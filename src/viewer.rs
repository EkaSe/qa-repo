//! Offline snapshot: an entry page and independent document pages. The browser
//! loads only the selected document; generation reads the complete bundle once.
use crate::portable::{Bundle, Case, Document, Error, ResultRecord};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};
use std::collections::BTreeMap;

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn annotation(case: &Case, result: Option<&ResultRecord>) -> String {
    let (status, label) = result.map_or(("not-run", "Not run"), |r| match r.status {
        crate::ResultStatus::Passed => ("passed", "Passed"),
        crate::ResultStatus::Failed => ("failed", "Failed"),
        crate::ResultStatus::Skipped => ("skipped", "Skipped"),
        crate::ResultStatus::Blocked => ("blocked", "Blocked"),
    });
    let details = result.and_then(|r| r.details.as_ref());
    let comment = details.map_or(String::new(), |value| {
        if let Some(comment) = value.get("comment").and_then(serde_json::Value::as_str) {
            comment.into()
        } else if let Some(text) = value.as_str() {
            text.into()
        } else {
            value.to_string()
        }
    });
    let full = details.map_or(String::new(), serde_json::Value::to_string);
    format!(
        "<div class=\"annotation-row\" data-for=\"case-{}\"><a class=\"case-id\" href=\"#case-{}\" aria-label=\"Case {}\">{}</a><span class=\"status-cell\" tabindex=\"0\"><span class=\"badge {status}\">{label}</span></span><span class=\"comment-cell\" tabindex=\"0\" title=\"{}\">{}</span></div>",
        case.id,
        case.id,
        case.id,
        case.id,
        escaped(&full),
        escaped(&comment)
    )
}

fn markdown(bundle: &Bundle, document: &Document) -> String {
    let cases: BTreeMap<_, _> = bundle
        .manifest
        .cases
        .iter()
        .filter(|case| case.document_path == document.path)
        .map(|case| (case.source_start, case))
        .collect();
    let events = Parser::new_ext(&bundle.sources[&document.hash], Options::ENABLE_TASKLISTS)
        .into_offset_iter()
        .filter_map(|(event, range)| {
            Some(match event {
                Event::Start(Tag::Item) => {
                    let case = cases.get(&range.start);
                    if let Some(case) = case {
                        Event::Html(format!("<li class=\"case\" id=\"case-{}\">", case.id).into())
                    } else {
                        Event::Start(Tag::Item)
                    }
                }
                Event::Html(text) | Event::InlineHtml(text) => {
                    if text.trim_start().starts_with("<!--") && text.trim_end().ends_with("-->") {
                        return None;
                    }
                    Event::Text(text)
                }
                // No embedded resources, even when the source uses an image.
                Event::Start(Tag::Image { .. }) => Event::Text("[Image: ".into()),
                Event::End(TagEnd::Image) => Event::Text("]".into()),
                Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    title,
                    id,
                }) => {
                    let lower = dest_url.to_ascii_lowercase();
                    let allowed = !dest_url.chars().any(char::is_control)
                        && (lower.starts_with("https://")
                            || lower.starts_with("http://")
                            || lower.starts_with("mailto:"));
                    if allowed {
                        Event::Start(Tag::Link {
                            link_type,
                            dest_url,
                            title,
                            id,
                        })
                    } else {
                        Event::Start(Tag::Link {
                            link_type,
                            dest_url: "#".into(),
                            title: "Link unavailable in this snapshot".into(),
                            id,
                        })
                    }
                }
                event => event,
            })
        });
    let mut output = String::new();
    html::push_html(&mut output, events);
    output
}

#[derive(Default)]
struct Tree<'a> {
    folders: BTreeMap<&'a str, Tree<'a>>,
    files: BTreeMap<&'a str, usize>,
}
impl<'a> Tree<'a> {
    fn insert(&mut self, path: &'a str, index: usize) {
        if let Some((folder, rest)) = path.split_once('/') {
            self.folders.entry(folder).or_default().insert(rest, index);
        } else {
            self.files.insert(path, index);
        }
    }
    fn render(&self, assets: &str, output: &mut String) {
        for (name, folder) in &self.folders {
            output.push_str(&format!(
                "<details class=\"folder\" open><summary>{}</summary>",
                escaped(name)
            ));
            folder.render(assets, output);
            output.push_str("</details>");
        }
        for (name, index) in &self.files {
            output.push_str(&format!("<a class=\"file-link\" target=\"document-pane\" data-index=\"{index}\" href=\"{assets}/document-{index}.html\">{}</a>",escaped(name)));
        }
    }
}

fn page(title: &str, body: &str, script: &str, frames: bool) -> String {
    let nonce = uuid::Uuid::new_v4();
    let frame_policy = if frames {
        "frame-src 'self' file:;"
    } else {
        ""
    };
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-{nonce}'; {frame_policy} base-uri 'none'; form-action 'none'\"><meta name=\"referrer\" content=\"no-referrer\"><title>{}</title><style>{}</style></head><body>{body}<script nonce=\"{nonce}\">{script}</script></body></html>",
        escaped(title),
        include_str!("viewer/style.css")
    )
}

fn entry(bundle: &Bundle, assets: &str) -> String {
    let m = &bundle.manifest;
    let state = if m.closed_at.is_some() {
        "Closed"
    } else {
        "Open"
    };
    let passed = m
        .results
        .iter()
        .filter(|r| r.status == crate::ResultStatus::Passed)
        .count();
    let failed = m
        .results
        .iter()
        .filter(|r| r.status == crate::ResultStatus::Failed)
        .count();
    let skipped = m
        .results
        .iter()
        .filter(|r| r.status == crate::ResultStatus::Skipped)
        .count();
    let blocked = m
        .results
        .iter()
        .filter(|r| r.status == crate::ResultStatus::Blocked)
        .count();
    let not_run = m.cases.len() - m.results.len();
    let other = skipped + blocked + not_run;
    let summary = if m.cases.is_empty() {
        "No cases".to_owned()
    } else {
        format!(
            "Passed {passed} · Failed {failed} · Skipped {skipped} · Blocked {blocked} · Not run {not_run}"
        )
    };
    let bar = format!(
        "<div class=\"result-bar\" role=\"img\" aria-label=\"{summary}\" title=\"{summary}\"><span class=\"bar-passed\" style=\"flex-grow:{passed}\"></span><span class=\"bar-failed\" style=\"flex-grow:{failed}\"></span><span class=\"bar-other\" style=\"flex-grow:{other}\"></span></div>"
    );
    let mut body = format!(
        "<div class=\"workspace\"><header class=\"app-bar\"><strong>qar</strong><span class=\"run-label\" title=\"{}\">Run {}</span><span class=\"state\">{state}</span>{bar}<span class=\"readonly\">Read-only snapshot</span><code title=\"Source commit\">{}</code></header><nav class=\"explorer\" aria-label=\"Files\"><h2>Files</h2>",
        m.id,
        &m.id.to_string()[..8],
        &m.commit_id[..8]
    );
    let mut tree = Tree::default();
    for (index, document) in m.documents.iter().enumerate() {
        tree.insert(&document.path, index);
    }
    tree.render(assets, &mut body);
    body.push_str("</nav><main class=\"editor\">");
    let active = m.documents.first().map_or("No file", |d| d.path.as_str());
    if m.documents.is_empty() {
        body.push_str("<p class=\"empty\">No documents in this run.</p>");
    } else {
        body.push_str(&format!("<iframe name=\"document-pane\" id=\"document-pane\" title=\"{}\" sandbox=\"allow-scripts\" src=\"{assets}/document-0.html\"></iframe>",escaped(active)));
    }
    body.push_str("</main><footer class=\"status-bar\"><span>Execution version unknown</span><span>Snapshot · regenerate for updates</span></footer></div>");
    page(
        "qar · Run viewer",
        &body,
        include_str!("viewer/shell.js"),
        true,
    )
}

fn document_page(bundle: &Bundle, index: usize) -> String {
    let document = &bundle.manifest.documents[index];
    let mut body = format!(
        "<div class=\"document-workspace hide-ids\"><div class=\"column-headings\"><span class=\"id-heading\">ID<button class=\"resize-handle\" data-column=\"id\" role=\"separator\" aria-label=\"Resize ID column\" aria-orientation=\"vertical\"></button></span><span>Status<button class=\"resize-handle\" data-column=\"status\" role=\"separator\" aria-label=\"Resize status column\" aria-orientation=\"vertical\"></button></span><span>Markdown · {}<button class=\"resize-handle\" data-column=\"comment\" role=\"separator\" aria-label=\"Resize comment column\" aria-orientation=\"vertical\"></button></span><div class=\"comment-heading\">Comment<details class=\"column-menu\"><summary aria-label=\"Column options\" title=\"Column options\">⚙</summary><div class=\"menu-popover\"><label><input type=\"checkbox\" id=\"show-ids\"> Show IDs</label></div></details></div></div><div class=\"document-grid\"><div class=\"column-rule id-rule\"></div><div class=\"column-rule status-rule\"></div><div class=\"column-rule comment-rule\"></div><article class=\"markdown\" aria-label=\"{}\">",
        escaped(&document.path),
        escaped(&document.path)
    );
    body.push_str(&markdown(bundle, document));
    body.push_str("</article><aside class=\"annotations\" aria-label=\"Case metadata\">");
    let results: BTreeMap<_, _> = bundle
        .manifest
        .results
        .iter()
        .map(|r| (r.case_id.as_str(), r))
        .collect();
    for case in bundle
        .manifest
        .cases
        .iter()
        .filter(|case| case.document_path == document.path)
    {
        body.push_str(&annotation(case, results.get(case.id.as_str()).copied()));
    }
    body.push_str("</aside></div></div>");
    page(
        &document.path,
        &body,
        include_str!("viewer/document.js"),
        false,
    )
}

/// Generate an entry HTML file and a uniquely named companion folder. Only one
/// document page is loaded by the browser. Export still validates/reads all data.
/// Existing outputs are never replaced; no run/archive files are changed.
pub fn write_snapshot(bundle: &Bundle, out: &std::path::Path) -> Result<std::path::PathBuf, Error> {
    use std::{fs, io::Write};
    bundle.validate()?;
    let io_error = |cause: std::io::Error| crate::portable::error("viewer_io", cause.to_string());
    let absolute = std::path::absolute(out).map_err(io_error)?;
    let parent = absolute
        .parent()
        .ok_or_else(|| crate::portable::error("viewer_io", "Output needs a parent directory"))?;
    let folder = format!("qar-view-{}", uuid::Uuid::new_v4());
    let assets = parent.join(&folder);
    let mut index_file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&absolute)
        .map_err(io_error)?;
    let mut created = Vec::new();
    let mut own_directory = false;
    let result = (|| {
        fs::create_dir(&assets).map_err(io_error)?;
        own_directory = true;
        for index in 0..bundle.manifest.documents.len() {
            let path = assets.join(format!("document-{index}.html"));
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(io_error)?;
            created.push(path);
            file.write_all(document_page(bundle, index).as_bytes())
                .map_err(io_error)?;
        }
        index_file
            .write_all(entry(bundle, &folder).as_bytes())
            .map_err(io_error)?;
        index_file.sync_all().map_err(io_error)?;
        Ok(assets.clone())
    })();
    if result.is_err() {
        drop(index_file);
        // Only exact files created by this call; no recursive deletion.
        for path in created {
            let _ = fs::remove_file(path);
        }
        if own_directory {
            let _ = fs::remove_dir(&assets);
        }
        let _ = fs::remove_file(&absolute);
    }
    result
}
