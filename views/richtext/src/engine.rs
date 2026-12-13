//! Parley + swash backed rich-text layout and rasterizer.
//!
//! Replaces the word-split `HorizontalLayout` approach with a real text layout
//! engine:
//! - Proper Unicode line breaking (including CJK without spaces) and system
//!   font fallback via `parley` / `fontique`.
//! - First-class `InlineBox` reservation with `VerticalAlign::MIDDLE`, so tall
//!   embedded widgets expand their line height and stay vertically aligned with
//!   surrounding text instead of overflowing below the line.
//! - Exact `(x, y, width, height)` coordinates for every embedded element,
//!   allowing the Slint view to overlay real widgets in a stable order without
//!   recreating or reordering them on resize.

use origiri_richtext_flow::{Block, ElementId, Inline, TextStyle};
use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontStyle, FontWeight, GenericFamily,
    InlineBox, InlineBoxKind, Layout, LayoutContext, LineHeight, PositionedLayoutItem,
    StyleProperty, VerticalAlign,
};
use swash::FontRef;
use swash::scale::image::Content;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::zeno::Format;

/// Horizontal breathing room (in logical px) added symmetrically on each side
/// of an inline embedded element so widgets do not collide with adjacent glyphs.
const INLINE_BOX_MARGIN_X: f32 = 4.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct SpanBrush {
    mark: bool,
    strikeout: bool,
}

/// Logical-pixel placement of a single embedded element within the rendered
/// document.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedBox {
    pub id: ElementId,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Visual options for rendering a document.
#[derive(Debug, Clone, Copy)]
pub struct RenderOptions {
    /// Maximum layout width in logical pixels.
    pub max_width: f32,
    /// Base body font size in logical pixels.
    pub font_size: f32,
    /// Pixel density multiplier (e.g. `2.0` for crisp HiDPI text).
    pub scale: f32,
    /// Foreground text color (straight RGBA8).
    pub text_color: [u8; 4],
    /// Highlight background color for `TextStyle::mark` (straight RGBA8).
    pub mark_color: [u8; 4],
}

/// Result of laying out and rasterizing a sequence of [`Block`]s.
#[derive(Debug, Clone)]
pub struct RenderedDocument {
    /// Pixel width of `rgba`.
    pub pixel_width: u32,
    /// Pixel height of `rgba`.
    pub pixel_height: u32,
    /// Logical width in Slint `px`.
    pub logical_width: f32,
    /// Logical height in Slint `px`.
    pub logical_height: f32,
    /// Straight RGBA8 pixel buffer (`pixel_width * pixel_height * 4` bytes).
    pub rgba: Vec<u8>,
    /// Embedded elements in their deterministic document order.
    pub placed_elements: Vec<PlacedBox>,
    /// Total visual line count across all blocks.
    pub line_count: usize,
    /// Number of rendered blocks.
    pub block_count: usize,
}

/// Reusable Parley + swash engine. Keep one instance alive across resizes to
/// avoid re-scanning system fonts on every frame.
pub struct RichTextEngine {
    font_cx: FontContext,
    layout_cx: LayoutContext<SpanBrush>,
    scale_cx: ScaleContext,
}

impl Default for RichTextEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl RichTextEngine {
    pub fn new() -> Self {
        Self {
            font_cx: FontContext::new(),
            layout_cx: LayoutContext::new(),
            scale_cx: ScaleContext::new(),
        }
    }

