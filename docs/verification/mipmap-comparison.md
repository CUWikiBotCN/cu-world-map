# Mipmap filter visual comparison

Date: 2026-12-01  
Baseline: `82d30ae feat: build scenes in a typed-array web worker`

## Change under test

The atlas mip chain changed from rebuilding every level from the base atlas with an
`image::imageops::Triangle` resize to a chained 2x2 box filter
(`downsample_rgba`). Level 0 is unchanged.

## Method

- Export: local L0 calibration layer (`20261129T135211Z-L0-layer.cuwe.zip`).
- Camera: center `(0, 485)`, 0.5 px per world unit.
- Output: 1024x1024, `fullbright`, post disabled.
- Render once with the old Triangle implementation, then once with the current
  chained box filter, using the same scene and camera.
- Compare RGB channels pixel by pixel. The temporary Triangle implementation was
  reverted after the comparison; no renderer change is part of this note.

## Result

| Metric | Value |
|---|---:|
| Mean channel difference | 0.318 / 255 |
| Maximum channel difference | 54 |
| Pixels with any difference | 9.84% |
| Difference bounding box | `(256,498)-(768,1011)` |

The difference is confined to the minified central view and consists of texture
edge/detail changes. There was no image shift, black region, missing geometry, or
level-0 change.

## Decision

Keep the chained 2x2 box filter. The visual difference is small on average and
does not show a structural regression; the performance gain (Renderer mip
generation from about 287 ms to a few ms natively) is worth the minor reduced-zoom
detail change. The synthetic golden test remains the committed regression baseline;
this comparison uses local game data and is not committed as an image.

## Follow-up

If a future change touches mip generation, repeat this comparison at 0.5 px/unit
and add a committed synthetic low-zoom golden if the synthetic atlas has enough
detail to make the check meaningful.
