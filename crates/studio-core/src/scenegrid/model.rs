//! Canonical Milestone 1 Rust project domain model for SceneGrid Studio.
//!
//! All dictionaries use `BTreeMap` so serialization and exports are completely deterministic.
//! Studio-only metadata lives on `ProjectMetadata` and `ExportSettings` and is never emitted in
//! exported SceneGrid runtime payloads.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Current SceneGrid Studio project file format version.
pub const STUDIO_PROJECT_FORMAT_VERSION: &str = "1.0.0";
/// Target `@scene-grid/engine` and `@scene-grid/cli` version audited for Milestone 1.
pub const PINNED_SCENEGRID_ENGINE_VERSION: &str = "0.4.0";
/// Exact `rapt0p7/scenegrid-console` commit SHA pinned by `docs/SCENEGRID-COMPATIBILITY.md`.
pub const PINNED_SCENEGRID_COMMIT_SHA: &str = "5792402dde290faf7961af23237f1aff69117c25";
/// Default relative URL base directory for exported WAV assets.
pub const DEFAULT_ASSET_BASE_URL: &str = "assets";
/// Default RAM quota used when `ram_quota_mb` is omitted, matching `RamQuotaRule.ts`.
pub const DEFAULT_RAM_QUOTA_MB: f64 = 50.0;
/// Individual asset MiB threshold above which a streaming recommendation warning is emitted.
pub const LARGE_ASSET_WARNING_MB: f64 = 15.0;
/// Maximum global RTPC parameters supported by SceneGrid Console (`RTPCManager::MAX_PARAMS`).
pub const MAX_RTPC_PARAMS: usize = 1024;

fn default_asset_base_url() -> String {
    DEFAULT_ASSET_BASE_URL.to_string()
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: Deserializer<'de>,
{
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

/// User-selectable export packaging mode generated from one normalized project model.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportPackagingMode {
    /// Single `scenegrid.config.json` matching `IAudioEngineConfig`.
    #[default]
    CombinedJson,
    /// Separate per-domain JSON files (`buses.json`, `snapshots.json`, `sound-map.json`, etc.).
    SplitJson,
    /// ES/TypeScript modules and `index.ts` barrel matching `examples/audio-config/`.
    EsTypeScriptBarrel,
}

/// Optional filesystem paths stored in the Studio project file only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectPaths {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_wav_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub export_output_dir: Option<String>,
}

/// Studio-only compatibility and project metadata; never emitted to SceneGrid payloads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectMetadata {
    pub studio_format_version: String,
    pub target_console_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_console_commit: Option<String>,
    pub project_name: String,
    #[serde(default)]
    pub project_paths: ProjectPaths,
}

impl ProjectMetadata {
    /// Creates metadata pinned to the verified Milestone 1 Console contract.
    pub fn new(project_name: impl Into<String>) -> Self {
        Self {
            studio_format_version: STUDIO_PROJECT_FORMAT_VERSION.to_string(),
            target_console_version: PINNED_SCENEGRID_ENGINE_VERSION.to_string(),
            target_console_commit: Some(PINNED_SCENEGRID_COMMIT_SHA.to_string()),
            project_name: project_name.into(),
            project_paths: ProjectPaths::default(),
        }
    }
}

/// Export configuration options persisted with the Studio project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportSettings {
    #[serde(default)]
    pub packaging_mode: ExportPackagingMode,
    #[serde(default = "default_asset_base_url")]
    pub asset_base_url: String,
    /// Whether to emit optional `id` inside bank entries; omitted by default since map key is authoritative.
    #[serde(default)]
    pub emit_bank_id: bool,
    /// Whether to emit `@scene-grid/cli` hand-off metadata (`aliases.json` plus planning-only
    /// `raw_asset_path` hints; exported WAVs are written once under `assets/`).
    #[serde(default)]
    pub emit_cli_handoff: bool,
    /// Whether to emit opt-in `SceneGridRegistry` module augmentation in ES / TypeScript Barrel
    /// `index.ts` (requires `@scene-grid/engine` during TypeScript compilation).
    #[serde(default, skip_serializing_if = "is_false")]
    pub emit_registry_augmentation: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ram_quota_mb: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_voice_limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            packaging_mode: ExportPackagingMode::CombinedJson,
            asset_base_url: default_asset_base_url(),
            emit_bank_id: false,
            emit_cli_handoff: false,
            emit_registry_augmentation: false,
            ram_quota_mb: None,
            global_voice_limit: None,
            seed: None,
        }
    }
}

/// Web Audio biquad filter types supported by SceneGrid Console (`IBiquadConfig.type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BiquadFilterType {
    Lowpass,
    Highpass,
    Bandpass,
    Lowshelf,
    Highshelf,
    Peaking,
    Notch,
    Allpass,
}

impl BiquadFilterType {
    /// Returns the lowercase Web Audio / SceneGrid Console filter type string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lowpass => "lowpass",
            Self::Highpass => "highpass",
            Self::Bandpass => "bandpass",
            Self::Lowshelf => "lowshelf",
            Self::Highshelf => "highshelf",
            Self::Peaking => "peaking",
            Self::Notch => "notch",
            Self::Allpass => "allpass",
        }
    }

    /// Parses one of the 8 verified lowercase Web Audio biquad filter type strings.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "lowpass" => Some(Self::Lowpass),
            "highpass" => Some(Self::Highpass),
            "bandpass" => Some(Self::Bandpass),
            "lowshelf" => Some(Self::Lowshelf),
            "highshelf" => Some(Self::Highshelf),
            "peaking" => Some(Self::Peaking),
            "notch" => Some(Self::Notch),
            "allpass" => Some(Self::Allpass),
            _ => None,
        }
    }
}

/// Optional bus filter configuration (`IFilter`: `IBiquadConfig | IReverbConfig`).
#[derive(Debug, Clone, PartialEq)]
pub enum BusFilterConfig {
    Biquad {
        filter_type: BiquadFilterType,
        frequency: f64,
        q: Option<f64>,
    },
    Reverb {
        reverb_time: Option<f64>,
        reverb_decay: Option<f64>,
    },
}

impl BusFilterConfig {
    /// Creates a biquad filter configuration (`type`, `frequency`, optional uppercase `Q`).
    pub const fn biquad(filter_type: BiquadFilterType, frequency: f64, q: Option<f64>) -> Self {
        Self::Biquad {
            filter_type,
            frequency,
            q,
        }
    }

    /// Creates a reverb filter configuration (`type: "reverb"`, optional `reverbTime`/`reverbDecay`).
    pub const fn reverb(reverb_time: Option<f64>, reverb_decay: Option<f64>) -> Self {
        Self::Reverb {
            reverb_time,
            reverb_decay,
        }
    }
}

#[derive(Serialize)]
struct BiquadFilterWire {
    #[serde(rename = "type")]
    filter_type: BiquadFilterType,
    frequency: f64,
    #[serde(rename = "Q", skip_serializing_if = "Option::is_none")]
    q: Option<f64>,
}

#[derive(Serialize)]
struct ReverbFilterWire {
    #[serde(rename = "type")]
    filter_type: &'static str,
    #[serde(rename = "reverbTime", skip_serializing_if = "Option::is_none")]
    reverb_time: Option<f64>,
    #[serde(rename = "reverbDecay", skip_serializing_if = "Option::is_none")]
    reverb_decay: Option<f64>,
}

#[derive(Deserialize)]
struct RawBusFilterWire {
    #[serde(rename = "type")]
    filter_type: String,
    #[serde(default)]
    frequency: Option<f64>,
    #[serde(rename = "Q", default)]
    q: Option<f64>,
    #[serde(rename = "reverbTime", default)]
    reverb_time: Option<f64>,
    #[serde(rename = "reverbDecay", default)]
    reverb_decay: Option<f64>,
}

