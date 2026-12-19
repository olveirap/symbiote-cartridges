use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};
use symbiote_core::PostureAxis;
use uuid::Uuid;

pub use crate::cartridge::CartridgeContractError;

/// Fixed number of canonical behavioral polarity axes (`MAX_POLARITY_AXES = 7`).
pub const MAX_POLARITY_AXES: usize = 7;

/// Cartridge-layer domain identifier (`0..=8`) preserving backwards-compatible YAML deserialization
/// for v3.1.0 declarative `.symcart` manifests (`elem_steel`..`elem_dark` and canonical names).
#[derive(
    Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default,
)]
pub enum DomainId {
    #[default]
    #[serde(rename = "elem_steel", alias = "architecture")]
    ElemSteel,
    #[serde(rename = "elem_electric", alias = "implementation")]
    ElemElectric,
    #[serde(rename = "elem_water", alias = "research")]
    ElemWater,
    #[serde(rename = "elem_ice", alias = "verification")]
    ElemIce,
    #[serde(rename = "elem_fire", alias = "delivery")]
    ElemFire,
    #[serde(rename = "elem_earth", alias = "maintenance")]
    ElemEarth,
    #[serde(rename = "elem_wind", alias = "coordination")]
    ElemWind,
    #[serde(rename = "elem_light", alias = "recovery")]
    ElemLight,
    #[serde(rename = "elem_dark", alias = "overdrive")]
    ElemDark,
}

impl DomainId {
    pub const ALL: [DomainId; 9] = [
        DomainId::ElemSteel,
        DomainId::ElemElectric,
        DomainId::ElemWater,
        DomainId::ElemIce,
        DomainId::ElemFire,
        DomainId::ElemEarth,
        DomainId::ElemWind,
        DomainId::ElemLight,
        DomainId::ElemDark,
    ];

    pub const fn as_str(&self) -> &'static str {
        match self {
            DomainId::ElemSteel => "elem_steel",
            DomainId::ElemElectric => "elem_electric",
            DomainId::ElemWater => "elem_water",
            DomainId::ElemIce => "elem_ice",
            DomainId::ElemFire => "elem_fire",
            DomainId::ElemEarth => "elem_earth",
            DomainId::ElemWind => "elem_wind",
            DomainId::ElemLight => "elem_light",
            DomainId::ElemDark => "elem_dark",
        }
    }

    #[inline]
    pub const fn slot_index(&self) -> u8 {
        match self {
            DomainId::ElemSteel => 0,
            DomainId::ElemElectric => 1,
            DomainId::ElemWater => 2,
            DomainId::ElemIce => 3,
            DomainId::ElemFire => 4,
            DomainId::ElemEarth => 5,
            DomainId::ElemWind => 6,
            DomainId::ElemLight => 7,
            DomainId::ElemDark => 8,
        }
    }

    #[inline]
    pub const fn from_slot(slot: u8) -> Option<Self> {
        match slot {
            0 => Some(DomainId::ElemSteel),
            1 => Some(DomainId::ElemElectric),
            2 => Some(DomainId::ElemWater),
            3 => Some(DomainId::ElemIce),
            4 => Some(DomainId::ElemFire),
            5 => Some(DomainId::ElemEarth),
            6 => Some(DomainId::ElemWind),
            7 => Some(DomainId::ElemLight),
            8 => Some(DomainId::ElemDark),
            _ => None,
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "elem_steel" | "architecture" => Some(DomainId::ElemSteel),
            "elem_electric" | "implementation" => Some(DomainId::ElemElectric),
            "elem_water" | "research" => Some(DomainId::ElemWater),
            "elem_ice" | "verification" => Some(DomainId::ElemIce),
            "elem_fire" | "delivery" => Some(DomainId::ElemFire),
            "elem_earth" | "maintenance" => Some(DomainId::ElemEarth),
            "elem_wind" | "coordination" => Some(DomainId::ElemWind),
            "elem_light" | "recovery" => Some(DomainId::ElemLight),
            "elem_dark" | "overdrive" => Some(DomainId::ElemDark),
            _ => None,
        }
    }
}

