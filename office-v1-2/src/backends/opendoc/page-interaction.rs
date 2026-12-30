// SPDX-License-Identifier: Apache-2.0
// Native adapter for OpenDoc's LayoutSnapshot/editor caret contract.
use super::OpenDocBackend;
use crate::*;
use casual_doc_layout::{
    hittest::{Direction, LayoutSnapshot},
    model::{ModelPos, ModelRange},
    units::{Point, Rect, Twip},
};
use casual_doc_edit::Pos;
use casual_doc_model::v1::node_plain_text;
use unicode_segmentation::UnicodeSegmentation;

fn invalid(message: &str) -> OfficeError {
    OfficeError::new(ErrorCode::InvalidPosition, message)
}

fn page_rect(page: u32, rect: Rect) -> PageRect {
    PageRect {
        page: page.saturating_sub(1) as usize,
        x: f64::from(rect.origin.x.0) / 20.0,
        y: f64::from(rect.origin.y.0) / 20.0,
        width: f64::from(rect.size.width.0) / 20.0,
        height: f64::from(rect.size.height.0) / 20.0,
    }
}

impl OpenDocBackend {
    fn moved_position(&self, position: &Position, direction: NavigationDirection, goal_x: Option<f64>) -> OfficeResult<Position> {
        use NavigationDirection::*;
        let pos = self.position(position)?;
        let entries = self.body_entries();
        let index = entries.iter().position(|(p, _)| p.id == pos.node).ok_or_else(|| invalid("Unknown caret"))?;
        let text = node_plain_text(&entries[index].0.inlines);
        let offset = pos.offset as usize;
        let snapshot = LayoutSnapshot::new(&self.viewer.as_ref().unwrap().layout);
        let model = ModelPos::new(pos.node, pos.offset);
        let next = match direction {
            Up | Down => snapshot.move_vertical(model, if matches!(direction, Up) { Direction::Up } else { Direction::Down }, goal_x.map(|x| Twip((x * 20.0).round() as i32))),
            LineStart | LineEnd => snapshot.line_edge(model, matches!(direction, LineEnd)),
            PageUp | PageDown => snapshot.caret_rect(model).and_then(|(page, rect)| {
                let target = if matches!(direction, PageUp) { page.saturating_sub(1).max(1) } else { (page + 1).min(self.viewer.as_ref().unwrap().layout.pages.len() as u32) };
                snapshot.hit_test(target, Point::new(goal_x.map(|x| Twip((x * 20.0).round() as i32)).unwrap_or(rect.origin.x), rect.origin.y)).map(|hit| hit.pos)
            }),
            DocStart => entries.first().map(|(p, _)| ModelPos::new(p.id, 0)),
            DocEnd => entries.last().map(|(p, _)| ModelPos::new(p.id, node_plain_text(&p.inlines).len() as u32)),
            Left | WordLeft if offset > 0 => {
                let at = if matches!(direction, WordLeft) {
                    text.unicode_word_indices().filter(|(i, _)| *i < offset).map(|(i, _)| i).last().unwrap_or(0)
                } else { text.grapheme_indices(true).filter(|(i, _)| *i < offset).map(|(i, _)| i).last().unwrap_or(0) };
                Some(ModelPos::new(pos.node, at as u32))
            },
            Right | WordRight if offset < text.len() => {
                let at = if matches!(direction, WordRight) {
                    text.unicode_word_indices().map(|(i, _)| i).find(|i| *i > offset).unwrap_or(text.len())
                } else { text.grapheme_indices(true).map(|(i, _)| i).find(|i| *i > offset).unwrap_or(text.len()) };
                Some(ModelPos::new(pos.node, at as u32))
            },
            Left | WordLeft if index > 0 => Some(ModelPos::new(entries[index - 1].0.id, node_plain_text(&entries[index - 1].0.inlines).len() as u32)),
            Right | WordRight if index + 1 < entries.len() => Some(ModelPos::new(entries[index + 1].0.id, 0)),
            ParagraphUp if offset > 0 => Some(ModelPos::new(pos.node, 0)),
            ParagraphUp if index > 0 => Some(ModelPos::new(entries[index - 1].0.id, 0)),
            ParagraphDown if index + 1 < entries.len() => Some(ModelPos::new(entries[index + 1].0.id, 0)),
            ParagraphDown => Some(ModelPos::new(pos.node, text.len() as u32)),
            _ => None,
        }.unwrap_or(model);
        Ok(self.public_position(Pos::new(next.node, next.offset)))
    }

