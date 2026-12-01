use std::collections::{HashMap, HashSet};

use wgpu::util::DeviceExt;

use crate::ViewCamera;
use crate::scene::{FLAG_CATEGORY_SHIFT, FLAG_OBJECT, Scene, SearchRoot, TypeMeta};

const BACKGROUND: u32 = 1 << 3;
const LIGHT: u32 = 1 << 4;
const ALWAYS: u32 = 1 << 5;

#[derive(Clone, Copy)]
struct Member {
    object: u32,
    kind: u32,
    layers: u32,
}

struct Marker {
    root: SearchRoot,
    members: Vec<Member>,
}

fn markers(scene: &Scene) -> Vec<Marker> {
    let mut markers: Vec<_> = scene
        .search_roots
        .iter()
        .map(|&root| Marker {
            root,
            members: Vec::new(),
        })
        .collect();
    let mut roots: HashMap<_, _> = markers
        .iter()
        .enumerate()
        .map(|(index, marker)| (marker.root.object_id, Some(index)))
        .collect();
    let parents: HashMap<_, _> = scene.objects.iter().map(|o| (o.id, o.parent)).collect();
    // A line or tilemap may emit many draw instances for a single object.
    let mut owners = HashMap::new();
    let mut record = |object, kind, layer| {
        if object != 0 {
            *owners.entry((object, kind)).or_insert(0u32) |= layer;
        }
    };
    for i in scene.below.iter().chain(&scene.above) {
        let layer = if i.flags & FLAG_OBJECT != 0 {
            1 << ((i.flags >> FLAG_CATEGORY_SHIFT) & 3)
        } else {
            ALWAYS
        };
        record(i.object_id, i.type_id, layer);
    }
    for i in &scene.backgrounds {
        record(i.object_id, i.type_id, BACKGROUND);
    }
    if let Some(lighting) = &scene.lighting {
        for light in lighting.points.iter().chain(&lighting.volumes) {
            record(light.owner_id, light.type_id, LIGHT);
        }
    }
    if let Some(wallholes) = &scene.wallholes {
        for hole in &wallholes.holes {
            record(hole.instance.object_id, hole.instance.type_id, ALWAYS);
        }
    }
    for ((object, kind), layers) in owners {
        if let Some(index) = nearest_root(object, &parents, &mut roots) {
            markers[index].members.push(Member {
                object,
                kind,
                layers,
            });
        }
    }
    markers
}

fn nearest_root(
    object: u32,
    parents: &HashMap<u32, Option<u32>>,
    roots: &mut HashMap<u32, Option<usize>>,
) -> Option<usize> {
    let mut path = Vec::new();
    let mut cursor = object;
    let root = loop {
        match roots.entry(cursor) {
            std::collections::hash_map::Entry::Occupied(entry) => break *entry.get(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                // A second visit before resolving the path means this export contains a cycle.
                entry.insert(None);
            }
        }
        path.push(cursor);
        let Some(parent) = parents.get(&cursor).copied().flatten() else {
            break None;
        };
        cursor = parent;
    };
    if root.is_some() {
        for id in path {
            roots.insert(id, root);
        }
    }
    root
}

fn visible_positions(
    markers: &[Marker],
    matches: &HashSet<u32>,
    types: &[u32],
    objects: &[u32],
    layers: u32,
) -> Vec<[f32; 2]> {
    use crate::visibility::bit_set;
    markers
        .iter()
        .filter(|m| {
            matches.contains(&m.root.type_id)
                && bit_set(types, m.root.type_id)
                && bit_set(objects, m.root.object_id)
                && m.members.iter().any(|v| {
                    v.layers & layers != 0 && bit_set(types, v.kind) && bit_set(objects, v.object)
                })
        })
        .map(|m| m.root.position)
        .collect()
}

pub(crate) struct SearchOverlay {
    markers: Vec<Marker>,
    matches: HashSet<u32>,
    instances: Option<wgpu::Buffer>,
    count: u32,
    pub dirty: bool,
    camera: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
}

