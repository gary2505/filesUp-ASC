//! Writer exports defaults even when the corresponding objects are absent.
//! Project only known inactive settings. The original XML remains authoritative.
use super::{OFFICE, STYLE, TEXT};
use roxmltree::{Document, Node};
use std::{collections::HashSet, ops::Range};

const DRAW: &str = "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0";
const FO: &str = "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0";
const LO: &str = "urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0";

#[derive(Default)]
pub(super) struct Usage {
    notes: bool,
    sequences: bool,
    connectors: bool,
    drawing_text: bool,
    referenced: HashSet<String>,
}

fn length(v: &str) -> bool {
    ["in", "pt", "mm", "cm", "pc"].iter().any(|u| {
        v.strip_suffix(u)
            .and_then(|n| n.parse::<f64>().ok())
            .is_some_and(|n| n.is_finite() && n >= 0.)
    })
}

fn separator(n: Node) -> bool {
    !n.has_children()
        && n.attributes().all(|a| {
            a.namespace() == Some(STYLE)
                && match a.name() {
                    "width" | "distance-before-sep" | "distance-after-sep" => length(a.value()),
                    "adjustment" => matches!(a.value(), "left" | "center" | "right"),
                    "rel-width" => a
                        .value()
                        .strip_suffix('%')
                        .and_then(|x| x.parse::<u8>().ok())
                        .is_some_and(|x| x <= 100),
                    "color" => a
                        .value()
                        .strip_prefix('#')
                        .is_some_and(|x| x.len() == 6 && x.bytes().all(|b| b.is_ascii_hexdigit())),
                    "line-style" => matches!(a.value(), "solid" | "dashed" | "dotted" | "none"),
                    _ => false,
                }
        })
}

fn declarations(n: Node) -> bool {
    n.attributes().len() == 0
        && n.children().all(|c| {
            c.is_text() && c.text().unwrap_or_default().trim().is_empty()
                || c.has_tag_name((TEXT, "sequence-decl"))
                    && !c.has_children()
                    && c.attributes().len() == 2
                    && c.attribute((TEXT, "name"))
                        .is_some_and(|s| !s.trim().is_empty())
                    && c.attribute((TEXT, "display-outline-level")) == Some("0")
        })
}

fn graphic_defaults(n: Node) -> bool {
    n.children().all(|c| {
        c.has_tag_name((STYLE, "tab-stops")) && !c.has_children() && c.attributes().len() == 0
    }) && n.attributes().all(|a| {
        matches!(
            (a.namespace(), a.name(), a.value()),
            (Some(STYLE), "text-autospace", "ideograph-alpha")
                | (Some(STYLE), "line-break", "strict")
                | (Some(STYLE), "writing-mode", "lr-tb")
                | (Some(STYLE), "font-independent-line-spacing", "false")
                | (Some(LO), "tab-stop-distance", "0in")
        )
    })
}

impl Usage {
    pub fn scan(docs: &[(&str, Document)]) -> Self {
        let mut result = Self::default();
        for n in docs
            .iter()
            .flat_map(|(_, d)| d.descendants())
            .filter(Node::is_element)
        {
            result.notes |= n.has_tag_name((TEXT, "note"));
            result.sequences |=
                n.has_tag_name((TEXT, "sequence")) || n.has_tag_name((TEXT, "sequence-ref"));
            result.connectors |= n.has_tag_name((DRAW, "connector"));
            result.drawing_text |= n.has_tag_name((DRAW, "text-box"))
                || (n.has_tag_name((TEXT, "p")) || n.has_tag_name((TEXT, "h")))
                    && n.has_children()
                    && n.ancestors()
                        .any(|p| p.tag_name().namespace() == Some(DRAW));
            for a in n
                .attributes()
                .filter(|a| a.name().ends_with("style-name") || a.name() == "class-names")
            {
                result
                    .referenced
                    .extend(a.value().split_whitespace().map(str::to_owned));
            }
        }
        result
    }

    pub fn patches(&self, xml: &Document) -> Vec<(Range<usize>, Vec<u8>)> {
        let mut out = Vec::new();
        for n in xml.descendants().filter(Node::is_element) {
            let Some(p) = n.parent_element() else {
                continue;
            };
            if !self.notes
                && n.has_tag_name((STYLE, "footnote-sep"))
                && p.has_tag_name((STYLE, "page-layout-properties"))
                && separator(n)
                || !self.sequences
                    && n.has_tag_name((TEXT, "sequence-decls"))
                    && p.has_tag_name((OFFICE, "text"))
                    && declarations(n)
                || !self.drawing_text
                    && n.has_tag_name((STYLE, "paragraph-properties"))
                    && p.has_tag_name((STYLE, "default-style"))
                    && p.attribute((STYLE, "family")) == Some("graphic")
                    && graphic_defaults(n)
            {
                out.push((n.range(), Vec::new()));
                continue;
            }
            let unused = n.has_tag_name((STYLE, "text-properties"))
                && p.has_tag_name((STYLE, "style"))
                && p.attribute((STYLE, "family")) == Some("paragraph")
                && p.attribute((STYLE, "name"))
                    .is_some_and(|s| !s.is_empty() && !self.referenced.contains(s));
            let graphic = n.has_tag_name((STYLE, "graphic-properties"))
                && p.attribute((STYLE, "family")) == Some("graphic");
            for a in n.attributes() {
                let v = a.value();
                let inactive = match (a.namespace(), a.name()) {
                    (Some(TEXT), "use-soft-page-breaks") => {
                        n.has_tag_name((OFFICE, "text")) && matches!(v, "true" | "false")
                    }
                    (
                        Some(DRAW),
                        "start-line-spacing-horizontal"
                        | "end-line-spacing-horizontal"
                        | "start-line-spacing-vertical"
                        | "end-line-spacing-vertical",
                    ) => graphic && !self.connectors && length(v),
                    (Some(DRAW), "text-style-name") => {
                        !self.drawing_text
                            && !v.is_empty()
                            && (n.has_tag_name((DRAW, "custom-shape"))
                                || n.has_tag_name((DRAW, "frame"))
                                    && n.children().any(|c| c.has_tag_name((DRAW, "image"))))
                    }
                    (Some(FO), "min-width" | "min-height") => {
                        graphic
                            && !self.drawing_text
                            && length(v)
                            && n.attribute((DRAW, "auto-grow-height")) == Some("false")
                    }
                    (Some(FO), "wrap-option") => {
                        graphic && !self.drawing_text && matches!(v, "wrap" | "no-wrap")
                    }
                    (
                        Some(STYLE),
                        "font-family-generic"
                        | "font-family-generic-asian"
                        | "font-family-generic-complex",
                    ) => {
                        unused
                            && matches!(
                                v,
                                "swiss" | "roman" | "system" | "modern" | "decorative" | "script"
                            )
                    }
                    (Some(STYLE), "font-pitch" | "font-pitch-asian" | "font-pitch-complex") => {
                        unused && matches!(v, "fixed" | "variable")
                    }
                    (Some(STYLE), "font-size-asian") => unused && length(v) && !v.starts_with("0"),
                    _ => false,
                };
                if inactive {
                    out.push((a.range(), Vec::new()));
                }
            }
        }
        out
    }
}