impl Serialize for BusFilterConfig {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Biquad {
                filter_type,
                frequency,
                q,
            } => BiquadFilterWire {
                filter_type: *filter_type,
                frequency: *frequency,
                q: *q,
            }
            .serialize(serializer),
            Self::Reverb {
                reverb_time,
                reverb_decay,
            } => ReverbFilterWire {
                filter_type: "reverb",
                reverb_time: *reverb_time,
                reverb_decay: *reverb_decay,
            }
            .serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for BusFilterConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawBusFilterWire::deserialize(deserializer)?;
        if raw.filter_type == "reverb" {
            if raw.frequency.is_some() || raw.q.is_some() {
                return Err(serde::de::Error::custom(
                    "reverb filter must not specify 'frequency' or 'Q'",
                ));
            }
            Ok(Self::Reverb {
                reverb_time: raw.reverb_time,
                reverb_decay: raw.reverb_decay,
            })
        } else if let Some(biquad_type) = BiquadFilterType::parse(&raw.filter_type) {
            if raw.reverb_time.is_some() || raw.reverb_decay.is_some() {
                return Err(serde::de::Error::custom(
                    "biquad filter must not specify 'reverbTime' or 'reverbDecay'",
                ));
            }
            let frequency = raw
                .frequency
                .ok_or_else(|| serde::de::Error::missing_field("frequency"))?;
            Ok(Self::Biquad {
                filter_type: biquad_type,
                frequency,
                q: raw.q,
            })
        } else {
            Err(serde::de::Error::unknown_variant(
                &raw.filter_type,
                &[
                    "lowpass",
                    "highpass",
                    "bandpass",
                    "lowshelf",
                    "highshelf",
                    "peaking",
                    "notch",
                    "allpass",
                    "reverb",
                ],
            ))
        }
    }
}

/// Optional bus sidechain receiver configuration (`IBus.sidechain`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusSidechainConfig {
    pub enabled: bool,
}

/// Target property modulated by an inline RTPC binding (`RTPCTargetProperty`).
///
/// Ordered alphabetically by exact SceneGrid Console wire key so `BTreeMap` serialization
/// matches deterministic JSON key ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RtpcTargetProperty {
    #[serde(rename = "filterFrequency")]
    FilterFrequency,
    #[serde(rename = "gain")]
    Gain,
    #[serde(rename = "pan")]
    Pan,
    #[serde(rename = "pitch")]
    Pitch,
    #[serde(rename = "sendLevel")]
    SendLevel,
}

impl RtpcTargetProperty {
    /// Returns the exact SceneGrid Console wire key for this RTPC target property.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FilterFrequency => "filterFrequency",
            Self::Gain => "gain",
            Self::Pan => "pan",
            Self::Pitch => "pitch",
            Self::SendLevel => "sendLevel",
        }
    }

    /// Parses one of the 5 verified SceneGrid Console RTPC target property strings.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "filterFrequency" => Some(Self::FilterFrequency),
            "gain" => Some(Self::Gain),
            "pan" => Some(Self::Pan),
            "pitch" => Some(Self::Pitch),
            "sendLevel" => Some(Self::SendLevel),
            _ => None,
        }
    }
}

/// 2D control point used in piecewise-linear RTPC curves (`Point2D`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RtpcPoint2D {
    pub x: f64,
    pub y: f64,
}

impl RtpcPoint2D {
    /// Creates a new `(x, y)` control point.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// Easing preset identifier for parametric RTPC curves (`MathCurveType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RtpcCurvePresetType {
    #[serde(rename = "linear")]
    Linear,
    #[serde(rename = "logarithmic")]
    Logarithmic,
    #[serde(rename = "exponential")]
    Exponential,
    #[serde(rename = "s-curve")]
    SCurve,
}

impl RtpcCurvePresetType {
    /// Returns the exact SceneGrid Console wire string for this preset easing type.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Logarithmic => "logarithmic",
            Self::Exponential => "exponential",
            Self::SCurve => "s-curve",
        }
    }

    /// Parses one of the 4 verified SceneGrid Console curve preset type strings.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "linear" => Some(Self::Linear),
            "logarithmic" => Some(Self::Logarithmic),
            "exponential" => Some(Self::Exponential),
            "s-curve" => Some(Self::SCurve),
            _ => None,
        }
    }
}

/// RTPC response curve definition (`MathCurveDefinition`: `Point2D[] | MathCurvePresetDefinition`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RtpcCurve {
    Points(Vec<RtpcPoint2D>),
    Preset {
        #[serde(rename = "type")]
        curve_type: RtpcCurvePresetType,
        #[serde(rename = "minX")]
        min_x: f64,
        #[serde(rename = "maxX")]
        max_x: f64,
        #[serde(rename = "minY")]
        min_y: f64,
        #[serde(rename = "maxY")]
        max_y: f64,
    },
}

impl RtpcCurve {
    /// Creates a piecewise-linear curve from `(x, y)` control points.
    pub const fn points(points: Vec<RtpcPoint2D>) -> Self {
        Self::Points(points)
    }

    /// Creates a parametric preset curve (`linear`, `logarithmic`, `exponential`, `s-curve`).
    pub const fn preset(
        curve_type: RtpcCurvePresetType,
        min_x: f64,
        max_x: f64,
        min_y: f64,
        max_y: f64,
    ) -> Self {
        Self::Preset {
            curve_type,
            min_x,
            max_x,
            min_y,
            max_y,
        }
    }
}

/// Inline RTPC binding mapping a `GameParamId` through a curve onto one target property (`IRTPCConfig`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RtpcBinding {
    #[serde(rename = "gameParam")]
    pub game_param: String,
    pub curve: RtpcCurve,
    #[serde(
        rename = "sendTargetBus",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub send_target_bus: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smoothing: Option<f64>,
}

impl RtpcBinding {
    /// Creates a new inline RTPC binding with the required `gameParam` and `curve`.
    pub fn new(game_param: impl Into<String>, curve: RtpcCurve) -> Self {
        Self {
            game_param: game_param.into(),
            curve,
            send_target_bus: None,
            smoothing: None,
        }
    }

    /// Sets the target bus ID for a `sendLevel` RTPC binding.
    pub fn with_send_target_bus(mut self, bus_id: impl Into<String>) -> Self {
        self.send_target_bus = Some(bus_id.into());
        self
    }

    /// Sets optional smoothing time in milliseconds.
    pub const fn with_smoothing(mut self, smoothing_ms: f64) -> Self {
        self.smoothing = Some(smoothing_ms);
        self
    }
}

/// Map of inline RTPC bindings keyed by target property (`Partial<Record<RTPCTargetProperty, IRTPCConfig>>`).
pub type RtpcBindings = BTreeMap<RtpcTargetProperty, RtpcBinding>;

/// Evaluates an RTPC curve at `x`, mirroring SceneGrid Console `0.4.0` (`5792402d`)'s `evaluateRTPCCurve`.
///
/// Returns `None` for non-finite inputs/parameters, piecewise curves with fewer than 2 points or
/// duplicate `x` values (preventing `0/0 = NaN`), or degenerate presets with `minX >= maxX`.
/// Inverted presets (`minY > maxY`) are supported.
pub fn evaluate_rtpc_curve(curve: &RtpcCurve, x: f64) -> Option<f64> {
    if !x.is_finite() {
        return None;
    }

    match curve {
        RtpcCurve::Points(points) => {
            if points.len() < 2
                || points
                    .iter()
                    .any(|pt| !pt.x.is_finite() || !pt.y.is_finite())
            {
                return None;
            }
            let mut sorted = points.clone();
            sorted.sort_by(|a, b| a.x.total_cmp(&b.x));
            if sorted.array_windows::<2>().any(|[a, b]| a.x >= b.x) {
                return None;
            }
            let first = sorted[0];
            if x <= first.x {
                return Some(first.y);
            }
            let last = sorted[sorted.len() - 1];
            if x >= last.x {
                return Some(last.y);
            }
            for &[p1, p2] in sorted.array_windows::<2>() {
                if x >= p1.x && x <= p2.x {
                    let t = (x - p1.x) / (p2.x - p1.x);
                    return Some(p1.y + t * (p2.y - p1.y));
                }
            }
            Some(last.y)
        }
        RtpcCurve::Preset {
            curve_type,
            min_x,
            max_x,
            min_y,
            max_y,
        } => {
            if !min_x.is_finite()
                || !max_x.is_finite()
                || !min_y.is_finite()
                || !max_y.is_finite()
                || *min_x >= *max_x
            {
                return None;
            }
            if x <= *min_x {
                return Some(*min_y);
            }
            if x >= *max_x {
                return Some(*max_y);
            }
            let t = (x - min_x) / (max_x - min_x);
            let eased = match curve_type {
                RtpcCurvePresetType::Linear => t,
                RtpcCurvePresetType::Logarithmic => (1.0 + 9.0 * t).log10(),
                RtpcCurvePresetType::Exponential => t * t,
                RtpcCurvePresetType::SCurve => t * t * (3.0 - 2.0 * t),
            };
            Some(min_y + eased * (max_y - min_y))
        }
    }
}

