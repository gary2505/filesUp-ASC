# Animated GIFs in ODT · office-v1-2

## Short prompt

Isolate the reported 51,055 GIF-region differences against the frozen LibreOffice cache. Prove the export behavior with synthetic ODTs, then implement a deterministic, independent GIF source module for static output. Preserve live playback and every passing ODT/DOCX page. Change one domain at a time and report exact pixel counts and heatmaps.

## Research and review

**First principles.** A pixel inside an image rectangle can belong to the backdrop, a transformed edge or an overlapping glyph. The supplied 51,055 is a starting attribution. Compare source pixels, placement and final composition separately. Keep the supplied page baselines of 77,472 and 70,356 separate until the page and object mapping is known.

**Steelman.** The strongest case for reusing the existing preview is that selecting its first displayed frame may already match the export. Compare that frame with a raw descriptor bitmap and a logical-screen composite using an offset, asymmetric first image. If they match the real object equally, investigate visibility and geometry before replacing decoding. Reuse a bounded decoder that exposes uncomposited indices when possible.

**Red team.** Headless mode alone does not establish which draw branch ran. LibreOffice explicitly draws frame zero at destination size for printer/metafile output and has other branches. Match the cache producer's build and route before generalizing. [LibreOffice Animation::Draw](https://github.com/LibreOffice/core/blob/master/vcl/source/animate/Animation.cxx#L222-L234)