/// Converts a work-safe [`symbiote_core::DomainId`] slot (`0..=8`) to [`DomainId`].
impl From<symbiote_core::DomainId> for DomainId {
    fn from(value: symbiote_core::DomainId) -> Self {
        DomainId::from_slot(value.slot_index()).unwrap_or_default()
    }
}

/// Converts a cartridge [`DomainId`] slot (`0..=8`) to work-safe [`symbiote_core::DomainId`].
impl From<DomainId> for symbiote_core::DomainId {
    fn from(value: DomainId) -> Self {
        symbiote_core::DomainId::from_slot(value.slot_index()).unwrap_or_default()
    }
}

/// Trainable scalar parameter keys declared in v3.1.0 cartridge transition conditions.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ParamId {
    #[serde(rename = "param_depth")]
    ParamDepth,
    #[serde(rename = "param_output")]
    ParamOutput,
    #[serde(rename = "param_speed")]
    ParamSpeed,
    #[serde(rename = "param_endurance")]
    ParamEndurance,
    #[serde(rename = "param_recovery")]
    ParamRecovery,
}

impl ParamId {
    pub const ALL: [ParamId; 5] = [
        ParamId::ParamDepth,
        ParamId::ParamOutput,
        ParamId::ParamSpeed,
        ParamId::ParamEndurance,
        ParamId::ParamRecovery,
    ];

    pub const fn as_str(&self) -> &'static str {
        match self {
            ParamId::ParamDepth => "param_depth",
            ParamId::ParamOutput => "param_output",
            ParamId::ParamSpeed => "param_speed",
            ParamId::ParamEndurance => "param_endurance",
            ParamId::ParamRecovery => "param_recovery",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "param_depth" => Some(ParamId::ParamDepth),
            "param_output" => Some(ParamId::ParamOutput),
            "param_speed" => Some(ParamId::ParamSpeed),
            "param_endurance" => Some(ParamId::ParamEndurance),
            "param_recovery" => Some(ParamId::ParamRecovery),
            _ => None,
        }
    }
}

/// Universal behavioral polarities declared in cartridge lexicons and edge gates.
#[repr(u8)]
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BehavioralPolarity {
    ValorVsAvoidance = 0,
    TemperanceVsRecklessness = 1,
    DiscernmentVsThrashing = 2,
    IntegrityVsRationalization = 3,
    ConstancyVsVolatility = 4,
    ResilienceVsDespair = 5,
    SynergyVsObsession = 6,
}

