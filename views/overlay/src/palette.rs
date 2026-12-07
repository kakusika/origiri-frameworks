//! Pure OS-independent circular geometry and slot hit-testing for radial
//! palettes with a circular center stage surrounded by automatically packed,
//! staggered concentric slot rings.

use std::f32::consts::{PI, TAU};

/// Margin in logical pixels around the outer backing circle on each side of
/// the square palette canvas.
pub const PALETTE_CANVAS_MARGIN: f32 = 12.0;

/// Position and ring index of a single slot in a [`PaletteGeometry`] layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaletteSlotPosition {
    pub cx: f32,
    pub cy: f32,
    pub ring: usize,
}

/// Geometry of a circular radial palette in logical pixels.
///
/// Concentric rings are derived automatically from `inner_radius`,
/// `slot_radius`, and `slot_gap` so slots never overlap each other or the
/// center well.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaletteGeometry {
    pub inner_radius: f32,
    pub slot_radius: f32,
    pub slot_gap: f32,
}

impl Default for PaletteGeometry {
    fn default() -> Self {
        Self::new(96.0, 20.0, 6.0)
    }
}

impl PaletteGeometry {
    /// Builds [`PaletteGeometry`] from the inner well radius, individual slot
    /// radius, and minimum gap between slots (and between the center well and
    /// the innermost ring) in logical pixels.
    pub fn new(inner_radius: f32, slot_radius: f32, slot_gap: f32) -> Self {
        Self {
            inner_radius,
            slot_radius,
            slot_gap,
        }
    }

    /// Centerline radius in logical pixels for concentric ring `ring`
    /// (`0` is the innermost ring surrounding the center well).
    pub fn ring_radius(&self, ring: usize) -> f32 {
        let r_0 = self.inner_radius + self.slot_gap + self.slot_radius;
        let ring_step = self.slot_radius * 2.0 + self.slot_gap;
        r_0 + (ring as f32) * ring_step
    }

    /// Maximum number of non-overlapping circular slots that fit on `ring`.
    pub fn ring_capacity(&self, ring: usize) -> usize {
        let r = self.ring_radius(ring);
        let half_chord = self.slot_radius + self.slot_gap * 0.5;
        if r <= half_chord {
            1
        } else {
            ((PI / (half_chord / r).asin()).floor() as usize).max(1)
        }
    }

    /// Number of concentric rings required to hold `count` slots.
    pub fn ring_count(&self, count: usize) -> usize {
        if count == 0 {
            return 0;
        }
        let mut remaining = count;
        let mut rings = 0;
        while remaining > 0 {
            let cap = self.ring_capacity(rings);
            remaining = remaining.saturating_sub(cap);
            rings += 1;
        }
        rings
    }

    /// Radius of the circular outer backing disc enclosing all `count` slots
    /// with `slot_gap` padding outside the outermost ring.
    pub fn outer_backing_radius(&self, count: usize) -> f32 {
        if count == 0 {
            self.inner_radius + self.slot_gap
        } else {
            self.ring_radius(self.ring_count(count) - 1) + self.slot_radius + self.slot_gap
        }
    }

    /// Square canvas side length in logical pixels for `count` slots.
    pub fn canvas_size_for(&self, count: usize) -> f32 {
        (self.outer_backing_radius(count) + PALETTE_CANVAS_MARGIN) * 2.0
    }

    /// Computes non-overlapping, staggered concentric slot positions in canvas
    /// coordinates for `count` slots. Odd rings are angularly staggered by half
    /// a step for visual balance.
    pub fn slot_positions(&self, count: usize) -> Vec<PaletteSlotPosition> {
        if count == 0 {
            return Vec::new();
        }
        let half = self.canvas_size_for(count) * 0.5;
        let mut positions = Vec::with_capacity(count);
        let mut remaining = count;
        let mut ring = 0;
        while remaining > 0 {
            let n_k = remaining.min(self.ring_capacity(ring));
            let r_k = self.ring_radius(ring);
            let step = TAU / (n_k as f32);
            let stagger = if ring % 2 == 1 { step * 0.5 } else { 0.0 };
            for j in 0..n_k {
                let angle = (j as f32) * step + stagger;
                positions.push(PaletteSlotPosition {
                    cx: half + r_k * angle.sin(),
                    cy: half - r_k * angle.cos(),
                    ring,
                });
            }
            remaining -= n_k;
            ring += 1;
        }
        positions
    }