    /// Lays out `blocks` within `options.max_width`, rasterizes all styled
    /// text runs into an RGBA8 buffer, and returns exact logical coordinates
    /// for every [`Inline::Element`].
    pub fn render(
        &mut self,
        blocks: &[Block],
        options: RenderOptions,
        element_size: impl Fn(ElementId) -> (f32, f32),
    ) -> RenderedDocument {
        let scale = options.scale.max(1.0);
        let max_width = options.max_width.max(64.0);
        let max_advance_px = max_width * scale;

        let mut block_layouts: Vec<(Layout<SpanBrush>, f32)> = Vec::with_capacity(blocks.len());
        let mut element_order: Vec<ElementId> = Vec::new();

        for block in blocks {
            let (block_font_size, block_weight, gap_after) = match block.kind {
                "heading" => (
                    options.font_size * 1.45,
                    FontWeight::BOLD,
                    options.font_size * 0.55,
                ),
                "subheading" => (
                    options.font_size * 1.18,
                    FontWeight::SEMI_BOLD,
                    options.font_size * 0.4,
                ),
                _ => (options.font_size, FontWeight::NORMAL, options.font_size * 0.75),
            };

            let mut text = String::new();
            let mut spans: Vec<(std::ops::Range<usize>, TextStyle)> = Vec::new();
            let mut inline_boxes: Vec<InlineBox> = Vec::new();

            for inline in &block.content {
                match inline {
                    Inline::Text { content, style } => {
                        let start = text.len();
                        text.push_str(content);
                        let end = text.len();
                        if end > start {
                            spans.push((start..end, TextStyle::from_style_id(*style)));
                        }
                    }
                    Inline::Element { id } => {
                        let (w, h) = element_size(*id);
                        element_order.push(*id);
                        inline_boxes.push(InlineBox {
                            id: *id,
                            kind: InlineBoxKind::InFlow,
                            index: text.len(),
                            width: (w + INLINE_BOX_MARGIN_X * 2.0) * scale,
                            height: h * scale,
                            baseline: None,
                            vertical_align: VerticalAlign::MIDDLE,
                        });
                    }
                }
            }

            let mut builder = self.layout_cx.ranged_builder(
                &mut self.font_cx,
                &text,
                scale,
                true,
            );
            builder.push_default(StyleProperty::FontFamily(FontFamily::from(
                GenericFamily::SansSerif,
            )));
            builder.push_default(StyleProperty::FontSize(block_font_size));
            builder.push_default(StyleProperty::FontWeight(block_weight));
            builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(1.45)));
            builder.push_default(StyleProperty::Brush(SpanBrush::default()));

            for (range, st) in &spans {
                if st.bold {
                    builder.push(StyleProperty::FontWeight(FontWeight::BOLD), range.clone());
                }
                if st.italic {
                    builder.push(StyleProperty::FontStyle(FontStyle::Italic), range.clone());
                }
                if st.mark || st.strikeout {
                    builder.push(
                        StyleProperty::Brush(SpanBrush {
                            mark: st.mark,
                            strikeout: st.strikeout,
                        }),
                        range.clone(),
                    );
                }
            }

            for ibox in inline_boxes {
                builder.push_inline_box(ibox);
            }

            let mut layout = builder.build(&text);
            layout.break_all_lines(Some(max_advance_px));
            layout.align(Alignment::Start, AlignmentOptions::default());

