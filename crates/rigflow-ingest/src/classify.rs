use rigflow_core::{IngestConfig, Side, Tag};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classification {
    pub tag: Tag,
    pub side: Option<Side>,
    pub skip: bool,
    pub matched_seethrough: bool,
}

/// Classifies a PSD layer name using:
/// 1. Explicit `IngestConfig` override (highest priority)
/// 2. Canonical See-through V3 tag names & aliases
/// 3. Artist PSD heuristics (English & Indonesian) + side detection
pub fn classify_layer(layer_name: &str, config: &IngestConfig) -> Classification {
    if let Some(ov) = config.find_override(layer_name) {
        return Classification {
            tag: ov.tag,
            side: ov.side,
            skip: ov.skip,
            matched_seethrough: false,
        };
    }

    let side = detect_side(layer_name);

    // Strip side tokens before checking See-through names so e.g. "eyewhite_L" matches `Eyewhite`.
    let stripped = strip_side_tokens(layer_name);
    if let Some(tag) = Tag::from_seethrough_name(&stripped) {
        return Classification {
            tag,
            side,
            skip: false,
            matched_seethrough: true,
        };
    }
    if let Some(tag) = Tag::from_seethrough_name(layer_name) {
        return Classification {
            tag,
            side,
            skip: false,
            matched_seethrough: true,
        };
    }

    let tag = classify_artist_heuristic(&stripped);
    Classification {
        tag,
        side,
        skip: false,
        matched_seethrough: false,
    }
}

/// Detects left/right side indicators from English and Indonesian layer naming conventions.
pub fn detect_side(name: &str) -> Option<Side> {
    let tokens = tokenize(name);
    let mut has_left = false;
    let mut has_right = false;

    for tok in &tokens {
        match tok.as_str() {
            "l" | "left" | "kiri" => has_left = true,
            "r" | "right" | "kanan" => has_right = true,
            _ => {}
        }
    }

    match (has_left, has_right) {
        (true, false) => Some(Side::Left),
        (false, true) => Some(Side::Right),
        _ => None,
    }
}

fn strip_side_tokens(name: &str) -> String {
    let tokens = tokenize(name);
    let kept: Vec<&str> = tokens
        .iter()
        .map(String::as_str)
        .filter(|t| !matches!(*t, "l" | "r" | "left" | "right" | "kiri" | "kanan"))
        .collect();
    kept.join(" ")
}

fn tokenize(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = name.chars().collect();

    for (i, &c) in chars.iter().enumerate() {
        if c.is_alphanumeric() {
            // Split camelCase boundaries like "eyeLeft" -> "eye", "left"
            if c.is_uppercase()
                && !cur.is_empty()
                && chars
                    .get(i.saturating_sub(1))
                    .is_some_and(|p| p.is_lowercase())
            {
                out.push(cur.to_lowercase());
                cur.clear();
            }
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(cur.to_lowercase());
            cur.clear();
        }
    }
    if !cur.is_empty() {
        out.push(cur.to_lowercase());
    }
    out
}

fn classify_artist_heuristic(normalized: &str) -> Tag {
    let s = normalized.to_lowercase();
    let has = |kw: &str| s.contains(kw);

    // Eyes & brows (most specific first)
    if has("eyebrow") || has("brow") || has("alis") {
        return Tag::Eyebrow;
    }
    if has("eyelash") || has("lash") || has("bulu mata") || has("kelopak") || has("eyelid") {
        return Tag::Eyelash;
    }
    if has("iris") || has("pupil") || has("highlight") || has("bola mata") || has("mata") || has("eye")
    {
        if has("white") || has("sclera") || has("putih") || has("bg") {
            return Tag::Eyewhite;
        }
        if has("glass") || has("kacamata") || has("eyewear") {
            return Tag::Eyewear;
        }
        return Tag::Irides;
    }
    if has("kacamata") || has("glasses") {
        return Tag::Eyewear;
    }

    // Hair
    if has("rambut") || has("hair") || has("bangs") || has("poni") {
        if has("back") || has("belakang") || has("rear") {
            return Tag::BackHair;
        }
        return Tag::FrontHair;
    }

    // Face features
    if has("mouth") || has("mulut") || has("lip") || has("bibir") {
        return Tag::Mouth;
    }
    if has("nose") || has("hidung") {
        return Tag::Nose;
    }
    if has("earring") || has("anting") || has("earwear") {
        return Tag::Earwear;
    }
    if has("ear") || has("telinga") || has("kuping") {
        return Tag::Ears;
    }
    if has("hat") || has("topi") || has("ribbon") || has("pita") || has("horn") || has("tanduk") {
        return Tag::Headwear;
    }
    if has("face") || has("wajah") || has("muka") || has("head") || has("kepala") {
        return Tag::Face;
    }

    // Neck & body
    if has("choker") || has("scarf") || has("syal") || has("tie") || has("dasi") || has("kalung") {
        return Tag::Neckwear;
    }
    if has("neck") || has("leher") {
        return Tag::Neck;
    }
    if has("hand") || has("tangan") || has("arm") || has("lengan") || has("sleeve") || has("glove")
    {
        return Tag::Handwear;
    }
    if has("shirt")
        || has("baju")
        || has("jacket")
        || has("jaket")
        || has("dress")
        || has("torso")
        || has("body")
        || has("badan")
        || has("top")
        || has("chest")
    {
        return Tag::Topwear;
    }
    if has("skirt") || has("rok") || has("pants") || has("celana") || has("shorts") {
        return Tag::Bottomwear;
    }
    if has("leg") || has("kaki") || has("sock") || has("stocking") {
        return Tag::Legwear;
    }
    if has("shoe") || has("boot") || has("sepatu") {
        return Tag::Footwear;
    }
    if has("tail") || has("ekor") {
        return Tag::Tail;
    }
    if has("wing") || has("sayap") {
        return Tag::Wings;
    }

    Tag::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;
    use rigflow_core::LayerOverride;

    #[test]
    fn classifies_seethrough_and_artist_layers() {
        let cfg = IngestConfig::default();

        let c = classify_layer("front hair", &cfg);
        assert_eq!(c.tag, Tag::FrontHair);
        assert!(c.matched_seethrough);
        assert_eq!(c.side, None);

        let c = classify_layer("mata_kiri", &cfg);
        assert_eq!(c.tag, Tag::Irides);
        assert_eq!(c.side, Some(Side::Left));

        let c = classify_layer("alis kanan", &cfg);
        assert_eq!(c.tag, Tag::Eyebrow);
        assert_eq!(c.side, Some(Side::Right));

        let c = classify_layer("eyeWhiteRight", &cfg);
        assert_eq!(c.tag, Tag::Eyewhite);
        assert_eq!(c.side, Some(Side::Right));

        let c = classify_layer("rambut belakang", &cfg);
        assert_eq!(c.tag, Tag::BackHair);
    }

    #[test]
    fn config_override_takes_priority() {
        let mut cfg = IngestConfig::default();
        cfg.overrides.insert(
            "Layer 1".to_string(),
            LayerOverride {
                tag: Tag::Mouth,
                side: None,
                skip: false,
            },
        );
        let c = classify_layer("layer 1", &cfg);
        assert_eq!(c.tag, Tag::Mouth);
        assert!(!c.skip);
    }
}
