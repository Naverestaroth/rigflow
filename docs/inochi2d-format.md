# Inochi2D `.inp` / `.inx` Format Notes

## Container Binary Layout
1. Magic header: 8 bytes `TRNSRTS\0`
2. Payload length: 4-byte big-endian `u32`
3. Payload JSON: UTF-8 `payload.json`
4. Texture section header: 8 bytes `TEX_SECT`
5. Texture count: 4-byte big-endian `u32`
6. Per texture:
   - 4-byte big-endian `u32` byte length
   - 1-byte format (`0` = PNG, `1` = TGA, `2` = BC7)
   - Raw encoded texture bytes

## `payload.json` Structure
- `meta`: `name`, `version`, `rigger`, `artist`, `thumbnailId`, `preservePixels`
- `physics`: `pixelsPerMeter` (`1000.0`), `gravity` (`9.8`)
- `nodes`: recursive tree starting at `Root` (`type: "Node" | "Part" | "Composite" | "SimplePhysics"`)
  - `Part` stores `textures: [tex_id, 4294967295, 4294967295]`, `mesh: { verts, uvs, indices, origin }`, `zsort`, `opacity`, and optional `masks: [{ source, mode }]`
- `param`: array of 1D/2D parameters (`uuid`, `name`, `is_vec2`, `min`, `max`, `defaults`, `axis_points`, `bindings`)
  - `bindings`: `{ node, param_name, values, isSet, interpolate_mode }`