    /// Hit-tests pointer offset `(dx, dy)` from the palette center against
    /// each circular slot, returning `None` when `count == 0`, inside the
    /// center well (`dist <= inner_radius`), or outside every slot circle.
    pub fn slot_at(&self, dx: f32, dy: f32, count: usize) -> Option<usize> {
        if count == 0 {
            return None;
        }
        if dx * dx + dy * dy <= self.inner_radius * self.inner_radius {
            return None;
        }
        let half = self.canvas_size_for(count) * 0.5;
        let max_dist_sq = self.slot_radius * self.slot_radius;
        let mut best: Option<(usize, f32)> = None;
        for (i, pos) in self.slot_positions(count).into_iter().enumerate() {
            let sx = pos.cx - half;
            let sy = pos.cy - half;
            let ddx = dx - sx;
            let ddy = dy - sy;
            let d_sq = ddx * ddx + ddy * ddy;
            if d_sq <= max_dist_sq && best.is_none_or(|(_, best_d)| d_sq < best_d) {
                best = Some((i, d_sq));
            }
        }
        best.map(|(i, _)| i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_count_grows_across_concentric_rings() {
        let geom = PaletteGeometry::default();
        assert_eq!(geom.ring_count(0), 0);
        assert_eq!(geom.ring_count(10), 1);
        assert_eq!(geom.ring_count(20), 2);
        assert_eq!(geom.ring_count(40), 3);
    }

    #[test]
    fn slots_never_overlap_each_other_or_center_well() {
        let geom = PaletteGeometry::default();
        let min_slot_dist = geom.slot_radius * 2.0 + geom.slot_gap - 1e-2;
        let min_center_dist = geom.inner_radius + geom.slot_radius + geom.slot_gap - 1e-2;

        for count in [12, 20, 32] {
            let half = geom.canvas_size_for(count) * 0.5;
            let positions = geom.slot_positions(count);
            assert_eq!(positions.len(), count);

            for (i, p) in positions.iter().enumerate() {
                let dist_center = (p.cx - half).hypot(p.cy - half);
                assert!(
                    dist_center >= min_center_dist,
                    "slot {i} overlaps center well for count={count}: dist={dist_center} < {min_center_dist}"
                );
            }

            for i in 0..count {
                for j in (i + 1)..count {
                    let dist = (positions[i].cx - positions[j].cx)
                        .hypot(positions[i].cy - positions[j].cy);
                    assert!(
                        dist >= min_slot_dist,
                        "slots {i} and {j} overlap for count={count}: dist={dist} < {min_slot_dist}"
                    );
                }
            }
        }
    }

    #[test]
    fn slot_at_excludes_center_well_and_hits_multi_ring_slots() {
        let geom = PaletteGeometry::default();
        assert_eq!(geom.slot_at(0.0, -122.0, 0), None);
        // Inside center well always returns None.
        assert_eq!(geom.slot_at(0.0, 0.0, 20), None);
        assert_eq!(geom.slot_at(0.0, -geom.inner_radius, 20), None);

        // Every slot center in a 2-ring layout (20 slots) hits its own index.
        let half = geom.canvas_size_for(20) * 0.5;
        let positions = geom.slot_positions(20);
        assert!(positions.iter().any(|p| p.ring == 1));
        for (i, pos) in positions.iter().enumerate() {
            assert_eq!(geom.slot_at(pos.cx - half, pos.cy - half, 20), Some(i));
        }

        // Far outside the outer ring returns None.
        assert_eq!(geom.slot_at(500.0, 0.0, 20), None);
    }
}