Import initializes mask and color separately. Initialization alone cannot establish whether a malformed image survives export. [LibreOffice GIF reader](https://github.com/LibreOffice/core/blob/master/vcl/source/filter/igif/gifread.cxx#L210-L236)

Control extensions can span comments and can target plain text. Overhang violates the descriptor bounds, so test it as recovery behavior. [GIF89a §§20–23 and appendices C–F](https://www.w3.org/Graphics/GIF/spec-gif89a.txt)

FilesUP already has two animation paths. All paths below are relative to the Rust engine at office-v1-2/.

- src/backends/opendoc/page-render.rs around 591 and 689–699 checks animation candidates and builds animated pages.
- vendor/casual-doc-odf/src/content.rs around 8136 and affine-raster.rs around 200 can transform animation before page rendering. Inspect original bytes before this conversion.
- vendor/casual-doc-odf/src/animated-preview.rs collects multiple decoded frames under playback budgets. Its candidate check accepts single GIFs too. Neither preview eligibility nor a failed playback decode establishes frame count.
- tests/odt-compatibility.rs around 423 requires red and blue frames at 120 and 240 ms. The affine preview test also protects fractional edge coverage. A global frame-zero replacement breaks these contracts.

## Updated TODO in execution order

### 1. Establish the failure before changing code

- [ ] Locate the two page records and original ODTs in the existing comparison workflow. Freeze D: references read-only. Record input and reference hashes, LO build, export filter, intermediate rasterizer if any, DPI, profile, fonts, page dimensions, alpha handling and comparator settings. Keep the current page grid. Flag missing provenance.
- [ ] Trace the comparator from page request to decoded pixels. Record whether it receives a still, APNG default image, first playback frame or SVG snapshot. Check missing resources, visibility, clipping, z-order and duplicate draws. If the comparator picked a later frame, correct that measurement separately before assigning decoder work.
- [ ] For each object record existing ID, resource hash, logical size, descriptor count, first rectangle, palette, transparency, destination and transform. Map every diff cluster to a candidate owner using isolated renders and matched background controls. Track overlaps once and keep unresolved pixels visible. Never subtract 51,055 from both totals.

### 2. Build independent reference cases

Use one minimal ODT per variable, with an asymmetric pattern and visibly different second frame. Store new references separately using the same export chain. Save expected raw indices, mask, bounds and final pixels. Compare at native size before testing resampling.

| Done | Fixture | Decision |
| --- | --- | --- |
| [ ] | Full-size red then blue, vary delays and loops | Identify visible frame and repeatability |
| [ ] | Single GIF87a, single GIF89a with GCE, multiple images without GCE | Verify static versus animated dispatch |
| [ ] | Offset partial frame zero on a larger screen | Distinguish stretched descriptor from padded or offset composition |
| [ ] | Transparent index over two backgrounds, flag off, duplicate RGB entries | Verify index-based mask polarity and backdrop |
| [ ] | Comment before image, intervening plain text, later GCE | Verify control scope and reset |
| [ ] | Conflicting local/global tables, interlaced odd height | Verify palette priority and row order independently |
| [ ] | Code-width boundary, full dictionary with deferred clear | Verify exact index stream |
| [ ] | Vary disposal and background independently | Check static invariance |
| [ ] | Truncated first data with and without transparency, damaged tail, overhang | Record rejection, clipping or actual fill for each |
| [ ] | Fractional scale, crop, rotation and skew separately, with matching still controls | Identify geometry and sampling owner before any transform change |
| [ ] | Repeated resource, mixed GIF and static objects, more than 120 frames | Detect state leaks, lost objects and preview-limit misclassification |

### 3. Freeze the module boundary

- [ ] Select static export or interactive preview explicitly before any destructive conversion. Preserve original media for both. Keep existing UI → CoreBridge → Policy Engine → Rust routing. No new UI, plugins, global switches or filename heuristics.
- [ ] Classify once at import from validated bytes. Count image descriptors by walking bounded blocks and skipping compressed sub-blocks, never by searching for marker bytes. Cache immutable metadata per resource. One image uses static decoding, two or more use the GIF source, zero or uncertain counts use a documented invalid-input outcome. Keep APNG/WebP behavior intact.
- [ ] Give each element one prepared route. GIF owns source selection and decoding only. Return descriptor dimensions, straight color plane, optional binary opacity plane and diagnostics. Pass immutable DPI, canvas transform and color profile explicitly. Keep object geometry in the draw request. No format checks during painting.
- [ ] Use the existing image sampler for color and mask. Transformed-image code owns placement, rotation, skew and clipping. Apply each transform once. Keep layout, glyph rasterization, gradients and strokes independent. Draw directly to the target and keep vectors native. No intermediate vector PNGs.

### 4. Implement only behavior supported by the fixtures

- [ ] Decode only descriptor zero for static animated output. Verify local-before-global palette, LSB-first LZW, deferred clear and interlace passes starting at rows 0/4/2/1 with strides 8/8/4/2. Reuse tested primitives. Bound byte reads, dimensions, allocations and work with checked arithmetic.
- [ ] Apply only the applicable enabled GCE transparent index. Emit opacity 0 or 255 without dithering, smoothing or premultiplication. Check scaled color and mask separately. Keep geometric edge coverage distinct from source opacity.
- [ ] Test the raw frame stretched to the object without logical-screen padding, background fill, disposal, timers or later-frame composition. Adopt it where the verified export path supports it. Check unread areas against transparent or white fill predictions. Preserve rejection when the reference rejects the asset.
- [ ] Require a rotated fixture verdict before changing rotation. If raw pixels match and transformed pixels fail, open a separate transformed-image task with the paired still control. No GIF-specific sampling, page exceptions, coordinate patches or tuning.

### 5. Verify and close

- [ ] After each isolated change run module fixtures, existing playback and affine tests, all automated tests and both full corpora. Repeat cold and warm renders and compare decoded pixel hashes. Reject any newly changed passing page or unexplained worsening elsewhere.
- [ ] Publish before/after counts and heatmaps by page, object and domain for GIF, static images, transformed images, layout, gradients, strokes and glyph rasterization. Show unresolved counts and reconcile disjoint ownership with the exact page diff. Report dimension mismatches separately. Keep original references unchanged.
- [ ] Close GIF work only with zero GIF-owned differences, no unresolved GIF overlaps, passing fixtures and preserved playback. Record any revised attribution with evidence. Continue with transformed images, gradients, strokes and text rasterization independently until both pages reach zero. Keep existing layout and DOCX results protected.