/// Bus definition (`IBus`: explicit numeric `gain`, optional `filter`, optional acyclic `sends`, optional `sidechain`, optional inline `rtpc`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BusConfig {
    /// Explicit numeric gain. Stored as `Option<f64>` so preflight catches missing gains structurally.
    #[serde(default)]
    pub gain: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<BusFilterConfig>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sends: BTreeMap<String, f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidechain: Option<BusSidechainConfig>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rtpc: RtpcBindings,
}

impl BusConfig {
    /// Creates a bus with explicit gain, no sends, no filter, no sidechain, and no inline RTPC bindings.
    pub fn new(gain: f64) -> Self {
        Self {
            gain: Some(gain),
            filter: None,
            sends: BTreeMap::new(),
            sidechain: None,
            rtpc: BTreeMap::new(),
        }
    }
}

/// Discriminator for sound entry variants in `StudioProject.sounds`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundKind {
    #[default]
    Leaf,
    Container,
    Layered,
    SmartLoop,
    Switch,
    Scatterer,
}

impl SoundKind {
    /// Returns `true` for sound kinds that directly own a 1:1 WAV asset (`Leaf`, `SmartLoop`).
    pub const fn owns_wav_asset(self) -> bool {
        matches!(self, Self::Leaf | Self::SmartLoop)
    }
}

/// Musical grid division used by `QuantizeType::NextGridDivision` (`GridDivision`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GridDivision {
    #[serde(rename = "1/4")]
    Quarter,
    #[serde(rename = "1/8")]
    Eighth,
    #[serde(rename = "1/16")]
    Sixteenth,
    #[serde(rename = "1/32")]
    ThirtySecond,
}

impl GridDivision {
    /// Returns the exact SceneGrid Console wire string (`"1/4"`, `"1/8"`, `"1/16"`, `"1/32"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Quarter => "1/4",
            Self::Eighth => "1/8",
            Self::Sixteenth => "1/16",
            Self::ThirtySecond => "1/32",
        }
    }

    /// Parses one of the 4 verified SceneGrid Console grid division strings.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "1/4" => Some(Self::Quarter),
            "1/8" => Some(Self::Eighth),
            "1/16" => Some(Self::Sixteenth),
            "1/32" => Some(Self::ThirtySecond),
            _ => None,
        }
    }
}

/// Musical quantization rule (`QuantizeType`) shared by `SmartLoop`, `Scatterer.sync`, and M8.2a music actions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum QuantizeType {
    Immediate,
    NextBeat,
    NextBar,
    NextGridDivision { division: GridDivision },
    ExactPulse { pulse_offset: f64 },
}

const JS_MAX_SAFE_INTEGER_F64: f64 = 9_007_199_254_740_992.0; // 2^53

fn serialize_sample_number<S>(value: f64, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    if value.is_finite() && value >= 0.0 && value.fract() == 0.0 && value < JS_MAX_SAFE_INTEGER_F64
    {
        serializer.serialize_u64(value as u64)
    } else {
        serializer.serialize_f64(value)
    }
}

impl Serialize for QuantizeType {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        use serde::ser::SerializeMap;

        match *self {
            Self::Immediate => serializer.serialize_str("Immediate"),
            Self::NextBeat => serializer.serialize_str("NextBeat"),
            Self::NextBar => serializer.serialize_str("NextBar"),
            Self::NextGridDivision { division } => {
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("type", "NextGridDivision")?;
                map.serialize_entry("division", division.as_str())?;
                map.end()
            }
            Self::ExactPulse { pulse_offset } => {
                struct PulseNumber(f64);
                impl Serialize for PulseNumber {
                    fn serialize<S>(&self, s: S) -> Result<S::Ok, S::Error>
                    where
                        S: Serializer,
                    {
                        serialize_sample_number(self.0, s)
                    }
                }
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("type", "ExactPulse")?;
                map.serialize_entry("pulseOffset", &PulseNumber(pulse_offset))?;
                map.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for QuantizeType {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct QuantizeVisitor;

        impl<'de> serde::de::Visitor<'de> for QuantizeVisitor {
            type Value = QuantizeType;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(
                    "a QuantizeType string ('Immediate', 'NextBeat', 'NextBar') or object ('NextGridDivision', 'ExactPulse')",
                )
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                match value {
                    "Immediate" => Ok(QuantizeType::Immediate),
                    "NextBeat" => Ok(QuantizeType::NextBeat),
                    "NextBar" => Ok(QuantizeType::NextBar),
                    other => Err(E::unknown_variant(
                        other,
                        &["Immediate", "NextBeat", "NextBar"],
                    )),
                }
            }

            fn visit_map<M>(self, mut map: M) -> Result<Self::Value, M::Error>
            where
                M: serde::de::MapAccess<'de>,
            {
                let mut variant_type: Option<String> = None;
                let mut division: Option<GridDivision> = None;
                let mut pulse_offset: Option<f64> = None;

                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "type" => {
                            if variant_type.is_some() {
                                return Err(serde::de::Error::duplicate_field("type"));
                            }
                            variant_type = Some(map.next_value()?);
                        }
                        "division" => {
                            if division.is_some() {
                                return Err(serde::de::Error::duplicate_field("division"));
                            }
                            division = Some(map.next_value()?);
                        }
                        "pulseOffset" | "pulse_offset" => {
                            if pulse_offset.is_some() {
                                return Err(serde::de::Error::duplicate_field("pulseOffset"));
                            }
                            pulse_offset = Some(map.next_value()?);
                        }
                        other => {
                            return Err(serde::de::Error::unknown_field(
                                other,
                                &["type", "division", "pulseOffset"],
                            ));
                        }
                    }
                }

                let variant =
                    variant_type.ok_or_else(|| serde::de::Error::missing_field("type"))?;
                match variant.as_str() {
                    "NextGridDivision" => {
                        if pulse_offset.is_some() {
                            return Err(serde::de::Error::unknown_field(
                                "pulseOffset",
                                &["type", "division"],
                            ));
                        }
                        let division =
                            division.ok_or_else(|| serde::de::Error::missing_field("division"))?;
                        Ok(QuantizeType::NextGridDivision { division })
                    }
                    "ExactPulse" => {
                        if division.is_some() {
                            return Err(serde::de::Error::unknown_field(
                                "division",
                                &["type", "pulseOffset"],
                            ));
                        }
                        let pulse_offset = pulse_offset
                            .ok_or_else(|| serde::de::Error::missing_field("pulseOffset"))?;
                        Ok(QuantizeType::ExactPulse { pulse_offset })
                    }
                    other => Err(serde::de::Error::unknown_variant(
                        other,
                        &["NextGridDivision", "ExactPulse"],
                    )),
                }
            }
        }

        deserializer.deserialize_any(QuantizeVisitor)
    }
}

/// Allowed sequencer PPQN values (`IAudioEngineConfig.sequencer.ppqn`: `96 | 192 | 480 | 960`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum SequencerPpqn {
    Ppqn96 = 96,
    Ppqn192 = 192,
    Ppqn480 = 480,
    #[default]
    Ppqn960 = 960,
}

impl SequencerPpqn {
    /// All valid PPQN values matching Draft-07 `schema.json`.
    pub const ALLOWED_VALUES: [u16; 4] = [96, 192, 480, 960];

    /// Returns the numeric PPQN value (`96`, `192`, `480`, or `960`).
    pub const fn as_u16(self) -> u16 {
        self as u16
    }

    /// Parses one of the 4 allowed PPQN values (`96`, `192`, `480`, `960`).
    pub const fn from_u16(value: u16) -> Option<Self> {
        match value {
            96 => Some(Self::Ppqn96),
            192 => Some(Self::Ppqn192),
            480 => Some(Self::Ppqn480),
            960 => Some(Self::Ppqn960),
            _ => None,
        }
    }
}

impl Serialize for SequencerPpqn {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_u16(self.as_u16())
    }
}

impl<'de> Deserialize<'de> for SequencerPpqn {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct PpqnVisitor;