            block_layouts.push((layout, gap_after * scale));
        }

        let mut total_height_px = 0.0f32;
        let mut line_count = 0usize;
        for (idx, (layout, gap_after)) in block_layouts.iter().enumerate() {
            total_height_px += layout.height();
            line_count += layout.len();
            if idx + 1 < block_layouts.len() {
                total_height_px += *gap_after;
            }
        }

        let pixel_width = (max_advance_px.ceil() as u32).max(1);
        let pixel_height = (total_height_px.ceil() as u32).max(1);
        let logical_width = pixel_width as f32 / scale;
        let logical_height = pixel_height as f32 / scale;

        let mut rgba = vec![0u8; (pixel_width as usize) * (pixel_height as usize) * 4];
        let mut placed_map: Vec<(usize, PlacedBox)> = Vec::new();
        let mut next_order_idx = 0usize;

        let mut y_offset_px = 0.0f32;
        for (idx, (layout, gap_after)) in block_layouts.iter().enumerate() {
            for line in layout.lines() {
                let line_metrics = line.metrics();

                for item in line.items() {
                    match item {
                        PositionedLayoutItem::GlyphRun(glyph_run) => {
                            let run = glyph_run.run();
                            let style = glyph_run.style();
                            let run_metrics = run.font_metrics();
                            let baseline_y = y_offset_px + glyph_run.baseline();

                            if style.brush.mark {
                                let x0 = glyph_run.offset().floor() as i32;
                                let x1 = (glyph_run.offset() + glyph_run.advance()).ceil() as i32;
                                let y0 = (baseline_y - run_metrics.ascent).floor() as i32;
                                let y1 = (baseline_y + run_metrics.descent).ceil() as i32;
                                fill_rect(
                                    &mut rgba,
                                    pixel_width,
                                    pixel_height,
                                    x0,
                                    y0,
                                    x1,
                                    y1,
                                    options.mark_color,
                                );
                            }

                            let font_data = run.font();
                            if let Some(font_ref) = FontRef::from_index(
                                font_data.data.as_ref(),
                                font_data.index as usize,
                            ) {
                                let coords: Vec<i16> = run
                                    .normalized_coords()
                                    .iter()
                                    .map(|c| c.to_bits())
                                    .collect();
                                let mut scaler = self
                                    .scale_cx
                                    .builder(font_ref)
                                    .size(run.font_size())
                                    .hint(true)
                                    .normalized_coords(&coords)
                                    .build();

                                let embolden = if run.synthesis().embolden() {
                                    run.font_size() * 0.02
                                } else {
                                    0.0
                                };
                                let skew = run.synthesis().skew().unwrap_or(0.0);

                                let mut render = Render::new(&[
                                    Source::ColorOutline(0),
                                    Source::ColorBitmap(StrikeWith::BestFit),
                                    Source::Outline,
                                ]);
                                render.format(Format::Alpha);
                                if embolden > 0.0 {
                                    render.embolden(embolden);
                                }
                                if skew != 0.0 {
                                    render.transform(Some(swash::zeno::Transform::skew(
                                        swash::zeno::Angle::from_degrees(skew),
                                        swash::zeno::Angle::ZERO,
                                    )));
                                }

                                for glyph in glyph_run.positioned_glyphs() {
                                    let gx = glyph.x;
                                    let gy = y_offset_px + glyph.y;
                                    let Some(image) = render.render(&mut scaler, glyph.id as u16)
                                    else {
                                        continue;
                                    };
                                    let left = gx.round() as i32 + image.placement.left;
                                    let top = gy.round() as i32 - image.placement.top;
                                    let gw = image.placement.width as i32;
                                    let gh = image.placement.height as i32;

                                    match image.content {
                                        Content::Mask => {
                                            blit_mask(
                                                &mut rgba,
                                                pixel_width,
                                                pixel_height,
                                                left,
                                                top,
                                                gw,
                                                gh,
                                                &image.data,
                                                options.text_color,
                                            );
                                        }
                                        Content::Color => {
                                            blit_rgba(
                                                &mut rgba,
                                                pixel_width,
                                                pixel_height,
                                                left,
                                                top,
                                                gw,
                                                gh,
                                                &image.data,
                                            );
                                        }
                                        Content::SubpixelMask => {}
                                    }
                                }
                            }

                            if style.brush.strikeout {
                                let x0 = glyph_run.offset().floor() as i32;
                                let x1 = (glyph_run.offset() + glyph_run.advance()).ceil() as i32;
                                let strike_y = baseline_y - run_metrics.strikethrough_offset;
                                let thickness = run_metrics.strikethrough_size.max(scale);
                                let y0 = (strike_y - thickness * 0.5).round() as i32;
                                let y1 = (y0 + thickness.round().max(1.0) as i32).max(y0 + 1);
                                fill_rect(
                                    &mut rgba,
                                    pixel_width,
                                    pixel_height,
                                    x0,
                                    y0,
                                    x1,
                                    y1,
                                    options.text_color,
                                );
                            }

                            let _ = line_metrics;
                        }
                        PositionedLayoutItem::InlineBox(ibox) => {
                            let (el_w, el_h) = element_size(ibox.id);
                            let placed = PlacedBox {
                                id: ibox.id,
                                x: ibox.x / scale + INLINE_BOX_MARGIN_X,
                                y: (y_offset_px + ibox.y) / scale,
                                width: el_w,
                                height: el_h,
                            };
                            // Match against original document order so element
                            // indices remain stable across resizes.
                            let order_pos = element_order[next_order_idx..]
                                .iter()
                                .position(|&eid| eid == ibox.id)
                                .map(|rel| next_order_idx + rel)
                                .unwrap_or(next_order_idx);
                            next_order_idx = next_order_idx.max(order_pos + 1);
                            placed_map.push((order_pos, placed));
                        }
                    }
                }
            }

            y_offset_px += layout.height();
            if idx + 1 < block_layouts.len() {
                y_offset_px += *gap_after;
            }
        }

        placed_map.sort_by_key(|(order_pos, _)| *order_pos);
        let placed_elements = placed_map.into_iter().map(|(_, p)| p).collect();

        RenderedDocument {
            pixel_width,
            pixel_height,
            logical_width,
            logical_height,
            rgba,
            placed_elements,
            line_count,
            block_count: blocks.len(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fill_rect(
    buf: &mut [u8],
    bw: u32,
    bh: u32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    color: [u8; 4],
) {
    let min_x = x0.max(0).min(bw as i32);
    let max_x = x1.max(0).min(bw as i32);
    let min_y = y0.max(0).min(bh as i32);
    let max_y = y1.max(0).min(bh as i32);
    for y in min_y..max_y {
        for x in min_x..max_x {
            blend_pixel(buf, bw, x as u32, y as u32, color);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blit_mask(
    buf: &mut [u8],
    bw: u32,
    bh: u32,
    left: i32,
    top: i32,
    gw: i32,
    gh: i32,
    mask: &[u8],
    color: [u8; 4],
) {
    for row in 0..gh {
        let dy = top + row;
        if dy < 0 || dy >= bh as i32 {
            continue;
        }
        for col in 0..gw {
            let dx = left + col;
            if dx < 0 || dx >= bw as i32 {
                continue;
            }
            let cov = mask[(row * gw + col) as usize];
            if cov == 0 {
                continue;
            }
            let a = ((color[3] as u16 * cov as u16 + 127) / 255) as u8;
            blend_pixel(buf, bw, dx as u32, dy as u32, [color[0], color[1], color[2], a]);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blit_rgba(
    buf: &mut [u8],
    bw: u32,
    bh: u32,
    left: i32,
    top: i32,
    gw: i32,
    gh: i32,
    src: &[u8],
) {
    for row in 0..gh {
        let dy = top + row;
        if dy < 0 || dy >= bh as i32 {
            continue;
        }
        for col in 0..gw {
            let dx = left + col;
            if dx < 0 || dx >= bw as i32 {
                continue;
            }
            let i = ((row * gw + col) as usize) * 4;
            let px = [src[i], src[i + 1], src[i + 2], src[i + 3]];
            if px[3] == 0 {
                continue;
            }
            blend_pixel(buf, bw, dx as u32, dy as u32, px);
        }
    }
}

fn blend_pixel(buf: &mut [u8], bw: u32, x: u32, y: u32, src: [u8; 4]) {
    let idx = ((y as usize) * (bw as usize) + (x as usize)) * 4;
    let sa = src[3] as f32 / 255.0;
    if sa <= 0.0 {
        return;
    }
    let da = buf[idx + 3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0 {
        return;
    }
    for c in 0..3 {
        let sc = src[c] as f32 / 255.0;
        let dc = buf[idx + c] as f32 / 255.0;
        let out_c = (sc * sa + dc * da * (1.0 - sa)) / out_a;
        buf[idx + c] = (out_c.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    buf[idx + 3] = (out_a.clamp(0.0, 1.0) * 255.0).round() as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Inline {
        Inline::Text {
            content: s.to_owned(),
            style: 0,
        }
    }

    #[test]
    fn wraps_japanese_text_without_spaces() {
        let mut engine = RichTextEngine::new();
        let blocks = vec![Block {
            kind: "paragraph",
            content: vec![text(
                "日本語の長文テキストはスペースを含まないため、単語分割だけでは折り返せません。Parleyを使えば自然な位置で複数行に折り返されます。",
            )],
        }];
        let doc = engine.render(
            &blocks,
            RenderOptions {
                max_width: 240.0,
                font_size: 18.0,
                scale: 1.0,
                text_color: [255, 255, 255, 255],
                mark_color: [255, 220, 100, 120],
            },
            |_| (0.0, 0.0),
        );
        assert!(
            doc.line_count >= 3,
            "expected Japanese paragraph to wrap into >=3 lines, got {}",
            doc.line_count
        );
    }

    #[test]
    fn tall_inline_elements_fit_within_document_bounds_and_keep_order_across_resizes() {
        let mut engine = RichTextEngine::new();
        let blocks = vec![Block {
            kind: "paragraph",
            content: vec![
                text("前方の文章 "),
                Inline::Element { id: 10 },
                text(" 中間の文章 "),
                Inline::Element { id: 20 },
                text(" さらに長い文章が続いて折り返しが発生します "),
                Inline::Element { id: 30 },
                text(" 末尾の文章。"),
            ],
        }];

        let sizes = |id: ElementId| match id {
            10 => (80.0, 32.0),
            20 => (110.0, 44.0),
            30 => (90.0, 28.0),
            _ => (60.0, 24.0),
        };

        for width in [600.0, 340.0, 220.0, 480.0, 180.0, 520.0] {
            let doc = engine.render(
                &blocks,
                RenderOptions {
                    max_width: width,
                    font_size: 18.0,
                    scale: 2.0,
                    text_color: [240, 240, 240, 255],
                    mark_color: [200, 100, 100, 100],
                },
                sizes,
            );
            let ids: Vec<ElementId> = doc.placed_elements.iter().map(|p| p.id).collect();
            assert_eq!(ids, vec![10, 20, 30], "element order changed at width={width}");
            for p in &doc.placed_elements {
                assert!(p.y >= -0.5, "element {} above top at width={width}: y={}", p.id, p.y);
                assert!(
                    p.y + p.height <= doc.logical_height + 1.0,
                    "element {} overflowed bottom at width={width}: y+h={} > {}",
                    p.id,
                    p.y + p.height,
                    doc.logical_height
                );
            }
        }
    }
}