    pub(super) fn interact(&mut self, request: &SurfaceRequest, previous: Option<&Selection>) -> OfficeResult<SurfaceState> {
        self.ensure_layout()?;
        if matches!(request, SurfaceRequest::PageText { .. } | SurfaceRequest::CopyPages { .. }) {
            let selected_text = match request {
                SurfaceRequest::PageText { pages } => self.page_plan(pages)?.text,
                SurfaceRequest::CopyPages { pages, cut } => {
                    self.copy_pages(pages, *cut)?;
                    String::new()
                }
                _ => unreachable!(),
            };
            return Ok(SurfaceState {
                range_rects: Vec::new(), selection: previous.cloned(), caret: None, highlights: Vec::new(),
                selected_text, goal_x: None, preview: None, damage: None,
            });
        }
        if let SurfaceRequest::RangeRects { ranges } = request {
            if ranges.len() > 200 {
                return Err(OfficeError::limit("Read at most 200 ranges per request"));
            }
            let layout = LayoutSnapshot::new(&self.viewer.as_ref().unwrap().layout);
            let mut range_rects = Vec::with_capacity(ranges.len());
            for range in ranges {
                let start = self.position(&range.start)?;
                let end = self.position(&range.end)?;
                let a = ModelPos::new(start.node, start.offset);
                let b = ModelPos::new(end.node, end.offset);
                let mut rects: Vec<_> = if start == end {
                    Vec::new()
                } else {
                    layout.selection_rects(ModelRange::new(a, b))
                        .into_iter().map(|(page, rect)| page_rect(page, rect)).collect()
                };
                if rects.is_empty() {
                    if let Some((page, rect)) = layout.caret_rect(a) {
                        rects.push(page_rect(page, rect));
                    }
                }
                range_rects.push(rects);
            }
            return Ok(SurfaceState {
                range_rects, selection: previous.cloned(), caret: None, highlights: Vec::new(),
                selected_text: String::new(), goal_x: None, preview: None, damage: None,
            });
        }
        let first = self.body_entries().first().map(|(p, _)| Position { paragraph: self.public_id(p.id), utf8_offset: 0 });
        let mut selection = previous.cloned().or_else(|| first.map(|p| Selection { anchor: p.clone(), focus: p }));
        let mut goal = None;
        match request {
            SurfaceRequest::RangeRects { .. } | SurfaceRequest::PageText { .. } | SurfaceRequest::CopyPages { .. } => unreachable!(),
            SurfaceRequest::Selection { selection: next } => { if next.is_some() { selection = next.clone(); } },
            SurfaceRequest::HitTest { page, x, y, extend, clicks } => {
                if !x.is_finite() || !y.is_finite() || x.abs() > 100_000.0 || y.abs() > 100_000.0 {
                    return Err(invalid("Invalid page coordinates"));
                }
                let snapshot = LayoutSnapshot::new(&self.viewer.as_ref().unwrap().layout);
                if *page >= self.viewer.as_ref().unwrap().layout.pages.len() { return Err(invalid("No such page")); }
                if let Some(hit) = snapshot.hit_test((*page + 1) as u32, Point::new(Twip((x * 20.0).round() as i32), Twip((y * 20.0).round() as i32))) {
                    let focus = self.public_position(Pos::new(hit.pos.node, hit.pos.offset));
                    let mut anchor = if *extend { selection.as_ref().map(|s| s.anchor.clone()).unwrap_or_else(|| focus.clone()) } else { focus.clone() };
                    let mut focus = focus;
                    if *clicks >= 2 {
                        let entries = self.body_entries();
                        let p = entries.iter().find(|(p, _)| p.id == hit.pos.node).ok_or_else(|| invalid("Unknown paragraph"))?.0;
                        let text = node_plain_text(&p.inlines);
                        let (start, end) = if *clicks >= 3 { (0, text.len()) } else {
                            text.split_word_bound_indices().find(|(i, word)| *i <= hit.pos.offset as usize && *i + word.len() > hit.pos.offset as usize)
                                .map(|(i, word)| (i, i + word.len())).unwrap_or((hit.pos.offset as usize, hit.pos.offset as usize))
                        };
                        anchor.utf8_offset = start as u32;
                        focus.utf8_offset = end as u32;
                    }
                    selection = Some(Selection { anchor, focus });
                    self.last_edit = None;
                }
            },
            SurfaceRequest::Move { direction, extend, goal_x } => {
                if goal_x.is_some_and(|x| !x.is_finite() || x.abs() > 100_000.0) { return Err(invalid("Invalid caret column")); }
                if let Some(current) = &selection {
                    let (start, end) = self.ordered_selection(current)?;
                    let vertical = matches!(direction, NavigationDirection::Up | NavigationDirection::Down | NavigationDirection::PageUp | NavigationDirection::PageDown);
                    if vertical {
                        goal = goal_x.or_else(|| LayoutSnapshot::new(&self.viewer.as_ref().unwrap().layout)
                            .caret_rect(ModelPos::new(self.position(&current.focus).ok()?.node, current.focus.utf8_offset))
                            .map(|(_, rect)| f64::from(rect.origin.x.0) / 20.0));
                    }
                    let focus = if !extend && start != end && matches!(direction, NavigationDirection::Left | NavigationDirection::Right) {
                        self.public_position(if matches!(direction, NavigationDirection::Left) { start } else { end })
                    } else { self.moved_position(&current.focus, *direction, goal)? };
                    selection = Some(Selection { anchor: if *extend { current.anchor.clone() } else { focus.clone() }, focus });
                    self.last_edit = None;
                }
            },
            SurfaceRequest::SelectAll => {
                let entries = self.body_entries();
                if let (Some((first, _)), Some((last, _))) = (entries.first(), entries.last()) {
                    selection = Some(Selection {
                        anchor: Position { paragraph: self.public_id(first.id), utf8_offset: 0 },
                        focus: Position { paragraph: self.public_id(last.id), utf8_offset: node_plain_text(&last.inlines).len() as u32 },
                    });
                }
                self.last_edit = None;
            },
        }
        let mut result = SurfaceState { range_rects: Vec::new(), selection: selection.clone(), caret: None, highlights: Vec::new(), selected_text: String::new(), goal_x: goal, preview: None, damage: None };
        if let Some(selection) = &selection {
            let (start, end) = self.ordered_selection(selection)?;
            let focus = self.position(&selection.focus)?;
            let snapshot = LayoutSnapshot::new(&self.viewer.as_ref().unwrap().layout);
            result.caret = snapshot.caret_rect(ModelPos::new(focus.node, focus.offset)).map(|(page, rect)| page_rect(page, rect));
            if start != end {
                result.highlights = snapshot.selection_rects(ModelRange::new(ModelPos::new(start.node, start.offset), ModelPos::new(end.node, end.offset)))
                    .into_iter().map(|(page, rect)| page_rect(page, rect)).collect();
                let entries = self.body_entries();
                let mut inside = false;
                let mut pieces = Vec::new();
                for (p, _) in entries {
                    if p.id == start.node { inside = true; }
                    if inside {
                        let text = node_plain_text(&p.inlines);
                        let from = if p.id == start.node { start.offset as usize } else { 0 };
                        let to = if p.id == end.node { end.offset as usize } else { text.len() };
                        pieces.push(text.get(from..to).ok_or_else(|| invalid("Invalid selection range"))?.to_owned());
                    }
                    if p.id == end.node { break; }
                }
                result.selected_text = pieces.join("\n");
            }
        }
        if self.viewer.as_ref().is_some_and(|viewer| !viewer.changed_pages.is_empty()) {
            if let Some(caret) = &result.caret { result.preview = self.page_preview(caret.page)?; }
            let pages = self.layout_pages()?;
            result.damage = Some(PageDamage {
                revision: Revision(0),
                changed_pages: std::mem::take(&mut self.viewer.as_mut().unwrap().changed_pages).into_iter().collect(),
                pages,
            });
        }
        Ok(result)
    }
}