        impl serde::de::Visitor<'_> for PpqnVisitor {
            type Value = SequencerPpqn;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("one of the allowed sequencer PPQN integers: 96, 192, 480, or 960")
            }

            fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                u16::try_from(value)
                    .ok()
                    .and_then(SequencerPpqn::from_u16)
                    .ok_or_else(|| {
                        E::custom(format!(
                            "invalid sequencer.ppqn {value}: expected one of 96, 192, 480, 960"
                        ))
                    })
            }

            fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                u16::try_from(value)
                    .ok()
                    .and_then(SequencerPpqn::from_u16)
                    .ok_or_else(|| {
                        E::custom(format!(
                            "invalid sequencer.ppqn {value}: expected one of 96, 192, 480, 960"
                        ))
                    })
            }
        }

        deserializer.deserialize_any(PpqnVisitor)
    }
}

/// Optional top-level sequencer timing config (`IAudioEngineConfig.sequencer`).
///
/// Emitted in Combined JSON only when explicitly configured on `StudioProject`;
/// omitted from Split JSON and ES/TypeScript Barrel exports per Section 13.6.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SequencerConfig {
    #[serde(default)]
    pub ppqn: SequencerPpqn,
}

impl SequencerConfig {
    /// Creates a `SequencerConfig` with the given allowed `ppqn` value.
    pub const fn new(ppqn: SequencerPpqn) -> Self {
        Self { ppqn }
    }
}

/// Phase-offset mode for `SmartLoop` transitions (`IMagnetConfig.offsetMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmartLoopOffsetMode {
    None,
    Relative,
    Inverted,
}

impl SmartLoopOffsetMode {
    /// Returns the exact SceneGrid Console wire string (`"None"`, `"Relative"`, `"Inverted"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Relative => "Relative",
            Self::Inverted => "Inverted",
        }
    }

    /// Parses one of the 3 verified `offsetMode` strings.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "None" => Some(Self::None),
            "Relative" => Some(Self::Relative),
            "Inverted" => Some(Self::Inverted),
            _ => None,
        }
    }
}

/// `SmartLoop` region definition (`[startSample, endSample, preEntryMs, tailMs]`).
///
/// Deserializes 2-, 3-, or 4-element numeric arrays (defaulting omitted `preEntry`/`tail` to `0.0`)
/// and ALWAYS serializes an exact 4-element tuple `[startSample, endSample, preEntry, tail]`
/// to satisfy Draft-07 `schema.json` (`minItems: 4, maxItems: 4`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SmartLoopRegion {
    pub start_sample: f64,
    pub end_sample: f64,
    pub pre_entry: f64,
    pub tail: f64,
}

impl SmartLoopRegion {
    /// Creates a `SmartLoopRegion` with explicit sample bounds and `preEntry`/`tail` in milliseconds.
    pub const fn new(start_sample: f64, end_sample: f64, pre_entry: f64, tail: f64) -> Self {
        Self {
            start_sample,
            end_sample,
            pre_entry,
            tail,
        }
    }

    /// Creates a `SmartLoopRegion` from integer sample bounds with `pre_entry = 0.0` and `tail = 0.0`.
    pub const fn from_samples(start_sample: u64, end_sample: u64) -> Self {
        Self {
            start_sample: start_sample as f64,
            end_sample: end_sample as f64,
            pre_entry: 0.0,
            tail: 0.0,
        }
    }
}

impl Serialize for SmartLoopRegion {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        use serde::ser::SerializeSeq;

        struct SampleField(f64);
        impl Serialize for SampleField {
            fn serialize<S>(&self, s: S) -> Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                serialize_sample_number(self.0, s)
            }
        }

        let mut seq = serializer.serialize_seq(Some(4))?;
        seq.serialize_element(&SampleField(self.start_sample))?;
        seq.serialize_element(&SampleField(self.end_sample))?;
        seq.serialize_element(&self.pre_entry)?;
        seq.serialize_element(&self.tail)?;
        seq.end()
    }
}

impl<'de> Deserialize<'de> for SmartLoopRegion {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let values = Vec::<f64>::deserialize(deserializer)?;
        match *values.as_slice() {
            [start_sample, end_sample] => Ok(Self::new(start_sample, end_sample, 0.0, 0.0)),
            [start_sample, end_sample, pre_entry] => {
                Ok(Self::new(start_sample, end_sample, pre_entry, 0.0))
            }
            [start_sample, end_sample, pre_entry, tail] => {
                Ok(Self::new(start_sample, end_sample, pre_entry, tail))
            }
            _ => Err(serde::de::Error::invalid_length(
                values.len(),
                &"a 2-, 3-, or 4-element numeric array [startSample, endSample, preEntry?, tail?]",
            )),
        }
    }
}

/// RTPC condition predicate (`IConditionConfig`), shared by event actions, `SmartLoop` magnets, and M8.2a `musicFSM`.
pub type ConditionConfig = EventActionCondition;

/// Reactive transition rule inside `SmartLoopConfig.magnets` (`IMagnetConfig`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SmartLoopMagnetConfig {
    pub region: String,
    #[serde(alias = "targetRegion")]
    pub target_region: String,
    pub condition: ConditionConfig,
    pub quantize: QuantizeType,
    #[serde(
        default,
        alias = "transitionRegionName",
        skip_serializing_if = "Option::is_none"
    )]
    pub transition_region_name: Option<String>,
    #[serde(
        default,
        alias = "crossfadeDuration",
        skip_serializing_if = "Option::is_none"
    )]
    pub crossfade_duration: Option<f64>,
    #[serde(
        default,
        alias = "tailDuration",
        skip_serializing_if = "Option::is_none"
    )]
    pub tail_duration: Option<f64>,
    #[serde(default, alias = "offsetMode", skip_serializing_if = "Option::is_none")]
    pub offset_mode: Option<SmartLoopOffsetMode>,
}

/// Musical loop configuration payload (`ISmartLoopSoundConfig.smartLoop`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SmartLoopConfig {
    #[serde(default)]
    pub regions: BTreeMap<String, SmartLoopRegion>,
    /// Studio-only authoring metadata marking regions intended as bridge/transition segments.
    /// Never emitted in SceneGrid Console exports.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub transition_regions: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bpm: Option<f64>,
    #[serde(
        default,
        alias = "beatsPerBar",
        skip_serializing_if = "Option::is_none"
    )]
    pub beats_per_bar: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crossfade: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub magnets: Vec<SmartLoopMagnetConfig>,
}

/// Interactive Music FSM transition edge (`IMusicTransitionEdge`).
///
/// Precedence is strictly array order (`globalEdges` first, then `states[currentStateId].edges`);
/// no `priority` field exists at `0.4.0` (`5792402d`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MusicTransitionEdge {
    #[serde(alias = "targetState")]
    pub target_state: String,
    #[serde(default)]
    pub conditions: Vec<ConditionConfig>,
    #[serde(alias = "syncRule")]
    pub sync_rule: QuantizeType,
    pub interruptable: bool,
    #[serde(
        default,
        alias = "crossfadeDuration",
        skip_serializing_if = "Option::is_none"
    )]
    pub crossfade_duration: Option<f64>,
    #[serde(
        default,
        alias = "transitionRegionName",
        skip_serializing_if = "Option::is_none"
    )]
    pub transition_region_name: Option<String>,
    #[serde(default, alias = "stingerId", skip_serializing_if = "Option::is_none")]
    pub stinger_id: Option<String>,
}

/// Compatibility alias matching M8.2a naming.
pub type MusicFsmEdge = MusicTransitionEdge;

/// Interactive Music FSM state node (`IMusicStateNode`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MusicStateNode {
    #[serde(default)]
    pub id: String,
    #[serde(alias = "soundId")]
    pub sound_id: String,
    #[serde(alias = "sequencerRegion")]
    pub sequencer_region: String,
    #[serde(
        default,
        alias = "activeSnapshot",
        skip_serializing_if = "Option::is_none"
    )]
    pub active_snapshot: Option<String>,
    #[serde(default)]
    pub edges: Vec<MusicTransitionEdge>,
}

/// Compatibility alias matching M8.2a naming.
pub type MusicFsmNode = MusicStateNode;

