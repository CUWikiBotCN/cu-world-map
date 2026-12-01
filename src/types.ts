export interface ExporterInfo {
  name: string
  version: string
}

export interface GameInfo {
  product: string
  version: string
  unity: string
}

export interface LayerInfo {
  index: number
  title: string
  override: string | null
}

export interface WorldSize {
  width: number
  height: number
  chunk_width: number
  chunk_height: number
  chunk_size: number
  half_width: number
  half_height: number
}

export interface CameraInfo {
  position: [number, number, number]
  orthographic_size: number
}

export interface ExportCounts {
  chunks: number
  chunk_width: number
  chunk_height: number
  objects: number
  tilemaps: number
  placements: number
  sprites: number
  sprite_pngs: number
  materials: number
  textures: number
  liquids: number
  liquid_cells: number
  solid_blocks: number
  palette_tiles: number
  tile_assets: number
  xform_extra: number
  block_damage: number
}

export interface FileSummary {
  count: number
  uncompressed_bytes: number
}

export interface RenderSummary {
  has_render: boolean
  falloff_lookup: boolean
  post_processing: boolean
  view: boolean
  screen_passes: boolean
  extra_sprites: boolean
  notes: string[]
}

export interface ExportSummary {
  format: string
  schema_version: number
  exporter: ExporterInfo
  game: GameInfo
  created_utc: string | null
  layer: LayerInfo
  size: WorldSize
  camera: CameraInfo | null
  counts: ExportCounts
  files: FileSummary
  render: RenderSummary
  warnings: string[]
}

export interface SceneStats {
  block_instances: number
  liquid_instances: number
  background_instances: number
  object_instances: number
  line_instances: number
  tilemap_instances: number
  atlas_sprites: number
  atlas_width: number
  atlas_height: number
  atlas_bytes: number
  chunks: number
  lights: number
  volume_lights: number
  falloff_bytes: number
  lighting_available: boolean
  wallholes: number
  grading_bytes: number
  wwmr: boolean
  group_counts: Record<string, number>
  type_counts: Record<string, number>
}

export interface ViewerStats {
  camera: [number, number]
  pixels_per_unit: number
  visible_chunks: number
  chunk_total: number
  lighting_available: boolean
  lighting_enabled: boolean
  wasm_memory_bytes: number
  scene: SceneStats
}

export interface PickBlock {
  x: number
  y: number
  block_id: number
  block_name: string
  liquid: string | null
}

export interface PickObjectView {
  id: number
  name: string
  base_name: string
  group: string
  type_key: string
  x: number
  y: number
}

export interface PickResult {
  block: PickBlock | null
  objects: PickObjectView[]
}
