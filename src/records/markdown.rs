//! Record bodies as a small tree of known nodes, so the browser never sees HTML.
//!
//! The dashboard builds DOM nodes from this tree. Raw HTML stays text, and only
//! web and mail addresses or records of the same collection become links.

use pulldown_cmark::{Alignment, Event, LinkType, Options, Parser, Tag};
use serde::Serialize;
use std::collections::BTreeMap;

/// Deeper nesting is flattened into its parent. Serializing, dropping and
/// rendering the tree all recurse, so odd input must not decide the depth.
const MAX_DEPTH: usize = 32;

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(super) enum Node {
    Text(String),
    Element(Element),
}

#[derive(Debug, Default, Serialize)]
pub(super) struct Element {
    #[serde(rename = "t")]
    kind: &'static str,
    /// Heading level from 1 to 6.
    #[serde(skip_serializing_if = "Option::is_none")]
    level: Option<u8>,
    /// First number of an ordered list.
    #[serde(skip_serializing_if = "Option::is_none")]
    start: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    done: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    align: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    link: Option<Link>,
    #[serde(rename = "c", skip_serializing_if = "Vec::is_empty")]
    children: Vec<Node>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Link {
    /// An http, https or mailto address.
    Href(String),
    /// The ID of a record in the same collection.
    Record(String),
    /// Anything else. The browser shows it as text.
    Target(String),
}

struct Builder<'a> {
    files: &'a BTreeMap<&'a str, &'a str>,
    root: Vec<Node>,
    open: Vec<Element>,
    /// Open tags below the depth limit. Their content joins the deepest node.
    skipped: usize,
    /// Open links and images. HTML cannot nest links.
    links: usize,
}

/// Parse one record body. `files` maps the collection's file names to record IDs.
pub(super) fn tree(body: &str, files: &BTreeMap<&str, &str>) -> Vec<Node> {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut builder = Builder {
        files,
        root: Vec::new(),
        open: Vec::new(),
        skipped: 0,
        links: 0,
    };
    for event in Parser::new_ext(body, options) {
        builder.event(event);
    }
    builder.root
}