/// Top-level Interactive Music Finite State Machine configuration (`IMusicFSMConfig`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MusicFsmConfig {
    #[serde(alias = "initialState")]
    pub initial_state: String,
    #[serde(default, alias = "globalEdges")]
    pub global_edges: Vec<MusicTransitionEdge>,
    #[serde(default)]
    pub states: BTreeMap<String, MusicStateNode>,
}

/// Playback selection policy for a `Container` composite sound (`ContainerMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerMode {
    Random,
    RandomNoRepeat,
    Sequence,
}

impl ContainerMode {
    /// Returns the exact SceneGrid Console wire string (`"random"`, `"random_no_repeat"`, `"sequence"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Random => "random",
            Self::RandomNoRepeat => "random_no_repeat",
            Self::Sequence => "sequence",
        }
    }

    /// Parses a `ContainerMode` string token.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "random" => Some(Self::Random),
            "random_no_repeat" => Some(Self::RandomNoRepeat),
            "sequence" => Some(Self::Sequence),
            _ => None,
        }
    }
}

/// Source entry inside `ContainerConfig.sources` (`ContainerSourceItem`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ContainerSourceItem {
    SoundId(String),
    Weighted { id: String, weight: f64 },
}

impl ContainerSourceItem {
    /// Returns the referenced `SoundId`.
    pub fn sound_id(&self) -> &str {
        match self {
            Self::SoundId(id) | Self::Weighted { id, .. } => id.as_str(),
        }
    }

    /// Returns a mutable reference to the referenced `SoundId` for safe rename refactoring.
    pub fn sound_id_mut(&mut self) -> &mut String {
        match self {
            Self::SoundId(id) | Self::Weighted { id, .. } => id,
        }
    }

    /// Returns the explicit positive selection weight when weighted, or `None` for bare `SoundId`.
    pub const fn weight(&self) -> Option<f64> {
        match self {
            Self::SoundId(_) => None,
            Self::Weighted { weight, .. } => Some(*weight),
        }
    }
}

/// Composite container sound payload (`IContainerSoundConfig`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContainerConfig {
    pub mode: ContainerMode,
    #[serde(default)]
    pub sources: Vec<ContainerSourceItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_range: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_range: Option<[f64; 2]>,
}

/// Single layer entry inside `LayeredConfig.layers` (`ILayerConfig`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerConfig {
    pub src: String,
    pub delay: f64,
    pub volume: f64,
    pub rate: f64,
}

impl LayerConfig {
    /// Creates a `LayerConfig` with all 4 schema-required fields.
    pub fn new(src: impl Into<String>, delay: f64, volume: f64, rate: f64) -> Self {
        Self {
            src: src.into(),
            delay,
            volume,
            rate,
        }
    }
}

/// Composite layered sound payload (`ILayeredSoundConfig`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LayeredConfig {
    #[serde(default)]
    pub layers: Vec<LayerConfig>,
}

/// Composite switch sound payload (`ISwitchSoundConfig`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SwitchConfig {
    pub switch_group: String,
    #[serde(default)]
    pub switches: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_switch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hysteresis: Option<f64>,
}

/// SmartLoop synchronization payload (`IScattererSyncConfig`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScattererSyncConfig {
    pub quantize: QuantizeType,
    #[serde(alias = "referenceTrackId")]
    pub reference_track_id: String,
}

/// Composite scatterer sound payload (`IScattererSoundConfig`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScattererConfig {
    #[serde(default)]
    pub sources: Vec<ContainerSourceItem>,
    pub spawn_rate: [f64; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scatter_distance: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_polyphony: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync: Option<ScattererSyncConfig>,
}

/// Asset manifest loading & RAM-quota priority (separate from `VoiceConfig.priority`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ManifestPriority {
    #[default]
    Low,
    High,
}

/// Voice stealing behavior on polyphony exhaustion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceVirtualization {
    Kill,
    Virtualize,
}

/// Optional playback randomization on a leaf sound (`IVariationConfig`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct VariationConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_var: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_var: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub random_offset: Option<f64>,
}

/// Optional voice priority and virtualization settings (`IVoiceConfig`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct VoiceConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub virtualization: Option<VoiceVirtualization>,
}

/// Optional `@scene-grid/cli` alias hand-off hints for a sound.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliAliasMetadata {
    /// Emitted as `"isLooping": true` in structured `aliases.json` entries for chunk-routed loops.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chunk_is_looping: Option<bool>,
    /// Forces structured `{ "file": ... }` output even when shorthand would otherwise suffice.
    #[serde(default)]
    pub force_structured: bool,
}

/// Ducking target bus reference (`IDuckingConfig.target`: `BusId | BusId[]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DuckingTarget {
    Single(String),
    Multiple(Vec<String>),
}

impl DuckingTarget {
    /// Returns the target bus IDs as a slice (`&[String]`).
    pub fn as_slice(&self) -> &[String] {
        match self {
            Self::Single(bus) => std::slice::from_ref(bus),
            Self::Multiple(buses) => buses.as_slice(),
        }
    }
}

/// Optional leaf sound sidechain ducking trigger (`IDuckingConfig`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SoundDuckingConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<DuckingTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intensity: Option<f64>,
}

/// Web Audio 3D panner distance attenuation model (`ISpatialConfig.distanceModel`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpatialDistanceModel {
    Linear,
    Inverse,
    Exponential,
}

impl SpatialDistanceModel {
    /// Returns the lowercase Web Audio / SceneGrid Console distance model string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Inverse => "inverse",
            Self::Exponential => "exponential",
        }
    }

    /// Parses one of the 3 verified Web Audio distance model strings.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "linear" => Some(Self::Linear),
            "inverse" => Some(Self::Inverse),
            "exponential" => Some(Self::Exponential),
            _ => None,
        }
    }
}

/// Web Audio 3D panner panning algorithm (`ISpatialConfig.panningModel`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpatialPanningModel {
    #[serde(rename = "HRTF")]
    Hrtf,
    #[serde(rename = "equalpower")]
    Equalpower,
}

impl SpatialPanningModel {
    /// Returns the exact SceneGrid Console panning model string (`"HRTF"` or `"equalpower"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hrtf => "HRTF",
            Self::Equalpower => "equalpower",
        }
    }

    /// Parses `"HRTF"` or `"equalpower"`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "HRTF" => Some(Self::Hrtf),
            "equalpower" => Some(Self::Equalpower),
            _ => None,
        }
    }
}

/// Structured 3D spatialization configuration (`ISpatialConfig`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SpatialConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance_model: Option<SpatialDistanceModel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panning_model: Option<SpatialPanningModel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ref_distance: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_distance: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rolloff_factor: Option<f64>,
}

/// Optional leaf sound 3D spatialization setting (`ISoundConfig.spatial`: `boolean | ISpatialConfig`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SpatialSetting {
    Bool(bool),
    Config(SpatialConfig),
}

impl SpatialSetting {
    /// Returns `true` when 3D spatialization is enabled (`Bool(true)` or `Config(_)`).
    /// Matches Console `NodeChain.ts` truthiness (`if (options.spatial)`).
    pub const fn is_enabled(&self) -> bool {
        !matches!(self, Self::Bool(false))
    }
}

/// Sound definition targeting a leaf WAV stem or composite (`Container` / `Layered` / `Switch` / `Scatterer`) config.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundConfig {
    #[serde(default)]
    pub kind: SoundKind,
    #[serde(
        default,
        deserialize_with = "deserialize_null_default",
        skip_serializing_if = "String::is_empty"
    )]
    pub bus_id: String,
    /// Single-dot WAV filename stem (`<asset_stem>.wav`), key into `StudioProject.assets` (leaf only).
    #[serde(
        default,
        deserialize_with = "deserialize_null_default",
        skip_serializing_if = "String::is_empty"
    )]
    pub asset_stem: String,
    /// Explicitly authorizes `sound_id != asset_stem` without relying on CLI aliases.
    #[serde(default, skip_serializing_if = "is_false")]
    pub explicit_stem_mapping: bool,
    #[serde(default)]
    pub manifest_priority: ManifestPriority,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_loop: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variation: Option<VariationConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<VoiceConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli_alias: Option<CliAliasMetadata>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ducking: Option<SoundDuckingConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial: Option<SpatialSetting>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_panner: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<ContainerConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layered: Option<LayeredConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switch: Option<SwitchConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scatterer: Option<ScattererConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smart_loop: Option<SmartLoopConfig>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rtpc: RtpcBindings,
}

