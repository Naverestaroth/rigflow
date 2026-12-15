use crate::ExportError;
use serde_json::Value;
use std::io::{Read, Write};

const MAGIC_HEADER: &[u8; 8] = b"TRNSRTS\0";
const TEX_SECTION: &[u8; 8] = b"TEX_SECT";
const FORMAT_PNG: u8 = 0;

/// Summary extracted from parsing an `.inp`/`.inx` file (used for round-trip validation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InpSummary {
    pub puppet_name: String,
    pub node_count: usize,
    pub part_count: usize,
    pub param_count: usize,
    pub texture_count: usize,
}

/// Writes an Inochi2D `.inp` / `.inx` container from `payload.json` bytes and PNG texture blobs.
pub fn write_inp<W: Write>(
    writer: &mut W,
    payload_json: &[u8],
    textures_png: &[Vec<u8>],
) -> Result<(), ExportError> {
    writer.write_all(MAGIC_HEADER)?;
    writer.write_all(&(payload_json.len() as u32).to_be_bytes())?;
    writer.write_all(payload_json)?;

    writer.write_all(TEX_SECTION)?;
    writer.write_all(&(textures_png.len() as u32).to_be_bytes())?;
    for tex in textures_png {
        writer.write_all(&(tex.len() as u32).to_be_bytes())?;
        writer.write_all(&[FORMAT_PNG])?;
        writer.write_all(tex)?;
    }

    Ok(())
}

/// Parses an `.inp` / `.inx` stream and returns structural counts for round-trip verification.
pub fn parse_inp_summary<R: Read>(reader: &mut R) -> Result<InpSummary, ExportError> {
    let mut magic = [0u8; 8];
    reader.read_exact(&mut magic)?;
    if &magic != MAGIC_HEADER {
        return Err(ExportError::InvalidInp("missing TRNSRTS header".to_string()));
    }

    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf)?;
    let payload_len = u32::from_be_bytes(len_buf) as usize;
    let mut payload_buf = vec![0u8; payload_len];
    reader.read_exact(&mut payload_buf)?;

    let payload: Value = serde_json::from_slice(&payload_buf)?;

    let mut tex_hdr = [0u8; 8];
    reader.read_exact(&mut tex_hdr)?;
    if &tex_hdr != TEX_SECTION {
        return Err(ExportError::InvalidInp("missing TEX_SECT header".to_string()));
    }

    reader.read_exact(&mut len_buf)?;
    let tex_count = u32::from_be_bytes(len_buf) as usize;
    for _ in 0..tex_count {
        reader.read_exact(&mut len_buf)?;
        let tex_len = u32::from_be_bytes(len_buf) as usize;
        let mut fmt = [0u8; 1];
        reader.read_exact(&mut fmt)?;
        let mut tex_data = vec![0u8; tex_len];
        reader.read_exact(&mut tex_data)?;
    }

    let puppet_name = payload
        .get("meta")
        .and_then(|m| m.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or("unnamed")
        .to_string();

    let (node_count, part_count) = payload
        .get("nodes")
        .map(count_nodes_json)
        .unwrap_or((0, 0));

    let param_count = payload
        .get("param")
        .and_then(|p| p.as_array())
        .map(|a| a.len())
        .unwrap_or(0);

    Ok(InpSummary {
        puppet_name,
        node_count,
        part_count,
        param_count,
        texture_count: tex_count,
    })
}

fn count_nodes_json(node: &Value) -> (usize, usize) {
    let is_part = usize::from(node.get("type").and_then(|t| t.as_str()) == Some("Part"));
    let mut total = 1;
    let mut parts = is_part;
    if let Some(children) = node.get("children").and_then(|c| c.as_array()) {
        for ch in children {
            let (ct, cp) = count_nodes_json(ch);
            total += ct;
            parts += cp;
        }
    }
    (total, parts)
}
