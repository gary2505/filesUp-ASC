//! Fixture-owned grayscale ownership masks. Zero means unresolved or overlapping.
//! A missing mask must never turn an unclassified difference into a passing result.
use image::{GrayImage, RgbaImage};
use std::path::Path;

const OWNERS: [&str; 9] = [
    "unresolved",
    "text_layout",
    "static_image",
    "animated_gif",
    "transformed_image",
    "gradient",
    "stroke",
    "text_raster",
    "shape_unsplit",
];

pub fn compare(
    reference: &RgbaImage,
    native: &RgbaImage,
    output: &Path,
    page: usize,
) -> serde_json::Value {
    let mask = std::env::var_os("FILESUP_ODT_DOMAIN_MASKS").and_then(|root| {
        let path = Path::new(&root).join(format!("domains-{page}.png"));
        path.exists()
            .then(|| image::open(path).unwrap().into_luma8())
    });
    if let Some(mask) = &mask {
        assert_eq!(
            mask.dimensions(),
            reference.dimensions(),
            "ownership mask size"
        );
    }
    let mut counts = [0u64; OWNERS.len()];
    let width = reference.width().min(native.width());
    let height = reference.height().min(native.height());
    let heatmap = GrayImage::from_fn(width, height, |x, y| {
        let a = reference.get_pixel(x, y);
        let b = native.get_pixel(x, y);
        if a != b {
            let owner = mask
                .as_ref()
                .map_or(0, |m| usize::from(m.get_pixel(x, y)[0]));
            counts[owner] += 1;
        }
        image::Luma([a
            .0
            .into_iter()
            .zip(b.0)
            .map(|(l, r)| l.abs_diff(r))
            .max()
            .unwrap()])
    });
    heatmap
        .save(output.join(format!("difference-{page}.png")))
        .unwrap();
    let mut result = serde_json::json!({"mask_available": mask.is_some()});
    for (name, count) in OWNERS.into_iter().zip(counts) {
        result[name] = count.into();
    }
    result
}