impl SoundConfig {
    /// Creates a Milestone 1 leaf sound referencing an existing bus and WAV asset stem.
    pub fn leaf(bus_id: impl Into<String>, asset_stem: impl Into<String>) -> Self {
        Self {
            kind: SoundKind::Leaf,
            bus_id: bus_id.into(),
            asset_stem: asset_stem.into(),
            explicit_stem_mapping: false,
            manifest_priority: ManifestPriority::Low,
            is_loop: None,
            variation: None,
            voice: None,
            cli_alias: None,
            ducking: None,
            tail: None,
            spatial: None,
            has_panner: None,
            container: None,
            layered: None,
            switch: None,
            scatterer: None,
            smart_loop: None,
            rtpc: BTreeMap::new(),
        }
    }

    /// Creates a `Container` composite sound with optional routing bus override.
    pub fn container(bus_id: Option<String>, container: ContainerConfig) -> Self {
        Self {
            kind: SoundKind::Container,
            bus_id: bus_id.unwrap_or_default(),
            asset_stem: String::new(),
            explicit_stem_mapping: false,
            manifest_priority: ManifestPriority::Low,
            is_loop: None,
            variation: None,
            voice: None,
            cli_alias: None,
            ducking: None,
            tail: None,
            spatial: None,
            has_panner: None,
            container: Some(container),
            layered: None,
            switch: None,
            scatterer: None,
            smart_loop: None,
            rtpc: BTreeMap::new(),
        }
    }

    /// Creates a `Layered` composite sound with required `bus_id`.
    pub fn layered(bus_id: impl Into<String>, layered: LayeredConfig) -> Self {
        Self {
            kind: SoundKind::Layered,
            bus_id: bus_id.into(),
            asset_stem: String::new(),
            explicit_stem_mapping: false,
            manifest_priority: ManifestPriority::Low,
            is_loop: None,
            variation: None,
            voice: None,
            cli_alias: None,
            ducking: None,
            tail: None,
            spatial: None,
            has_panner: None,
            container: None,
            layered: Some(layered),
            switch: None,
            scatterer: None,
            smart_loop: None,
            rtpc: BTreeMap::new(),
        }
    }

    /// Creates a `Switch` composite sound with optional routing bus override.
    pub fn switch(bus_id: Option<String>, switch: SwitchConfig) -> Self {
        Self {
            kind: SoundKind::Switch,
            bus_id: bus_id.unwrap_or_default(),
            asset_stem: String::new(),
            explicit_stem_mapping: false,
            manifest_priority: ManifestPriority::Low,
            is_loop: None,
            variation: None,
            voice: None,
            cli_alias: None,
            ducking: None,
            tail: None,
            spatial: None,
            has_panner: None,
            container: None,
            layered: None,
            switch: Some(switch),
            scatterer: None,
            smart_loop: None,
            rtpc: BTreeMap::new(),
        }
    }

    /// Creates a `Scatterer` composite sound (which forbids `bus_id` per Section 11.4).
    pub fn scatterer(scatterer: ScattererConfig) -> Self {
        Self {
            kind: SoundKind::Scatterer,
            bus_id: String::new(),
            asset_stem: String::new(),
            explicit_stem_mapping: false,
            manifest_priority: ManifestPriority::Low,
            is_loop: None,
            variation: None,
            voice: None,
            cli_alias: None,
            ducking: None,
            tail: None,
            spatial: None,
            has_panner: None,
            container: None,
            layered: None,
            switch: None,
            scatterer: Some(scatterer),
            smart_loop: None,
            rtpc: BTreeMap::new(),
        }
    }

    /// Creates a `SmartLoop` sound directly owning a 1:1 WAV asset and musical loop regions/magnets.
    pub fn smart_loop(
        bus_id: impl Into<String>,
        asset_stem: impl Into<String>,
        smart_loop: SmartLoopConfig,
    ) -> Self {
        Self {
            kind: SoundKind::SmartLoop,
            bus_id: bus_id.into(),
            asset_stem: asset_stem.into(),
            explicit_stem_mapping: false,
            manifest_priority: ManifestPriority::Low,
            is_loop: None,
            variation: None,
            voice: None,
            cli_alias: None,
            ducking: None,
            tail: None,
            spatial: None,
            has_panner: None,
            container: None,
            layered: None,
            switch: None,
            scatterer: None,
            smart_loop: Some(smart_loop),
            rtpc: BTreeMap::new(),
        }
    }

    /// Returns the non-empty `bus_id` when configured.
    pub fn effective_bus_id(&self) -> Option<&str> {
        (!self.bus_id.is_empty()).then_some(self.bus_id.as_str())
    }

    /// Returns the non-empty WAV `asset_stem` when this sound owns a direct WAV asset (`Leaf` or `SmartLoop`).
    pub fn effective_asset_stem(&self) -> Option<&str> {
        (self.kind.owns_wav_asset() && !self.asset_stem.is_empty())
            .then_some(self.asset_stem.as_str())
    }
}

/// Named sound bank (`IBankConfig`). Map key is authoritative; optional `id` must match key if set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BankConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default)]
    pub sounds: Vec<String>,
}

impl BankConfig {
    /// Creates a bank containing the given list of canonical `SoundId`s.
    pub fn new(sounds: Vec<String>) -> Self {
        Self { id: None, sounds }
    }
}

/// Tri-state bus filter override inside a mixer snapshot (`MixerSnapshot.buses.<busId>.filter`).
///
/// Matches Section 10.2 of `docs/SCENEGRID-COMPATIBILITY.md`:
/// - `Inherit` (default): omitted in `.studio.json` and SceneGrid exports.
/// - `Clear`: serialized as JSON `null` (explicitly clears/bypasses the base bus filter).
/// - `Set(BusFilterConfig)`: serialized as a biquad or reverb `IFilter` object.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum SnapshotFilterOverride {
    #[default]
    Inherit,
    Clear,
    Set(BusFilterConfig),
}

impl SnapshotFilterOverride {
    /// Returns `true` when this override inherits the base bus filter (omitted on serialization).
    pub const fn is_inherit(&self) -> bool {
        matches!(self, Self::Inherit)
    }
}

impl Serialize for SnapshotFilterOverride {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Inherit => Err(serde::ser::Error::custom(
                "SnapshotFilterOverride::Inherit must be skipped during serialization",
            )),
            Self::Clear => serializer.serialize_none(),
            Self::Set(filter) => filter.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for SnapshotFilterOverride {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        match Option::<BusFilterConfig>::deserialize(deserializer)? {
            None => Ok(Self::Clear),
            Some(filter) => Ok(Self::Set(filter)),
        }
    }
}

/// Per-target send override inside a mixer snapshot (`Sends` = `Record<BusId, number | null>`).
///
/// Matches Section 10.2 of `docs/SCENEGRID-COMPATIBILITY.md`:
/// - Absent keys inherit the base/lower-layer send.
/// - `Set(f64)` serializes as a JSON number (override/modulate send level).
/// - `Remove` serializes as JSON `null` (explicitly removes the send target).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SnapshotSendOverride {
    Set(f64),
    Remove,
}

impl Serialize for SnapshotSendOverride {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Set(value) => serializer.serialize_f64(*value),
            Self::Remove => serializer.serialize_none(),
        }
    }
}

impl<'de> Deserialize<'de> for SnapshotSendOverride {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        match Option::<f64>::deserialize(deserializer)? {
            Some(value) => Ok(Self::Set(value)),
            None => Ok(Self::Remove),
        }
    }
}

/// Bus override inside a mixer snapshot (`gain`, optional tri-state `filter`, `sends` overrides, and inline `rtpc`).
///
/// Per Section 10.2 of `docs/SCENEGRID-COMPATIBILITY.md`, Draft-07 `schema.json` requires numeric
/// `gain` on every `MixerSnapshot.buses.*` entry even when overriding only `filter`, `sends`, or `rtpc`.
/// Per Section 12.2, snapshot `rtpc` never emits `null`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotBusConfig {
    #[serde(default)]
    pub gain: Option<f64>,
    #[serde(default, skip_serializing_if = "SnapshotFilterOverride::is_inherit")]
    pub filter: SnapshotFilterOverride,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sends: BTreeMap<String, SnapshotSendOverride>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rtpc: RtpcBindings,
}

