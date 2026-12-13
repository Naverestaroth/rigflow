use serde::{Deserialize, Serialize};
use std::fmt;

/// Semantic body-part tags matching See-through V3 (`VALID_BODY_PARTS_V3`) plus `Unknown`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tag {
    FrontHair,
    BackHair,
    Headwear,
    Face,
    Irides,
    Eyebrow,
    Eyewhite,
    Eyelash,
    Eyewear,
    Ears,
    Earwear,
    Nose,
    Mouth,
    Neck,
    Neckwear,
    Topwear,
    Handwear,
    Bottomwear,
    Legwear,
    Footwear,
    Tail,
    Wings,
    Objects,
    Unknown,
}

impl Tag {
    /// Returns all 23 canonical See-through V3 tags (excluding `Unknown`).
    pub const ALL_V3: [Tag; 23] = [
        Tag::FrontHair,
        Tag::BackHair,
        Tag::Headwear,
        Tag::Face,
        Tag::Irides,
        Tag::Eyebrow,
        Tag::Eyewhite,
        Tag::Eyelash,
        Tag::Eyewear,
        Tag::Ears,
        Tag::Earwear,
        Tag::Nose,
        Tag::Mouth,
        Tag::Neck,
        Tag::Neckwear,
        Tag::Topwear,
        Tag::Handwear,
        Tag::Bottomwear,
        Tag::Legwear,
        Tag::Footwear,
        Tag::Tail,
        Tag::Wings,
        Tag::Objects,
    ];

    /// Canonical snake_case identifier string.
    pub fn as_str(&self) -> &'static str {
        match self {
            Tag::FrontHair => "front_hair",
            Tag::BackHair => "back_hair",
            Tag::Headwear => "headwear",
            Tag::Face => "face",
            Tag::Irides => "irides",
            Tag::Eyebrow => "eyebrow",
            Tag::Eyewhite => "eyewhite",
            Tag::Eyelash => "eyelash",
            Tag::Eyewear => "eyewear",
            Tag::Ears => "ears",
            Tag::Earwear => "earwear",
            Tag::Nose => "nose",
            Tag::Mouth => "mouth",
            Tag::Neck => "neck",
            Tag::Neckwear => "neckwear",
            Tag::Topwear => "topwear",
            Tag::Handwear => "handwear",
            Tag::Bottomwear => "bottomwear",
            Tag::Legwear => "legwear",
            Tag::Footwear => "footwear",
            Tag::Tail => "tail",
            Tag::Wings => "wings",
            Tag::Objects => "objects",
            Tag::Unknown => "unknown",
        }
    }

    /// Whether this tag represents a paired facial feature that should be split into L/R
    /// when a single combined layer is encountered.
    pub fn needs_lr_split(&self) -> bool {
        matches!(
            self,
            Tag::Eyewhite | Tag::Irides | Tag::Eyelash | Tag::Eyebrow
        )
    }

    /// Whether this tag belongs to the head region (used for estimating `head_box`).
    pub fn is_head_region(&self) -> bool {
        matches!(
            self,
            Tag::FrontHair
                | Tag::Face
                | Tag::Irides
                | Tag::Eyebrow
                | Tag::Eyewhite
                | Tag::Eyelash
                | Tag::Eyewear
                | Tag::Ears
                | Tag::Earwear
                | Tag::Nose
                | Tag::Mouth
        )
    }

    /// Matches canonical See-through V3 tag names and known See-through aliases (`hairf`, `hairb`, `eyebg`).
    pub fn from_seethrough_name(raw: &str) -> Option<Tag> {
        let normalized = raw
            .trim()
            .to_lowercase()
            .replace(['-', '_'], " ");
        // Strip trailing numeric index suffix like "front hair 1" or "handwear 2"
        let trimmed = strip_trailing_index(&normalized);

        match trimmed {
            "front hair" | "hairf" | "hair front" => Some(Tag::FrontHair),
            "back hair" | "hairb" | "hair back" => Some(Tag::BackHair),
            "headwear" => Some(Tag::Headwear),
            "face" => Some(Tag::Face),
            "irides" | "iris" => Some(Tag::Irides),
            "eyebrow" | "eyebrows" => Some(Tag::Eyebrow),
            "eyewhite" | "eyebg" | "sclera" => Some(Tag::Eyewhite),
            "eyelash" | "eyelashes" => Some(Tag::Eyelash),
            "eyewear" => Some(Tag::Eyewear),
            "ears" | "ear" => Some(Tag::Ears),
            "earwear" => Some(Tag::Earwear),
            "nose" => Some(Tag::Nose),
            "mouth" => Some(Tag::Mouth),
            "neck" => Some(Tag::Neck),
            "neckwear" => Some(Tag::Neckwear),
            "topwear" => Some(Tag::Topwear),
            "handwear" => Some(Tag::Handwear),
            "bottomwear" => Some(Tag::Bottomwear),
            "legwear" => Some(Tag::Legwear),
            "footwear" => Some(Tag::Footwear),
            "tail" => Some(Tag::Tail),
            "wings" | "wing" => Some(Tag::Wings),
            "objects" | "object" => Some(Tag::Objects),
            _ => None,
        }
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

fn strip_trailing_index(s: &str) -> &str {
    let s = s.trim();
    if let Some((prefix, last)) = s.rsplit_once(' ') {
        if !last.is_empty() && last.chars().all(|c| c.is_ascii_digit()) {
            return prefix.trim();
        }
    }
    s
}

/// Lateral side of a paired layer (`L` = viewer-left / smaller X, `R` = viewer-right / larger X).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Side {
    #[serde(rename = "L")]
    Left,
    #[serde(rename = "R")]
    Right,
}

impl Side {
    pub fn as_str(&self) -> &'static str {
        match self {
            Side::Left => "L",
            Side::Right => "R",
        }
    }
}

impl fmt::Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seethrough_v3_names_parse() {
        assert_eq!(Tag::from_seethrough_name("front hair"), Some(Tag::FrontHair));
        assert_eq!(Tag::from_seethrough_name("hairf"), Some(Tag::FrontHair));
        assert_eq!(Tag::from_seethrough_name("hairb"), Some(Tag::BackHair));
        assert_eq!(Tag::from_seethrough_name("eyebg"), Some(Tag::Eyewhite));
        assert_eq!(Tag::from_seethrough_name("handwear-1"), Some(Tag::Handwear));
        assert_eq!(Tag::from_seethrough_name("front_hair_2"), Some(Tag::FrontHair));
        assert_eq!(Tag::from_seethrough_name("random_thing"), None);
    }
}