impl BehavioralPolarity {
    pub const ALL: [BehavioralPolarity; MAX_POLARITY_AXES] = [
        BehavioralPolarity::ValorVsAvoidance,
        BehavioralPolarity::TemperanceVsRecklessness,
        BehavioralPolarity::DiscernmentVsThrashing,
        BehavioralPolarity::IntegrityVsRationalization,
        BehavioralPolarity::ConstancyVsVolatility,
        BehavioralPolarity::ResilienceVsDespair,
        BehavioralPolarity::SynergyVsObsession,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn bit(self) -> u8 {
        1u8 << (self as u8)
    }

    #[inline]
    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(BehavioralPolarity::ValorVsAvoidance),
            1 => Some(BehavioralPolarity::TemperanceVsRecklessness),
            2 => Some(BehavioralPolarity::DiscernmentVsThrashing),
            3 => Some(BehavioralPolarity::IntegrityVsRationalization),
            4 => Some(BehavioralPolarity::ConstancyVsVolatility),
            5 => Some(BehavioralPolarity::ResilienceVsDespair),
            6 => Some(BehavioralPolarity::SynergyVsObsession),
            _ => None,
        }
    }

    #[inline]
    pub const fn as_str(&self) -> &'static str {
        match self {
            BehavioralPolarity::ValorVsAvoidance => "ValorVsAvoidance",
            BehavioralPolarity::TemperanceVsRecklessness => "TemperanceVsRecklessness",
            BehavioralPolarity::DiscernmentVsThrashing => "DiscernmentVsThrashing",
            BehavioralPolarity::IntegrityVsRationalization => "IntegrityVsRationalization",
            BehavioralPolarity::ConstancyVsVolatility => "ConstancyVsVolatility",
            BehavioralPolarity::ResilienceVsDespair => "ResilienceVsDespair",
            BehavioralPolarity::SynergyVsObsession => "SynergyVsObsession",
        }
    }

    #[inline]
    pub const fn default_domain(self) -> DomainId {
        match self {
            BehavioralPolarity::TemperanceVsRecklessness => DomainId::ElemDark,
            BehavioralPolarity::DiscernmentVsThrashing => DomainId::ElemIce,
            BehavioralPolarity::ValorVsAvoidance
            | BehavioralPolarity::IntegrityVsRationalization
            | BehavioralPolarity::ConstancyVsVolatility => DomainId::ElemSteel,
            BehavioralPolarity::ResilienceVsDespair | BehavioralPolarity::SynergyVsObsession => {
                DomainId::ElemLight
            }
        }
    }

    pub fn argmin(scores: &[f32; MAX_POLARITY_AXES]) -> Self {
        let mut best_axis = BehavioralPolarity::ValorVsAvoidance;
        let mut best_score = scores[0];
        for axis in BehavioralPolarity::ALL.into_iter().skip(1) {
            let val = scores[axis.index()];
            if val < best_score {
                best_score = val;
                best_axis = axis;
            }
        }
        best_axis
    }

    pub fn argmax(scores: &[f32; MAX_POLARITY_AXES]) -> Self {
        let mut best_axis = BehavioralPolarity::ValorVsAvoidance;
        let mut best_score = scores[0];
        for axis in BehavioralPolarity::ALL.into_iter().skip(1) {
            let val = scores[axis.index()];
            if val > best_score {
                best_score = val;
                best_axis = axis;
            }
        }
        best_axis
    }
}

/// Catalyst trigger types referenced by cartridge lexicons and evolution edges.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[allow(non_camel_case_types)]
pub enum CatalystTriggerType {
    Corrupted_Evolution,
    Virtue_Awakened,
    #[serde(alias = "AnomalyResonanceOpen")]
    Anomaly_Resonance_Open,
    #[serde(alias = "AnomalyResonanceResolved")]
    Anomaly_Resonance_Resolved,
    Shadow_Synthesis,
}

impl CatalystTriggerType {
    #[allow(non_upper_case_globals)]
    pub const AnomalyResonanceOpen: Self = Self::Anomaly_Resonance_Open;
    #[allow(non_upper_case_globals)]
    pub const AnomalyResonanceResolved: Self = Self::Anomaly_Resonance_Resolved;

    pub const fn as_str(&self) -> &'static str {
        match self {
            CatalystTriggerType::Corrupted_Evolution => "Corrupted_Evolution",
            CatalystTriggerType::Virtue_Awakened => "Virtue_Awakened",
            CatalystTriggerType::Anomaly_Resonance_Open => "Anomaly_Resonance_Open",
            CatalystTriggerType::Anomaly_Resonance_Resolved => "Anomaly_Resonance_Resolved",
            CatalystTriggerType::Shadow_Synthesis => "Shadow_Synthesis",
        }
    }

    pub const fn is_evolution_catalyst(self) -> bool {
        !matches!(self, CatalystTriggerType::Anomaly_Resonance_Open)
    }
}