impl SnapshotBusConfig {
    /// Creates a snapshot bus override with explicit gain, inherited filter, no send overrides, and no inline RTPC bindings.
    pub fn new(gain: f64) -> Self {
        Self {
            gain: Some(gain),
            filter: SnapshotFilterOverride::Inherit,
            sends: BTreeMap::new(),
            rtpc: BTreeMap::new(),
        }
    }
}

/// Mixer snapshot containing per-bus `gain`, `filter`, and `sends` overrides.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SnapshotConfig {
    #[serde(default)]
    pub buses: BTreeMap<String, SnapshotBusConfig>,
}

/// Global RTPC parameter declaration (`IGlobalRTPCParameterConfig`).
///
/// Mirrors Section 12.1 of `docs/SCENEGRID-COMPATIBILITY.md`: only optional `default_value`,
/// `attack` (ms), and `release` (ms) exist — no `min`/`max` range fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RtpcParamConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<f64>,
}

impl RtpcParamConfig {
    /// Creates an RTPC parameter configuration with optional default value and attack/release slew times (ms).
    pub const fn new(
        default_value: Option<f64>,
        attack: Option<f64>,
        release: Option<f64>,
    ) -> Self {
        Self {
            default_value,
            attack,
            release,
        }
    }
}

/// Comparison operator for action-level RTPC condition predicates (`ConditionOperator`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConditionOperator {
    #[serde(rename = "==")]
    Eq,
    #[serde(rename = "!=")]
    Ne,
    #[serde(rename = ">")]
    Gt,
    #[serde(rename = ">=")]
    Gte,
    #[serde(rename = "<")]
    Lt,
    #[serde(rename = "<=")]
    Lte,
}

impl ConditionOperator {
    /// Returns the exact SceneGrid Console wire operator string (`"=="`, `"!="`, `">"`, `">="`, `"<"`, `"<="`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Gt => ">",
            Self::Gte => ">=",
            Self::Lt => "<",
            Self::Lte => "<=",
        }
    }

    /// Parses one of the 6 verified SceneGrid Console condition operators.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "==" => Some(Self::Eq),
            "!=" => Some(Self::Ne),
            ">" => Some(Self::Gt),
            ">=" => Some(Self::Gte),
            "<" => Some(Self::Lt),
            "<=" => Some(Self::Lte),
            _ => None,
        }
    }
}

/// Action-level RTPC condition predicate (`IConditionConfig`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventActionCondition {
    pub param: String,
    pub operator: ConditionOperator,
    pub value: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hysteresis: Option<f64>,
}

impl EventActionCondition {
    /// Creates an action-level RTPC condition predicate.
    pub fn new(
        param: impl Into<String>,
        operator: ConditionOperator,
        value: f64,
        hysteresis: Option<f64>,
    ) -> Self {
        Self {
            param: param.into(),
            operator,
            value,
            hysteresis,
        }
    }
}

/// Optional stop action parameters (`IStopOptions`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StopOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_tail: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade_out: Option<f64>,
}

/// Optional blend mode field on `music_transition.options` (`TransitionBlendMode`).
///
/// NOTE: Dead field at SceneGrid Console `0.4.0` (`5792402d`) (zero runtime consumers).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransitionBlendMode {
    Overlap,
    Crossfade,
}

impl TransitionBlendMode {
    /// Returns the exact SceneGrid Console wire string (`"overlap"` or `"crossfade"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Overlap => "overlap",
            Self::Crossfade => "crossfade",
        }
    }

    /// Parses `"overlap"` or `"crossfade"`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "overlap" => Some(Self::Overlap),
            "crossfade" => Some(Self::Crossfade),
            _ => None,
        }
    }
}

/// Optional transition options for `music_transition` event actions (`TransitionOptions`).
///
/// Per Section 13.5 of `docs/SCENEGRID-COMPATIBILITY.md`, runtime-only `grid: IAudioGrid` is
/// strictly excluded so it can never be serialized to JSON and crash `0.4.0` (`5792402d`) at runtime.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MusicTransitionOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantize: Option<QuantizeType>,
    #[serde(
        default,
        alias = "quantizeInterval",
        skip_serializing_if = "Option::is_none"
    )]
    pub quantize_interval: Option<f64>,
    #[serde(
        default,
        alias = "crossfadeDuration",
        skip_serializing_if = "Option::is_none"
    )]
    pub crossfade_duration: Option<f64>,
    #[serde(
        default,
        alias = "tailDuration",
        skip_serializing_if = "Option::is_none"
    )]
    pub tail_duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interruptable: Option<bool>,
    #[serde(default, alias = "offsetMode", skip_serializing_if = "Option::is_none")]
    pub offset_mode: Option<SmartLoopOffsetMode>,
    #[serde(default, alias = "blendMode", skip_serializing_if = "Option::is_none")]
    pub blend_mode: Option<TransitionBlendMode>,
}

/// Discriminated SceneGrid event action payload (all 16 `EventAction` variants).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventActionKind {
    Play {
        target: String,
    },
    Stop {
        target: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        options: Option<StopOptions>,
    },
    Pause {
        target: String,
    },
    Resume {
        target: String,
    },
    SetMixerState {
        snapshot_name: String,
    },
    AddMixerModifier {
        snapshot_name: String,
        modifier_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        priority: Option<f64>,
    },
    RemoveMixerModifier {
        modifier_id: String,
    },
    TriggerEvent {
        target: String,
    },
    LoadBank {
        target: String,
    },
    UnloadBank {
        target: String,
    },
    CancelPending {
        #[serde(default)]
        target_tags: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stop_active_voices: Option<bool>,
    },
    /// First-class M7.1a RTPC assignment action (`ISetRtpcAction`).
    SetRtpc {
        param: String,
        value: f64,
    },
    /// First-class M8.2a music action (`IStartLoopAction`).
    StartLoop {
        #[serde(default)]
        target: String,
        #[serde(default, alias = "startRegion")]
        start_region: String,
    },
    /// First-class M8.2a music action (`IStopLoopAction`).
    StopLoop {
        #[serde(default)]
        target: String,
    },
    /// First-class M8.2a music action (`IMusicTransitionAction`).
    MusicTransition {
        #[serde(default)]
        target: String,
        #[serde(default, alias = "targetRegion")]
        target_region: String,
        #[serde(
            default,
            alias = "transitionRegionName",
            skip_serializing_if = "Option::is_none"
        )]
        transition_region_name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        options: Option<MusicTransitionOptions>,
    },
    /// First-class M8.2a music action (`IPlayStingerAction`).
    PlayStinger {
        #[serde(default)]
        target: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        quantize: Option<QuantizeType>,
        #[serde(
            default,
            alias = "referenceTrackId",
            skip_serializing_if = "Option::is_none"
        )]
        reference_track_id: Option<String>,
    },
}

impl EventActionKind {
    /// Returns the exact SceneGrid Console wire `"type"` string for this action.
    pub const fn action_type(&self) -> &'static str {
        match self {
            Self::Play { .. } => "play",
            Self::Stop { .. } => "stop",
            Self::Pause { .. } => "pause",
            Self::Resume { .. } => "resume",
            Self::SetMixerState { .. } => "set_mixer_state",
            Self::AddMixerModifier { .. } => "add_mixer_modifier",
            Self::RemoveMixerModifier { .. } => "remove_mixer_modifier",
            Self::TriggerEvent { .. } => "trigger_event",
            Self::LoadBank { .. } => "load_bank",
            Self::UnloadBank { .. } => "unload_bank",
            Self::CancelPending { .. } => "cancel_pending",
            Self::SetRtpc { .. } => "set_rtpc",
            Self::StartLoop { .. } => "start_loop",
            Self::StopLoop { .. } => "stop_loop",
            Self::MusicTransition { .. } => "music_transition",
            Self::PlayStinger { .. } => "play_stinger",
        }
    }

    /// Returns `true` when this action belongs to a still-deferred milestone.
    ///
    /// All 16 SceneGrid Console `EventAction` variants are first-class as of M8.2a.
    pub const fn is_deferred(&self) -> bool {
        false
    }
}

