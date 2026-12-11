//! Rustudio logo, bundled primitive artwork, and Tabler class glyphs.

use egui::{Painter, Rect, Sense, Vec2};

/// The same embedded artwork is used in the chrome and native window icon.
const LOGO_PNG: &[u8] = include_bytes!("../assets/icons/rustudio-256.png");
/// Compact 64x64 December logo variant (~8 KB) used for the corner logo and window icon.
const CHRISTMAS_LOGO_PNG: &[u8] = include_bytes!("../assets/icons/rustudio-christmas-64.png");

pub fn paint_logo(p: &Painter, r: Rect) {
    let id = egui::Id::new("rustudio-app-icon");
    let texture = p
        .ctx()
        .data_mut(|data| data.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let rgba = logo_rgba(64);
            let image = egui::ColorImage::from_rgba_unmultiplied([64, 64], &rgba);
            let texture =
                p.ctx()
                    .load_texture("rustudio-app-icon", image, egui::TextureOptions::LINEAR);
            p.ctx()
                .data_mut(|data| data.insert_temp(id, texture.clone()));
            texture
        });
    p.image(
        texture.id(),
        r,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

pub fn logo(ui: &mut egui::Ui, size: f32) {
    let festive = crate::christmas::is_active();
    let sense = if festive { Sense::click() } else { Sense::hover() };
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), sense);
    paint_logo(ui.painter(), r);
    if festive {
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            crate::christmas::trigger(ui.ctx());
        }
    }
}

/// RGBA pixels of the logo for the window icon.
pub fn logo_rgba(size: u32) -> Vec<u8> {
    let bytes = if crate::christmas::is_active() { CHRISTMAS_LOGO_PNG } else { LOGO_PNG };
    let image = image::load_from_memory(bytes)
        .expect("embedded Rustudio icon must be a valid PNG")
        .to_rgba8();
    if image.width() == size && image.height() == size {
        return image.into_raw();
    }
    image::imageops::resize(&image, size, size, image::imageops::FilterType::Lanczos3).into_raw()
}

/// Monotonic visual revision bumped when the active Icon Pack changes.
#[inline]
pub fn rev() -> u64 {
    rustudio_engine::ti::icon_pack_rev()
}

/// Small icon for a class in the Explorer and dialogs: checks active Icon Pack
/// overrides first (bitmap PNG, sprite-sheet atlas cell, or glyph/color remap),
/// else bundled primitive artwork or its Tabler glyph in its family's colour.
pub fn paint_class_icon(p: &Painter, r: Rect, class: &str) {
    paint_instance_icon(p, r, class, None);
}

/// Paints an instance icon in Explorer, checking active Icon Pack overrides
/// first (including runtime Modern/Classic Studio icons) before falling back to
/// RusTudio's bundled primitive shape artwork and Tabler class glyphs.
pub fn paint_instance_icon(p: &Painter, r: Rect, class: &str, shape: Option<u32>) {
    if let Some(ov) = crate::addons::resolve_class_icon(class) {
        match ov {
            crate::addons::ClassIconOverride::Bitmap { rev, key, bytes } => {
                if rustudio_engine::ti::paint_cached_bitmap(
                    p,
                    r,
                    "addon-class-icon",
                    rev,
                    &key,
                    &bytes,
                ) {
                    return;
                }
            }
            crate::addons::ClassIconOverride::AtlasCell { rev, key, bytes, index } => {
                if rustudio_engine::ti::paint_cached_atlas_cell(
                    p,
                    r,
                    "addon-class-atlas",
                    rev,
                    &key,
                    &bytes,
                    index,
                ) {
                    return;
                }
            }
            crate::addons::ClassIconOverride::Glyph { glyph, color } => {
                let (default_name, default_color) = crate::class_icons::icon_for(class);
                let name = glyph.as_deref().unwrap_or(default_name);
                let col = color.unwrap_or(default_color);
                rustudio_engine::ti::paint(p, r.expand(1.0), name, col);
                return;
            }
        }
    }
    if paint_part_icon(p, r, class, shape) { return; }
    let (name, color) = crate::class_icons::icon_for(class);
    rustudio_engine::ti::paint(p, r.expand(1.0), name, color);
}

pub fn class_icon(ui: &mut egui::Ui, class: &str, size: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_class_icon(ui.painter(), r, class);
}

/// Shape-dependent Part artwork, also used for dedicated primitive classes.
pub fn paint_part_icon(p: &Painter, r: Rect, class: &str, shape: Option<u32>) -> bool {
    let Some((name, bytes)) = part_artwork(class, shape) else { return false; };
    let id = egui::Id::new(("primitive-icon", name));
    let texture = p.ctx().data_mut(|data| data.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let rgba = image::load_from_memory(bytes).expect("embedded primitive icon").to_rgba8();
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
            let texture = p.ctx().load_texture(name, image, egui::TextureOptions::LINEAR);
            p.ctx().data_mut(|data| data.insert_temp(id, texture.clone()));
            texture
        });
    p.image(texture.id(), r, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
    true
}

fn part_artwork(class: &str, shape: Option<u32>) -> Option<(&'static str, &'static [u8])> {
    Some(match (class, shape) {
        ("WedgePart", _) | ("Part", Some(3)) => ("Wedge", include_bytes!("../assets/icons/parts/WedgePart.png")),
        ("CornerWedgePart", _) | ("Part", Some(4)) => ("CornerWedge", include_bytes!("../assets/icons/parts/CornerWedgePart.png")),
        ("TrussPart", _) => ("Truss", include_bytes!("../assets/icons/parts/TrussPart.png")),
        ("Part", Some(0)) => ("Sphere", include_bytes!("../assets/icons/parts/Sphere.png")),
        ("Part", Some(2)) => ("Cylinder", include_bytes!("../assets/icons/parts/Cylinder.png")),
        _ => return None,
    })
}
