//! CPU picking for hover and selection.
//!
//! Terrain and liquid are direct grid lookups. Objects are bucketed by chunk
//! from their draw bounds; only the bucket under the cursor is tested.

use std::collections::BTreeMap;

use crate::visibility::bit_set;
use serde::Serialize;

#[derive(Clone, Debug, Default)]
pub struct PickObject {
    pub id: u32,
    pub raw_id: i64,
    pub name: String,
    pub base_name: String,
    pub group: String,
    pub type_key: String,
    pub type_id: u32,
    pub bounds: [f32; 4],
    pub key: (i64, i64),
    pub tie: u64,
}

#[derive(Clone, Debug, Default)]
pub struct PickIndex {
    pub width: u32,
    pub height: u32,
    pub half_width: f32,
    pub half_height: f32,
    pub chunk_size: u32,
    pub blocks: Vec<u16>,
    pub fluid: Vec<u8>,
    pub block_names: Vec<String>,
    pub liquid_names: Vec<String>,
    pub objects: Vec<PickObject>,
    pub sync: Option<crate::sync_trust::SyncGrid>,
    pub buckets: BTreeMap<(i32, i32), Vec<usize>>,
}

#[derive(Debug, Serialize)]
pub struct PickBlock {
    pub x: i32,
    pub y: i32,
    pub block_id: u16,
    pub block_name: String,
    pub liquid: Option<String>,
    pub fluid_value: u8,
}

#[derive(Debug, Serialize)]
pub struct PickObjectView {
    pub id: i64,
    pub name: String,
    pub base_name: String,
    pub group: String,
    pub type_key: String,
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Default, Serialize)]
pub struct PickResult {
    pub sync: Option<crate::sync_trust::SyncPick>,
    pub block: Option<PickBlock>,
    pub objects: Vec<PickObjectView>,
}

pub struct PickWorld {
    pub width: u32,
    pub height: u32,
    pub half_width: f32,
    pub half_height: f32,
    pub chunk_size: u32,
    pub blocks: Vec<u16>,
    pub fluid: Vec<u8>,
    pub block_names: Vec<String>,
    pub liquid_names: Vec<String>,
    pub sync: Option<crate::sync_trust::SyncGrid>,
}

impl PickIndex {
    pub fn build(world: PickWorld, objects: Vec<PickObject>) -> Self {
        let mut buckets: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
        let chunk_size = world.chunk_size.max(1) as f32;
        let half_width = world.half_width;
        let half_height = world.half_height;
        for (index, object) in objects.iter().enumerate() {
            let min_cx = ((object.bounds[0] + half_width) / chunk_size).floor() as i32;
            let max_cx = ((object.bounds[2] + half_width) / chunk_size).floor() as i32;
            let min_cy = ((object.bounds[1] + half_height) / chunk_size).floor() as i32;
            let max_cy = ((object.bounds[3] + half_height) / chunk_size).floor() as i32;
            for cy in min_cy..=max_cy {
                for cx in min_cx..=max_cx {
                    buckets.entry((cx, cy)).or_default().push(index);
                }
            }
        }
        Self {
            width: world.width,
            height: world.height,
            half_width,
            half_height,
            chunk_size: chunk_size as u32,
            sync: world.sync,
            blocks: world.blocks,
            fluid: world.fluid,
            block_names: world.block_names,
            liquid_names: world.liquid_names,
            objects,
            buckets,
        }
    }

    pub fn pick(
        &self,
        world_x: f32,
        world_y: f32,
        visible_types: &[u32],
        visible_objects: &[u32],
    ) -> PickResult {
        self.pick_layers(
            world_x,
            world_y,
            Some((visible_types, visible_objects)),
            false,
            usize::MAX,
        )
    }

