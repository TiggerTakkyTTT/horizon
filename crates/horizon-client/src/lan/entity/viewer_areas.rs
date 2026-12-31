//! Occupied entity chunks by the normal viewers whose conservative tracking area covers them.
//!
//! The map is updated when a viewer crosses a chunk or changes view distance. Each tick's
//! occupied chunks are visited once to transpose that persistent map into ordered candidate lists;
//! a moving viewer then visits only its candidates, in the level's chunk order. Exact distance,
//! player visibility, hidden-entity, and sent-chunk checks still run in `cells::sees`.

use super::Viewer;
use crate::fast_hash::{FxHashMap, FxHashSet};

/// Above this many viewer-to-chunk memberships, the ordered fallback is cheaper and safer than
/// retaining an oversized area map (for example, a server configured with an enormous view range).
const MAX_AREA_CHUNK_REFERENCES: u64 = 2_000_000;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Rect {
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Area {
    center: (i32, i32),
    reach: i32,
}

impl Area {
    fn rect(self) -> Rect {
        let (x, z) = self.center;
        Rect {
            x0: x.saturating_sub(self.reach),
            z0: z.saturating_sub(self.reach),
            x1: x.saturating_add(self.reach),
            z1: z.saturating_add(self.reach),
        }
    }

    fn cells(self) -> u64 {
        let width = 2 * u64::from(self.reach as u32) + 1;
        width.saturating_mul(width)
    }
}

/// The set of occupied chunks in one viewer's conservative area is implicit in `by_chunk`:
/// `by_chunk` also holds empty positions, so a chunk becoming occupied is picked up by the tick's
/// single chunk pass without rebuilding any viewer's area.
#[derive(Default)]
pub(super) struct ViewerAreas {
    by_viewer: FxHashMap<i32, Area>,
    by_chunk: FxHashMap<(i32, i32), Vec<i32>>,
    active_scratch: FxHashSet<i32>,
    changed: FxHashSet<i32>,
    areas_scratch: Vec<(i32, Area)>,
    stale_scratch: Vec<i32>,
    by_id_scratch: FxHashMap<i32, usize>,
    /// Tests: compare this index against the existing full sweep.
    #[cfg(test)]
    pub(super) off: bool,
}

impl ViewerAreas {
    /// Synchronizes normal player areas. False means two active normal viewers share an entity id
    /// or their areas exceed the map budget, so callers use the ordered fallback for this pass.
    pub(super) fn sync(&mut self, viewers: &[Viewer]) -> bool {
        self.active_scratch.clear();
        self.changed.clear();
        for viewer in viewers.iter().filter(|v| v.sources.is_none()) {
            if !self.active_scratch.insert(viewer.entity_id) {
                return false;
            }
        }
        self.areas_scratch.clear();
        self.areas_scratch.extend(
            viewers
                .iter()
                .filter(|v| v.sources.is_none())
                .map(|viewer| {
                    let center = (
                        (viewer.position[0].floor() as i32) >> 4,
                        (viewer.position[2].floor() as i32) >> 4,
                    );
                    (
                        viewer.entity_id,
                        Area {
                            center,
                            // `sees` caps entity range at the view distance. One extra chunk on each
                            // side covers an entity within the last block across a chunk boundary.
                            reach: viewer.view_distance.max(0).saturating_add(1),
                        },
                    )
                }),
        );
        if self
            .areas_scratch
            .iter()
            .map(|(_, area)| area.cells())
            .fold(0u64, u64::saturating_add)
            > MAX_AREA_CHUNK_REFERENCES
        {
            return false;
        }

        self.stale_scratch.clear();
        self.stale_scratch.extend(
            self.by_viewer
                .keys()
                .filter(|id| !self.active_scratch.contains(id))
                .copied(),
        );
        for stale_index in 0..self.stale_scratch.len() {
            let id = self.stale_scratch[stale_index];
            if let Some(old) = self.by_viewer.remove(&id) {
                self.remove(id, old.rect());
            }
        }

        for area_index in 0..self.areas_scratch.len() {
            let (id, area) = self.areas_scratch[area_index];
            if self.by_viewer.get(&id) == Some(&area) {
                continue;
            }
            self.changed.insert(id);
            if let Some(old) = self.by_viewer.insert(id, area) {
                self.remove_difference(id, old.rect(), area.rect());
                self.add_difference(id, area.rect(), old.rect());
            } else {
                self.add(id, area.rect());
            }
        }
        true
    }

    pub(super) fn changed(&self, id: i32) -> bool {
        self.changed.contains(&id)
    }

    /// Fills candidates in occupied chunk order. Empty or remote viewers get no candidates.
    pub(super) fn candidates(
        &mut self,
        chunks: &[(i32, i32)],
        viewers: &[Viewer],
        full_sweep: &[bool],
        candidates: &mut [Vec<usize>],
    ) {
        self.by_id_scratch.clear();
        for (index, viewer) in viewers.iter().enumerate() {
            if viewer.sources.is_none() && full_sweep[index] {
                self.by_id_scratch.insert(viewer.entity_id, index);
            }
        }
        for (chunk_index, &chunk) in chunks.iter().enumerate() {
            if let Some(viewers) = self.by_chunk.get(&chunk) {
                for id in viewers {
                    if let Some(&viewer_index) = self.by_id_scratch.get(id) {
                        candidates[viewer_index].push(chunk_index);
                    }
                }
            }
        }
    }

    fn add(&mut self, id: i32, area: Rect) {
        for x in area.x0..=area.x1 {
            for z in area.z0..=area.z1 {
                self.by_chunk.entry((x, z)).or_default().push(id);
            }
        }
    }

    fn remove(&mut self, id: i32, area: Rect) {
        for x in area.x0..=area.x1 {
            for z in area.z0..=area.z1 {
                let key = (x, z);
                let Some(viewers) = self.by_chunk.get_mut(&key) else {
                    continue;
                };
                if let Some(index) = viewers.iter().position(|&viewer| viewer == id) {
                    viewers.swap_remove(index);
                }
                let empty = viewers.is_empty();
                if empty {
                    self.by_chunk.remove(&key);
                }
            }
        }
    }

    /// Adds `area - covered`, touching only the newly entered chunk strips.
    fn add_difference(&mut self, id: i32, area: Rect, covered: Rect) {
        for strip in difference(area, covered).into_iter().flatten() {
            self.add(id, strip);
        }
    }

    fn remove_difference(&mut self, id: i32, area: Rect, covered: Rect) {
        for strip in difference(area, covered).into_iter().flatten() {
            self.remove(id, strip);
        }
    }
}

/// The nonempty rectangles of `a` outside `b`, at most four strips.
fn difference(a: Rect, b: Rect) -> [Option<Rect>; 4] {
    let x0 = a.x0.max(b.x0);
    let z0 = a.z0.max(b.z0);
    let x1 = a.x1.min(b.x1);
    let z1 = a.z1.min(b.z1);
    if x0 > x1 || z0 > z1 {
        return [Some(a), None, None, None];
    }
    [
        (a.x0 < x0).then(|| Rect { x1: x0 - 1, ..a }),
        (x1 < a.x1).then(|| Rect { x0: x1 + 1, ..a }),
        (a.z0 < z0).then(|| Rect {
            x0,
            x1,
            z1: z0 - 1,
            ..a
        }),
        (z1 < a.z1).then(|| Rect {
            x0,
            x1,
            z0: z1 + 1,
            ..a
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewer(id: i32, position: [f64; 3], distance: i32) -> Viewer<'static> {
        Viewer {
            entity_id: id,
            spectator: false,
            permission: 0,
            horizon: false,
            head_sync: false,
            general_entity: false,
            moved: true,
            position,
            view_distance: distance,
            chunks: Box::leak(Box::new(FxHashSet::default())),
            sources: None,
            tracker: Box::leak(Box::new(Default::default())),
            out: Box::leak(Box::new(Vec::new())),
            gone: None,
        }
    }

    #[test]
    fn chunk_crossing_and_radius_change_update_only_current_viewer_coverage() {
        let mut index = ViewerAreas::default();
        let first = viewer(1, [0.0, 64.0, 0.0], 1);
        let second = viewer(2, [160.0, 64.0, 0.0], 2);
        assert!(index.sync(&[first, second]));
        assert!(index.changed(1) && index.changed(2));
        assert_eq!(index.by_chunk.get(&(0, 0)).unwrap(), &[1]);
        assert_eq!(index.by_chunk.get(&(10, 0)).unwrap(), &[2]);

        let crossed = viewer(1, [16.0, 64.0, 0.0], 1);
        let widened = viewer(2, [160.0, 64.0, 0.0], 3);
        assert!(index.sync(&[crossed, widened]));
        assert!(index.changed(1) && index.changed(2));
        assert!(
            !index
                .by_chunk
                .get(&(-2, 0))
                .is_some_and(|ids| ids.contains(&1))
        );
        assert!(
            index
                .by_chunk
                .get(&(3, 0))
                .is_some_and(|ids| ids.contains(&1))
        );
        assert!(
            index
                .by_chunk
                .get(&(6, 0))
                .is_some_and(|ids| ids.contains(&2))
        );
        assert!(
            index
                .by_chunk
                .get(&(7, 0))
                .is_some_and(|ids| ids.contains(&2))
        );

        assert!(index.sync(&[
            viewer(1, [16.0, 64.0, 0.0], 1),
            viewer(2, [160.0, 64.0, 0.0], 3),
        ]));
        assert!(!index.changed(1) && !index.changed(2));

        assert!(index.sync(&[viewer(1, [16.0, 64.0, 0.0], 1)]));
        assert!(!index.by_chunk.values().any(|ids| ids.contains(&2)));
    }

    #[test]
    fn candidates_follow_occupied_chunk_order_and_only_include_full_sweeps() {
        let mut index = ViewerAreas::default();
        let viewers = [
            viewer(4, [0.0, 64.0, 0.0], 2),
            viewer(8, [160.0, 64.0, 0.0], 2),
        ];
        assert!(index.sync(&viewers));
        let chunks = [(10, 0), (0, 0), (1, 0), (9, 0)];
        let mut candidates = vec![Vec::new(); viewers.len()];
        index.candidates(&chunks, &viewers, &[true, false], &mut candidates);
        assert_eq!(candidates, [vec![1, 2], Vec::new()]);
    }

    #[test]
    fn duplicate_viewer_ids_request_the_ordered_fallback() {
        let mut index = ViewerAreas::default();
        assert!(!index.sync(&[
            viewer(4, [0.0, 64.0, 0.0], 2),
            viewer(4, [160.0, 64.0, 0.0], 2)
        ]));
    }

    #[test]
    fn oversized_view_areas_request_the_ordered_fallback() {
        let mut index = ViewerAreas::default();
        assert!(!index.sync(&[viewer(4, [0.0, 64.0, 0.0], i32::MAX)]));
        assert!(index.by_chunk.is_empty());
    }
}