/// Inflection event payload passed into cartridge transition evaluation.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CatalystTrigger {
    pub trigger_type: CatalystTriggerType,
    #[serde(default)]
    pub polarity_axis: Option<BehavioralPolarity>,
    #[serde(default)]
    pub domain_slot: Option<u8>,
    pub evidence_signal_ids: Vec<String>,
}

/// Lifecycle persistence mode selector checked during Warp Ascension / Jogress gating.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum LifecyclePersistenceMode {
    PrimeAnchor {
        home_node_id: String,
        unlocked_matrix: alloc::collections::BTreeSet<String>,
        current_epoch: u32,
        equipped_sanctuary_spirits: [Option<Uuid>; 3],
    },
    ExpeditionVessel {
        expedition_label: String,
        target_roster_id: String,
        bound_prime_uuid: Option<Uuid>,
    },
}

/// Pure read-only companion state projection consumed by [`crate::cartridge`] evaluation rules.
/// Keeps `symcart_abi` completely decoupled from `digital-symbiote` entity/vault crates.
pub trait CartridgeEvalState {
    fn current_node_id(&self) -> &str;
    fn generation(&self) -> u32;
    fn aptitude_ceiling(&self) -> u32;
    fn care_mistakes(&self) -> u32;
    fn fatigue_score(&self) -> f64;
    fn discipline_score(&self) -> f64;
    fn total_stats(&self) -> f64;
    fn param_by_key(&self, key: &str) -> Option<f64>;
    fn posture_vector(&self) -> &BTreeMap<PostureAxis, f64>;
    fn domain_affinities(&self) -> &BTreeMap<DomainId, f64>;
    fn has_awakened_virtue(&self, polarity: BehavioralPolarity) -> bool;
    fn top_domain(&self) -> Option<DomainId>;
    fn equipped_spirit_ids(&self) -> [Option<Uuid>; 3];
    fn persistence_mode(&self) -> &LifecyclePersistenceMode;
}

/// Pure read-only projection of a companion spirit buff consumed by Jogress / fusion checks.
pub trait SpiritBuffView {
    fn vessel_uuid(&self) -> Uuid;
    fn has_vault_signature(&self) -> bool;
    fn awakened_polarity(&self) -> Option<BehavioralPolarity>;
    fn mastered_domain_slot(&self) -> u8;
}

/// Zero-sized empty [`SpiritBuffView`] used for typed empty spirit slices (`&[] as &[NoSpirit]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoSpirit;

impl SpiritBuffView for NoSpirit {
    fn vessel_uuid(&self) -> Uuid {
        Uuid::nil()
    }
    fn has_vault_signature(&self) -> bool {
        false
    }
    fn awakened_polarity(&self) -> Option<BehavioralPolarity> {
        None
    }
    fn mastered_domain_slot(&self) -> u8 {
        0
    }
}

/// Cartridge validation and archive loading errors (ABI v3.1.0).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum CartridgeError {
    IoError(String),
    YamlParseError(String),
    ContractError(CartridgeContractError),
    InvalidAstExpression {
        context: String,
        expression: String,
        reason: String,
    },
    InvalidQuotaBucket {
        context: String,
        min_quota_required: u8,
        pool_size: u8,
    },
    InvalidRosterSlot {
        roster_id: String,
        species_id: String,
    },
    MissingFallbackNode {
        node_id: String,
        fallback_target: String,
    },
    MissingAssetPath(String),
    ArchiveSizeExceeded {
        total_bytes: u64,
        max_bytes: u64,
    },
    InvalidArchive(String),
    InvalidAssetLock(String),
    AssetHashMismatch {
        path: String,
        expected_sha256: String,
        actual_sha256: String,
    },
    InvalidAtlasDimensions {
        path: String,
        width: u32,
        height: u32,
        cell_size_px: (u16, u16),
        reason: String,
    },
}

impl From<CartridgeContractError> for CartridgeError {
    fn from(err: CartridgeContractError) -> Self {
        CartridgeError::ContractError(err)
    }
}