impl Builder<'_> {
    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(_) => self.end(),
            Event::Text(text)
            | Event::Html(text)
            | Event::InlineHtml(text)
            | Event::InlineMath(text)
            | Event::DisplayMath(text)
            | Event::FootnoteReference(text) => self.text(&text),
            Event::Code(text) => self.push(Node::Element(Element {
                kind: "code",
                children: vec![Node::Text(text.into_string())],
                ..Element::default()
            })),
            Event::SoftBreak => self.text("\n"),
            Event::HardBreak => self.push(leaf("br")),
            Event::Rule => self.push(leaf("hr")),
            Event::TaskListMarker(done) => self.push(Node::Element(Element {
                kind: "task",
                done: Some(done),
                ..Element::default()
            })),
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        // Lists and tables only make sense together with their items and cells.
        let levels: usize = match tag {
            Tag::Table(_) => 3,
            Tag::List(_) => 2,
            _ => 1,
        };
        if self.skipped > 0 || self.open.len().saturating_add(levels) > MAX_DEPTH {
            self.skipped = self.skipped.saturating_add(1);
            // Keep the words of flattened blocks apart.
            if !matches!(self.siblings().last(), Some(Node::Text(text)) if text.ends_with(' ')) {
                self.text(" ");
            }
            return;
        }
        let mut element = Element::default();
        element.kind = match tag {
            Tag::Paragraph => "p",
            Tag::Heading { level, .. } => {
                element.level = Some(match level {
                    pulldown_cmark::HeadingLevel::H1 => 1,
                    pulldown_cmark::HeadingLevel::H2 => 2,
                    pulldown_cmark::HeadingLevel::H3 => 3,
                    pulldown_cmark::HeadingLevel::H4 => 4,
                    pulldown_cmark::HeadingLevel::H5 => 5,
                    pulldown_cmark::HeadingLevel::H6 => 6,
                });
                "h"
            }
            Tag::BlockQuote(_) => "quote",
            Tag::CodeBlock(_) => "pre",
            Tag::HtmlBlock => "html",
            Tag::List(None) => "ul",
            Tag::List(start) => {
                element.start = start;
                "ol"
            }
            Tag::Item => "li",
            Tag::Table(columns) => {
                element.align = columns
                    .iter()
                    .map(|column| match column {
                        Alignment::None => "",
                        Alignment::Left => "left",
                        Alignment::Center => "center",
                        Alignment::Right => "right",
                    })
                    .collect();
                "table"
            }
            Tag::TableHead => "thead",
            Tag::TableRow => "tr",
            Tag::TableCell => "td",
            Tag::Emphasis => "em",
            Tag::Strong => "strong",
            Tag::Strikethrough => "del",
            Tag::Link {
                link_type,
                dest_url,
                ..
            } => {
                if self.links == 0 {
                    element.link = Some(self.link(link_type, &dest_url));
                }
                "a"
            }
            Tag::Image {
                link_type,
                dest_url,
                ..
            } => {
                if self.links == 0 {
                    element.link = Some(self.link(link_type, &dest_url));
                }
                "img"
            }
            // The remaining extensions are off.
            _ => "group",
        };
        if matches!(element.kind, "a" | "img") {
            self.links = self.links.saturating_add(1);
        }
        self.open.push(element);
    }

    fn end(&mut self) {
        if self.skipped > 0 {
            self.skipped = self.skipped.saturating_sub(1);
        } else if let Some(element) = self.open.pop() {
            if matches!(element.kind, "a" | "img") {
                self.links = self.links.saturating_sub(1);
            }
            self.push(Node::Element(element));
        }
    }

    fn siblings(&mut self) -> &mut Vec<Node> {
        self.open
            .last_mut()
            .map_or(&mut self.root, |element| &mut element.children)
    }

    fn push(&mut self, node: Node) {
        self.siblings().push(node);
    }

    fn text(&mut self, text: &str) {
        let siblings = self.siblings();
        if let Some(Node::Text(previous)) = siblings.last_mut() {
            previous.push_str(text);
        } else {
            siblings.push(Node::Text(text.to_owned()));
        }
    }

    fn link(&self, link_type: LinkType, url: &str) -> Link {
        if link_type == LinkType::Email {
            return Link::Href(format!("mailto:{url}"));
        }
        // An allow list. A scheme hidden behind whitespace or control
        // characters does not match and stays text.
        if url.split_once(':').is_some_and(|(scheme, _)| {
            ["http", "https", "mailto"]
                .iter()
                .any(|allowed| scheme.eq_ignore_ascii_case(allowed))
        }) {
            return Link::Href(url.to_owned());
        }
        let file = url.strip_prefix("./").unwrap_or(url);
        let file = file.split_once('#').map_or(file, |(file, _)| file);
        self.files
            .get(file)
            .copied()
            .or_else(|| {
                percent_decoded(file).and_then(|file| self.files.get(file.as_str()).copied())
            })
            .map_or_else(
                || Link::Target(url.to_owned()),
                |id| Link::Record(id.to_owned()),
            )
    }
}

fn leaf(kind: &'static str) -> Node {
    Node::Element(Element {
        kind,
        ..Element::default()
    })
}

fn percent_decoded(value: &str) -> Option<String> {
    let mut bytes = value.bytes();
    let mut decoded = Vec::with_capacity(value.len());
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let high = char::from(bytes.next()?).to_digit(16)?;
            let low = char::from(bytes.next()?).to_digit(16)?;
            decoded.push(u8::try_from(high.checked_mul(16)?.checked_add(low)?).ok()?);
        } else {
            decoded.push(byte);
        }
    }
    String::from_utf8(decoded).ok()
}