    pub(crate) fn pick_layers(
        &self,
        world_x: f32,
        world_y: f32,
        visibility: Option<(&[u32], &[u32])>,
        include_sync: bool,
        max_hits: usize,
    ) -> PickResult {
        let block_x = (world_x + self.half_width).floor() as i32;
        let block_y = (world_y + self.half_height).floor() as i32;
        let sync = if include_sync
            && (0..self.width as i32).contains(&block_x)
            && (0..self.height as i32).contains(&block_y)
        {
            self.sync
                .as_ref()
                .and_then(|grid| grid.pick(block_x, block_y))
        } else {
            None
        };
        let block = self
            .block_at(block_x, block_y)
            .map(|(block_id, fluid)| PickBlock {
                x: block_x,
                y: block_y,
                block_id,
                block_name: self
                    .block_names
                    .get(block_id as usize)
                    .cloned()
                    .unwrap_or_else(|| format!("#{block_id}")),
                fluid_value: fluid,
                liquid: (fluid > 0)
                    .then(|| self.liquid_names.get(fluid as usize - 1).cloned())
                    .flatten(),
            });

        let Some((visible_types, visible_objects)) = visibility else {
            return PickResult {
                block,
                sync,
                ..Default::default()
            };
        };
        let chunk = (
            (block_x / self.chunk_size.max(1) as i32),
            (block_y / self.chunk_size.max(1) as i32),
        );
        let mut candidates = Vec::new();
        if let Some(indices) = self.buckets.get(&chunk) {
            for index in indices {
                let object = &self.objects[*index];
                if !bit_set(visible_types, object.type_id)
                    || !bit_set(visible_objects, object.id)
                    || world_x < object.bounds[0]
                    || world_x > object.bounds[2]
                    || world_y < object.bounds[1]
                    || world_y > object.bounds[3]
                {
                    continue;
                }
                candidates.push(object);
            }
        }
        candidates.sort_by_key(|object| (object.key, object.tie));
        candidates.reverse();
        // Several visible sprite children can identify the same named root.
        let mut seen = std::collections::HashSet::new();
        let objects = candidates
            .into_iter()
            .filter(|object| max_hits == 1 || seen.insert(object.raw_id))
            .take(max_hits)
            .map(|object| PickObjectView {
                id: object.raw_id,
                name: object.name.clone(),
                base_name: object.base_name.clone(),
                group: object.group.clone(),
                type_key: object.type_key.clone(),
                x: (object.bounds[0] + object.bounds[2]) * 0.5,
                y: (object.bounds[1] + object.bounds[3]) * 0.5,
            })
            .collect();
        PickResult {
            block,
            objects,
            sync,
        }
    }

    fn block_at(&self, x: i32, y: i32) -> Option<(u16, u8)> {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return None;
        }
        let index = (x as u32 * self.height + y as u32) as usize;
        Some((
            *self.blocks.get(index)?,
            *self.fluid.get(index).unwrap_or(&0),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index() -> PickIndex {
        PickIndex::build(
            PickWorld {
                width: 8,
                height: 8,
                half_width: 4.0,
                half_height: 4.0,
                chunk_size: 4,
                sync: None,
                blocks: vec![1; 64],
                fluid: vec![0; 64],
                block_names: vec!["air".to_owned(), "stone".to_owned()],
                liquid_names: vec!["water".to_owned()],
            },
            vec![PickObject {
                id: 7,
                raw_id: -7,
                name: "Crate".to_owned(),
                base_name: "crate".to_owned(),
                group: "containers".to_owned(),
                type_key: "containers/crate".to_owned(),
                type_id: 1,
                bounds: [-0.5, -0.5, 0.5, 0.5],
                key: (0, 0),
                tie: 1,
            }],
        )
    }

    #[test]
    fn picks_block_and_object() {
        let result = index().pick(0.0, 0.0, &[0b11], &[0b1000_0000]);
        assert_eq!(result.block.as_ref().map(|block| block.block_id), Some(1));
        assert_eq!(result.objects.len(), 1);
        assert_eq!(result.objects[0].id, -7);
    }

    #[test]
    fn honors_visibility_bits() {
        let result = index().pick(0.0, 0.0, &[0b01], &[0b1000_0000]);
        assert!(result.objects.is_empty());
        let result = index().pick(0.0, 0.0, &[0b11], &[0b0]);
        assert!(result.objects.is_empty());
    }

    #[test]
    fn cursor_reads_block_and_sync_without_object_hits() {
        let mut index = index();
        let sync = serde_json::from_value(serde_json::json!({
            "role":"client", "sync_chunk_tiles":3, "grid":[3,3],
            "tiles":{"region_now":{"x":0,"y":0,"w":3,"h":3}}, "fluid":{"regions":[]}
        }))
        .unwrap();
        index.sync = crate::sync_trust::SyncGrid::build(&sync, index.width, index.height);
        let result = index.pick_layers(0., 0., None, true, 1);
        assert!(result.objects.is_empty() && result.block.is_some());
        assert!(result.sync.unwrap().in_region);
        // The last chunk extends one tile past the map edge.
        assert!(index.pick_layers(4., 0., None, true, 1).sync.is_none());
        let full = index.pick_layers(0., 0., Some((&[0b11], &[0b1000_0000])), true, usize::MAX);
        assert_eq!(full.objects.len(), 1);
        assert!(full.block.is_some() && full.sync.is_some());
    }

    #[test]
    fn outside_the_map_has_no_block() {
        let result = index().pick(100.0, 100.0, &[0b11], &[0b0]);
        assert!(result.block.is_none());
    }
}