/// SceneGrid event action (`IBaseEventAction` metadata + `EventActionKind` payload).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventAction {
    #[serde(flatten)]
    pub kind: EventActionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probability: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<EventActionCondition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl EventAction {
    /// Wraps an `EventActionKind` with empty action-level metadata.
    pub const fn new(kind: EventActionKind) -> Self {
        Self {
            kind,
            delay: None,
            probability: None,
            condition: None,
            tags: Vec::new(),
        }
    }

    /// Creates a `play` action targeting `SoundId`.
    pub fn play(target: impl Into<String>) -> Self {
        Self::new(EventActionKind::Play {
            target: target.into(),
        })
    }

    /// Creates a `stop` action targeting `SoundId` with optional `StopOptions`.
    pub fn stop(target: impl Into<String>, options: Option<StopOptions>) -> Self {
        Self::new(EventActionKind::Stop {
            target: target.into(),
            options,
        })
    }

    /// Creates a `pause` action targeting `SoundId`.
    pub fn pause(target: impl Into<String>) -> Self {
        Self::new(EventActionKind::Pause {
            target: target.into(),
        })
    }

    /// Creates a `resume` action targeting `SoundId`.
    pub fn resume(target: impl Into<String>) -> Self {
        Self::new(EventActionKind::Resume {
            target: target.into(),
        })
    }

    /// Creates a `set_mixer_state` action targeting `SnapshotId`.
    pub fn set_mixer_state(snapshot_name: impl Into<String>) -> Self {
        Self::new(EventActionKind::SetMixerState {
            snapshot_name: snapshot_name.into(),
        })
    }

    /// Creates an `add_mixer_modifier` action targeting `SnapshotId` and dynamic `LayerId`.
    pub fn add_mixer_modifier(
        snapshot_name: impl Into<String>,
        modifier_id: impl Into<String>,
        priority: Option<f64>,
    ) -> Self {
        Self::new(EventActionKind::AddMixerModifier {
            snapshot_name: snapshot_name.into(),
            modifier_id: modifier_id.into(),
            priority,
        })
    }

    /// Creates a `remove_mixer_modifier` action clearing `LayerId`.
    pub fn remove_mixer_modifier(modifier_id: impl Into<String>) -> Self {
        Self::new(EventActionKind::RemoveMixerModifier {
            modifier_id: modifier_id.into(),
        })
    }

    /// Creates a `trigger_event` action targeting `EventId`.
    pub fn trigger_event(target: impl Into<String>) -> Self {
        Self::new(EventActionKind::TriggerEvent {
            target: target.into(),
        })
    }

    /// Creates a `load_bank` action targeting `BankId`.
    pub fn load_bank(target: impl Into<String>) -> Self {
        Self::new(EventActionKind::LoadBank {
            target: target.into(),
        })
    }

    /// Creates an `unload_bank` action targeting `BankId`.
    pub fn unload_bank(target: impl Into<String>) -> Self {
        Self::new(EventActionKind::UnloadBank {
            target: target.into(),
        })
    }

    /// Creates a `cancel_pending` action targeting `target_tags`.
    pub fn cancel_pending(target_tags: Vec<String>, stop_active_voices: Option<bool>) -> Self {
        Self::new(EventActionKind::CancelPending {
            target_tags,
            stop_active_voices,
        })
    }

    /// Creates a `set_rtpc` action setting `param` to `value`.
    pub fn set_rtpc(param: impl Into<String>, value: f64) -> Self {
        Self::new(EventActionKind::SetRtpc {
            param: param.into(),
            value,
        })
    }

    /// Creates a `start_loop` music action targeting a `SmartLoop` sound and starting region.
    pub fn start_loop(target: impl Into<String>, start_region: impl Into<String>) -> Self {
        Self::new(EventActionKind::StartLoop {
            target: target.into(),
            start_region: start_region.into(),
        })
    }

    /// Creates a `stop_loop` music action stopping a `SmartLoop` sound.
    pub fn stop_loop(target: impl Into<String>) -> Self {
        Self::new(EventActionKind::StopLoop {
            target: target.into(),
        })
    }

    /// Creates a `music_transition` action targeting a `SmartLoop` sound and region.
    pub fn music_transition(
        target: impl Into<String>,
        target_region: impl Into<String>,
        transition_region_name: Option<String>,
        options: Option<MusicTransitionOptions>,
    ) -> Self {
        Self::new(EventActionKind::MusicTransition {
            target: target.into(),
            target_region: target_region.into(),
            transition_region_name,
            options,
        })
    }

    /// Creates a `play_stinger` music action targeting any sound.
    pub fn play_stinger(
        target: impl Into<String>,
        quantize: Option<QuantizeType>,
        reference_track_id: Option<String>,
    ) -> Self {
        Self::new(EventActionKind::PlayStinger {
            target: target.into(),
            quantize,
            reference_track_id,
        })
    }

    /// Sets optional action execution delay in milliseconds (`>= 0`).
    pub const fn with_delay(mut self, delay_ms: f64) -> Self {
        self.delay = Some(delay_ms);
        self
    }

    /// Sets optional action trigger probability in `0.0..=1.0`.
    pub const fn with_probability(mut self, probability: f64) -> Self {
        self.probability = Some(probability);
        self
    }

    /// Sets optional action-level RTPC condition predicate.
    pub fn with_condition(mut self, condition: EventActionCondition) -> Self {
        self.condition = Some(condition);
        self
    }

    /// Sets action tags used by `cancel_pending`.
    pub fn with_tags(mut self, tags: Vec<String>) -> Self {
        self.tags = tags;
        self
    }
}

/// Event definition (`IEventConfig`: ordered list of `EventAction`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EventConfig {
    #[serde(default)]
    pub actions: Vec<EventAction>,
}

/// Authored WAV asset metadata used for asset planning and PCM MiB calculation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WavAssetSpec {
    pub stem: String,
    pub duration_sec: f64,
    pub channels: u16,
    pub sample_rate: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_file_name: Option<String>,
}

impl WavAssetSpec {
    /// Creates WAV metadata for an asset stem.
    pub fn new(
        stem: impl Into<String>,
        duration_sec: f64,
        channels: u16,
        sample_rate: u32,
    ) -> Self {
        Self {
            stem: stem.into(),
            duration_sec,
            channels,
            sample_rate,
            source_path: None,
            source_file_name: None,
        }
    }

    /// Creates WAV metadata referencing an on-disk WAV source path.
    pub fn with_source(
        stem: impl Into<String>,
        source_path: impl Into<String>,
        duration_sec: f64,
        channels: u16,
        sample_rate: u32,
    ) -> Self {
        let source_path = source_path.into();
        let source_file_name = std::path::Path::new(&source_path)
            .file_name()
            .and_then(|name| name.to_str())
            .map(ToString::to_string);
        Self {
            stem: stem.into(),
            duration_sec,
            channels,
            sample_rate,
            source_path: Some(source_path),
            source_file_name,
        }
    }
}

/// Root Milestone 1 SceneGrid Studio project aggregate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioProject {
    pub metadata: ProjectMetadata,
    #[serde(default)]
    pub export_settings: ExportSettings,
    #[serde(default)]
    pub buses: BTreeMap<String, BusConfig>,
    #[serde(default)]
    pub sounds: BTreeMap<String, SoundConfig>,
    #[serde(default)]
    pub banks: BTreeMap<String, BankConfig>,
    #[serde(default)]
    pub snapshots: BTreeMap<String, SnapshotConfig>,
    #[serde(default)]
    pub events: BTreeMap<String, EventConfig>,
    #[serde(default)]
    pub assets: BTreeMap<String, WavAssetSpec>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rtpc_manifest: BTreeMap<String, RtpcParamConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequencer: Option<SequencerConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub music_fsm: Option<MusicFsmConfig>,
}

impl StudioProject {
    /// Creates an empty Milestone 1 Studio project with pinned Console metadata.
    pub fn new(project_name: impl Into<String>) -> Self {
        Self {
            metadata: ProjectMetadata::new(project_name),
            export_settings: ExportSettings::default(),
            buses: BTreeMap::new(),
            sounds: BTreeMap::new(),
            banks: BTreeMap::new(),
            snapshots: BTreeMap::new(),
            events: BTreeMap::new(),
            assets: BTreeMap::new(),
            rtpc_manifest: BTreeMap::new(),
            sequencer: None,
            music_fsm: None,
        }
    }
}
