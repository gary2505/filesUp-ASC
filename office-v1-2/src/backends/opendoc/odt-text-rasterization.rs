//! Windows Writer direct PNG text. Never use LCD coverage for PDF or
//! transparent output. Skia owns its strike cache, keyed by face, scaler
//! settings, transform and phase. Only typefaces are reused within a page.
#[path = "odt-text-origins.rs"]
mod origins;
use casual_doc_layout::text::GlyphRun;
use casual_doc_render::GlyphSource;
use image::RgbaImage;
use skia_safe::{
    AlphaType, ColorType, Font, FontHinting, FontMgr, ImageInfo, Paint, PixelGeometry,
    SurfaceProps, SurfacePropsFlags, Typeface, font::Edging, surfaces,
};
use std::collections::BTreeMap;

pub(super) struct WriterPng {
    dpi: f32,
    props: SurfaceProps,
    manager: FontMgr,
    faces: BTreeMap<(u32, u32), Typeface>,
}

impl WriterPng {
    pub(super) fn new(dpi: f32) -> Self {
        // LibreOffice config_host/config_skia.h.in, Windows SK_GAMMA_SRGB
        // and SK_GAMMA_CONTRAST. Skia uses exponent zero for sRGB.
        let props = SurfaceProps::new_with_text_properties(
            SurfacePropsFlags::empty(),
            PixelGeometry::RGBH,
            0.75,
            0.,
        );
        Self {
            dpi,
            props,
            manager: FontMgr::new(),
            faces: BTreeMap::new(),
        }
    }

    pub(super) fn draw(
        &mut self,
        run: &GlyphRun,
        fonts: &dyn GlyphSource,
        out: &mut RgbaImage,
    ) -> Option<()> {
        let index = fonts.face_index(run.font);
        let data = fonts.font_data(run.font)?;
        let face = skrifa::FontRef::from_index(data, index).ok()?;
        let glyphs = origins::position(run, face, self.dpi)?;
        if glyphs.ids.is_empty() {
            return Some(());
        }
        let key = (u32::from(run.font.0), index);
        if !self.faces.contains_key(&key) {
            if self.faces.len() >= 64 {
                return None;
            }
            let tf = self.manager.new_from_data(data, Some(index as usize))?;
            self.faces.insert(key, tf);
        }
        let size = run.size.to_device_px(self.dpi);
        let mut font = Font::new(self.faces.get(&key)?.clone(), size);
        font.set_edging(Edging::SubpixelAntiAlias)
            .set_subpixel(true)
            .set_baseline_snap(true)
            .set_hinting(FontHinting::Normal);
        let [r, g, b, a] = run.color;
        let mut paint = Paint::default();
        paint.set_argb(a, r, g, b);
        let info = ImageInfo::new(
            (out.width() as i32, out.height() as i32),
            ColorType::RGBA8888,
            AlphaType::Premul,
            None,
        );
        let mut target = surfaces::wrap_pixels(&info, out.as_mut(), None, Some(&self.props))?;
        target.canvas().draw_glyphs_at(
            &glyphs.ids,
            glyphs.origins.as_slice(),
            (0., 0.),
            &font,
            &paint,
        );
        Some(())
    }
}