impl SearchOverlay {
    pub(crate) fn buffer_bytes(&self) -> u64 {
        self.camera.size() + self.instances.as_ref().map_or(0, wgpu::Buffer::size)
    }
    pub fn new(device: &wgpu::Device, scene: &Scene, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("search.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("object search markers"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 8,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let camera = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("object search camera"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("object search camera"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera.as_entire_binding(),
            }],
        });
        Self {
            markers: markers(scene),
            matches: HashSet::new(),
            instances: None,
            count: 0,
            dirty: false,
            camera,
            bind_group,
            pipeline,
        }
    }

    pub fn set_types(&mut self, keys: &[String], types: &[TypeMeta]) -> bool {
        let keys: HashSet<_> = keys.iter().collect();
        let matches = types
            .iter()
            .enumerate()
            .filter(|(_, t)| keys.contains(&t.key))
            .map(|(i, _)| i as u32)
            .collect();
        if self.matches == matches {
            return false;
        }
        self.matches = matches;
        self.dirty = true;
        true
    }

    pub fn update(
        &mut self,
        device: &wgpu::Device,
        types: &[u32],
        objects: &[u32],
        categories: u32,
        backgrounds: bool,
        lights: bool,
    ) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let layers = categories
            | ALWAYS
            | (u32::from(backgrounds) * BACKGROUND)
            | (u32::from(lights) * LIGHT);
        let positions = if self.matches.is_empty() {
            Vec::new()
        } else {
            visible_positions(&self.markers, &self.matches, types, objects, layers)
        };
        self.count = positions.len() as u32;
        self.instances = (!positions.is_empty()).then(|| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("matching object positions"),
                contents: bytemuck::cast_slice(&positions),
                usage: wgpu::BufferUsages::VERTEX,
            })
        });
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, queue: &wgpu::Queue, camera: &ViewCamera) {
        let Some(instances) = &self.instances else {
            return;
        };
        let [width, height] = camera.viewport;
        let data = [
            camera.center[0],
            camera.center[1],
            2.0 / width,
            2.0 / height,
            camera.pixels_per_unit,
            0.0,
            0.0,
            0.0,
        ];
        queue.write_buffer(&self.camera, 0, bytemuck::cast_slice(&data));
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, instances.slice(..));
        pass.draw(0..6, 0..self.count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Instance, ObjectMeta};
    use crate::visibility::{object_bits, type_bits};
    use cu_world_map_core::{Export, GroupRegistry, ObjectSource, ViewSettings};

    #[test]
    fn rootless_cycles_have_no_search_marker() {
        let parents = HashMap::from([(1, Some(2)), (2, Some(1)), (3, Some(1))]);
        let mut roots = HashMap::new();
        assert_eq!(nearest_root(3, &parents, &mut roots), None);
        assert_eq!(roots, HashMap::from([(1, None), (2, None), (3, None)]));
    }

    #[test]
    fn every_visible_matching_root_appears_once_even_when_only_its_children_draw() {
        let export =
            Export::open_zip(include_bytes!("../../../fixtures/synthetic.cuwe.zip")).unwrap();
        let mut scene = crate::build_scene(&export, &GroupRegistry::embedded()).unwrap();
        let kind = scene
            .types
            .iter()
            .position(|t| t.group == "players")
            .unwrap() as u32;
        scene.search_roots = [1, 2, 3]
            .map(|id| SearchRoot {
                object_id: id,
                type_id: kind,
                position: [id as f32, 1.0],
            })
            .to_vec();
        scene.objects = (1..=5)
            .map(|id| ObjectMeta {
                id,
                parent: (id > 3).then_some(1),
                host_synced: matches!(id, 1 | 4 | 5),
                source_relevant: true,
                ..Default::default()
            })
            .collect();
        scene.above = [4, 4, 5, 2]
            .map(|id| Instance {
                object_id: id,
                type_id: kind,
                flags: FLAG_OBJECT,
                ..Default::default()
            })
            .to_vec();
        scene.below.clear();
        scene.backgrounds.clear();
        scene.wallholes = None;
        scene.lighting = None;
        let markers = markers(&scene);
        let query = HashSet::from([kind]);
        let mut settings = ViewSettings::default();
        let visible = |s: &ViewSettings, query: &HashSet<u32>| {
            visible_positions(
                &markers,
                query,
                &type_bits(s, &scene.types),
                &object_bits(s, &scene.objects, false, true),
                1,
            )
        };
        assert_eq!(visible(&settings, &query), [[1., 1.], [2., 1.]]);
        assert!(visible(&settings, &HashSet::new()).is_empty());
        settings.object_source = ObjectSource::Local;
        assert_eq!(visible(&settings, &query), [[2., 1.]]);
        settings.object_source = ObjectSource::HostSynced;
        assert_eq!(visible(&settings, &query), [[1., 1.]]);
        settings
            .types
            .insert(scene.types[kind as usize].key.clone(), false);
        assert!(visible(&settings, &query).is_empty());
    }
}
