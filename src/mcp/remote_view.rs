//! Short-lived, row-only remote Explorer frames for an authorized local map.
use egui::Rect;
use rbx_dom_weak::types::Ref;
use rustudio_core::doc::Document;
use rustudio_core::time::Instant;
use serde_json::{json, Value as J};

#[derive(Clone)]
struct Row {
    instance: Ref,
    rect: Rect,
    path: String,
    class: String,
}

#[derive(Clone)]
pub struct Frame {
    id: u64,
    document_id: u64,
    revision: u64,
    expires: Instant,
    rows: Vec<Row>,
}

impl Frame {
    pub fn capture(
        id: u64,
        doc: &Document,
        rects: &[(Ref, Rect)],
        now: Instant,
    ) -> Result<(Self, J), String> {
        let mut rows = Vec::new();
        for (r, rect) in rects {
            if !rect.is_finite() || !rect.is_positive() {
                continue;
            }
            let Some(inst) = doc.dom.get_by_ref(*r) else {
                continue;
            };
            rows.push(Row {
                instance: *r,
                rect: *rect,
                path: super::tree::path(doc, *r),
                class: inst.class.to_string(),
            });
            if rows.len() >= 500 {
                break;
            }
        }
        if rows.is_empty() {
            return Err("No Explorer rows are visible for remote selection.".into());
        }
        let expires = now + std::time::Duration::from_secs(30);
        let payload = json!({
            "frame": id,
            "expires_in_seconds": 30,
            "document_revision": doc.revision,
            "rows": rows.iter().map(|row| json!({
                "path": row.path,
                "class": row.class,
                "id": super::tree::id(row.instance),
                "x": row.rect.min.x,
                "y": row.rect.min.y,
                "width": row.rect.width(),
                "height": row.rect.height(),
                "center_x": row.rect.center().x,
                "center_y": row.rect.center().y
            })).collect::<Vec<_>>()
        });
        Ok((
            Self {
                id,
                document_id: doc.id,
                revision: doc.revision,
                expires,
                rows,
            },
            payload,
        ))
    }

    pub fn select(
        &self,
        frame_id: u64,
        x: f32,
        y: f32,
        doc: &Document,
        now: Instant,
    ) -> Result<(Ref, String, String), String> {
        if self.id != frame_id
            || now >= self.expires
            || doc.id != self.document_id
            || doc.revision != self.revision
        {
            return Err("Frame expired or map changed; generate a new remote preview.".into());
        }
        if !x.is_finite() || !y.is_finite() || x.abs() > 100_000.0 || y.abs() > 100_000.0 {
            return Err("Invalid remote selection coordinates.".into());
        }
        let Some(row) = self
            .rows
            .iter()
            .find(|row| row.rect.contains(egui::pos2(x, y)))
        else {
            return Err("Empty row".into());
        };
        let Some(inst) = doc.dom.get_by_ref(row.instance) else {
            return Err("Object removed".into());
        };
        Ok((row.instance, row.path.clone(), inst.class.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustudio_core::doc::Document;

    #[test]
    fn remote_frame_selects_only_a_row_and_expires() {
        let doc = Document::new_place();
        let row = doc.workspace().expect("Workspace");
        let now = Instant::now();
        let rect = Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(120.0, 28.0));
        let (frame, payload) = Frame::capture(7, &doc, &[(row, rect)], now).unwrap();
        assert_eq!(payload["frame"], 7);
        assert_eq!(frame.select(7, 30.0, 30.0, &doc, now).unwrap().0, row);
        assert!(frame
            .select(7, 200.0, 200.0, &doc, now)
            .unwrap_err()
            .contains("Empty row"));
        assert!(frame
            .select(
                7,
                30.0,
                30.0,
                &doc,
                now + std::time::Duration::from_secs(31)
            )
            .unwrap_err()
            .contains("expired"));
        assert!(frame.select(8, 30.0, 30.0, &doc, now).is_err());
    }

    #[test]
    fn remote_frame_is_bound_to_document_revision() {
        let mut doc = Document::new_place();
        let row = doc.workspace().expect("Workspace");
        let now = Instant::now();
        let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(100.0, 24.0));
        let (frame, _) = Frame::capture(3, &doc, &[(row, rect)], now).unwrap();
        doc.revision += 1;
        assert!(frame
            .select(3, 20.0, 10.0, &doc, now)
            .unwrap_err()
            .contains("map changed"));
    }
}
