use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cmp::Ordering;
use core::fmt;
use serde::de::{self, MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::types::{
    BehavioralPolarity, CartridgeEvalState, CatalystTrigger, CatalystTriggerType, DomainId,
    LifecyclePersistenceMode, NoSpirit, ParamId, SpiritBuffView,
};
use symbiote_core::PostureAxis;

/// Fixed-width register indices ensuring `#![no_std]` array performance (`mod-05b-cartridge-contract`).
pub const MAX_DOMAIN_SLOTS: usize = 16;
pub const MAX_PARAM_SLOTS: usize = 8;
pub const MAX_POSTURE_SLOTS: usize = 4;
/// Canonical ABI version implemented by self-contained `.symcart` bundles (`mod-05b`).
pub const CARTRIDGE_ABI_VERSION: &str = "3.1.0";
/// Maximum total uncompressed size (`16 MiB` = `16_777_216` bytes) of a `.symcart` bundle (`mod-05b`).
pub const MAX_CARTRIDGE_UNCOMPRESSED_BYTES: u64 = 16_777_216;

/// Epistemic discipline gating tier determining whether objective proof is required (`symbiote_core`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisciplineTier {
    /// Casual, restorative, or entertainment actions (e.g., watching anime, resting, hanging out).
    /// Proof is NEVER required; self-reports automatically receive effective tau = 1.0.
    IntrinsicExempt,
    /// Standard daily habits and exploration. Self-report receives tau = 0.85; proof boosts to 1.0.
    ModerateCraft,
    /// High-discipline claims (RigorousVerification, StructuralDesign, KineticHighIntensity, or ActiveCrucible goals).
    /// Uncorroborated self-report is gated at tau = 0.50; requires objective proof to unlock tau = 1.0 and 1.25x bonus.
    HighDisciplineGated,
}

/// Universal sensory categories emitted by Mod-01 (`Sensory & Semantic Ingest`).
/// Cartridges self-register how these 9 universal signals route into their custom domains and params.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CanonicalActivityCategory {
    /// Foundational planning, architecture, curriculum/routine design, worldbuilding.
    #[serde(alias = "SystemArchitecture")]
    StructuralDesign,
    /// Hands-on craft, coding, drills, cooking, instrument practice, active chores.
    #[serde(alias = "ScriptingAutomation")]
    TacticalExecution,
    /// Reading, studying, watching educational media, deep lore/media consumption.
    #[serde(alias = "LiteratureResearch")]
    KnowledgeExploration,
    /// Testing, auditing, exams, form checks, self-assessment, reviews.
    #[serde(alias = "FormalVerification")]
    RigorousVerification,
    /// Sports, workouts, intense gaming, live performances, high-tempo sprints.
    KineticHighIntensity,
    /// Conditioning, long walks, commuting, steady maintenance, repetitive grinding.
    SomaticEndurance,
    /// Hanging out with friends, meetings, teaching, co-op play, communication.
    #[serde(alias = "CoordinationTriage")]
    SocialAlignment,
    /// Watching anime/movies, casual entertainment, hobbies, meditation, rest.
    #[serde(alias = "RestorativeSanctuary")]
    LeisureAndSanctuary,
    /// Late-night binging or crunching past scheduled sleep/rest boundaries.
    #[serde(alias = "NocturnalCrunch")]
    BoundaryOverdrive,
}

impl CanonicalActivityCategory {
    #[allow(non_upper_case_globals)]
    pub const SystemArchitecture: Self = Self::StructuralDesign;
    #[allow(non_upper_case_globals)]
    pub const ScriptingAutomation: Self = Self::TacticalExecution;
    #[allow(non_upper_case_globals)]
    pub const LiteratureResearch: Self = Self::KnowledgeExploration;
    #[allow(non_upper_case_globals)]
    pub const FormalVerification: Self = Self::RigorousVerification;
    #[allow(non_upper_case_globals)]
    pub const CoordinationTriage: Self = Self::SocialAlignment;
    #[allow(non_upper_case_globals)]
    pub const RestorativeSanctuary: Self = Self::LeisureAndSanctuary;
    #[allow(non_upper_case_globals)]
    pub const NocturnalCrunch: Self = Self::BoundaryOverdrive;

    pub const ALL: [CanonicalActivityCategory; 9] = [
        CanonicalActivityCategory::StructuralDesign,
        CanonicalActivityCategory::TacticalExecution,
        CanonicalActivityCategory::KnowledgeExploration,
        CanonicalActivityCategory::RigorousVerification,
        CanonicalActivityCategory::KineticHighIntensity,
        CanonicalActivityCategory::SomaticEndurance,
        CanonicalActivityCategory::SocialAlignment,
        CanonicalActivityCategory::LeisureAndSanctuary,
        CanonicalActivityCategory::BoundaryOverdrive,
    ];

    /// Canonical universal display name for this action mode.
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            CanonicalActivityCategory::StructuralDesign => "StructuralDesign",
            CanonicalActivityCategory::TacticalExecution => "TacticalExecution",
            CanonicalActivityCategory::KnowledgeExploration => "KnowledgeExploration",
            CanonicalActivityCategory::RigorousVerification => "RigorousVerification",
            CanonicalActivityCategory::KineticHighIntensity => "KineticHighIntensity",
            CanonicalActivityCategory::SomaticEndurance => "SomaticEndurance",
            CanonicalActivityCategory::SocialAlignment => "SocialAlignment",
            CanonicalActivityCategory::LeisureAndSanctuary => "LeisureAndSanctuary",
            CanonicalActivityCategory::BoundaryOverdrive => "BoundaryOverdrive",
        }
    }

    /// Deterministic proof-discipline gating tier for this action mode.
    pub fn discipline_tier(&self, is_active_crucible: bool) -> DisciplineTier {
        if is_active_crucible {
            return DisciplineTier::HighDisciplineGated;
        }
        match self {
            Self::LeisureAndSanctuary | Self::SocialAlignment => DisciplineTier::IntrinsicExempt,
            Self::KnowledgeExploration
            | Self::TacticalExecution
            | Self::SomaticEndurance
            | Self::BoundaryOverdrive => DisciplineTier::ModerateCraft,
            Self::StructuralDesign | Self::RigorousVerification | Self::KineticHighIntensity => {
                DisciplineTier::HighDisciplineGated
            }
        }
    }

    /// Compact wire discriminant (`0..=8`) for fixed-width continuity frames.
    #[inline]
    pub const fn code(self) -> u8 {
        match self {
            CanonicalActivityCategory::StructuralDesign => 0,
            CanonicalActivityCategory::TacticalExecution => 1,
            CanonicalActivityCategory::KnowledgeExploration => 2,
            CanonicalActivityCategory::RigorousVerification => 3,
            CanonicalActivityCategory::KineticHighIntensity => 4,
            CanonicalActivityCategory::SomaticEndurance => 5,
            CanonicalActivityCategory::SocialAlignment => 6,
            CanonicalActivityCategory::LeisureAndSanctuary => 7,
            CanonicalActivityCategory::BoundaryOverdrive => 8,
        }
    }

    /// Decodes a compact wire discriminant (`0..=8`) back into [`CanonicalActivityCategory`].
    #[inline]
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(CanonicalActivityCategory::StructuralDesign),
            1 => Some(CanonicalActivityCategory::TacticalExecution),
            2 => Some(CanonicalActivityCategory::KnowledgeExploration),
            3 => Some(CanonicalActivityCategory::RigorousVerification),
            4 => Some(CanonicalActivityCategory::KineticHighIntensity),
            5 => Some(CanonicalActivityCategory::SomaticEndurance),
            6 => Some(CanonicalActivityCategory::SocialAlignment),
            7 => Some(CanonicalActivityCategory::LeisureAndSanctuary),
            8 => Some(CanonicalActivityCategory::BoundaryOverdrive),
            _ => None,
        }
    }
}

/// Pure `#![no_std]` IEEE-754 Newton-Raphson square root for deterministic cosine similarity.
#[inline]
pub fn sqrt_f64(x: f64) -> f64 {
    if x <= 0.0 || x.is_nan() {
        return 0.0;
    }
    let mut guess = f64::from_bits((x.to_bits() >> 1) + 0x1ff8_0000_0000_0000);
    for _ in 0..6 {
        guess = 0.5 * (guess + x / guess);
    }
    guess
}

/// Declarative feature flags: the cartridge tells the engine which mechanics to activate (`mod-05b`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct EngineCapabilities {
    /// Maximum developmental tier ceiling (e.g., `6` for Tier 6 Apex, `4` for Standard).
    pub max_tier_ceiling: u8,
    /// True = use DiM/Egg subset charts; False = single global graph.
    pub enable_egg_rosters: bool,
    /// True = allow backward De-Digivolution (`DegenerateRevert`) with ABI ceiling gains.
    pub enable_abi_degeneration: bool,
    /// True = track neglected shadow vector for Jogress fusions.
    pub enable_shadow_synthesis: bool,
    /// True = enable 3-turn Archetypal interviews on signal ambiguity.
    pub enable_socratic_communion: bool,
}

impl Default for EngineCapabilities {
    fn default() -> Self {
        Self {
            max_tier_ceiling: 6,
            enable_egg_rosters: true,
            enable_abi_degeneration: true,
            enable_shadow_synthesis: true,
            enable_socratic_communion: true,
        }
    }
}

/// Multi-factor tie-breaker weights (`header.tie_breaker_weights` in `manifest.yaml`).
///
/// $$\text{EdgeScore} = w_1(\text{QuotaCompletionRatio}) + w_2(\text{CosineSim}) + w_3(\text{TargetElementResonance}) + w_4(\text{NoveltyBonus})$$
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct TieBreakerWeights {
    #[serde(alias = "quota_weight")]
    pub quota_completion_weight: f32,
    pub posture_affinity_weight: f32,
    pub element_affinity_weight: f32,
    pub unseen_dex_bonus: f32,
}

impl Default for TieBreakerWeights {
    fn default() -> Self {
        Self {
            quota_completion_weight: 0.40,
            posture_affinity_weight: 0.25,
            element_affinity_weight: 0.25,
            unseen_dex_bonus: 0.10,
        }
    }
}

/// Single atomic domain slot binding (`0..MAX_DOMAIN_SLOTS`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DomainRegisterDef {
    pub slot_index: u8,
    pub domain_id: String,
    pub display_name: String,
    #[serde(default)]
    pub field_group: String,
    #[serde(default)]
    pub tint_rgba: [f32; 4],
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// Single scalar capacity parameter slot binding (`0..MAX_PARAM_SLOTS`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ParamRegisterDef {
    pub slot_index: u8,
    pub param_id: String,
    pub display_name: String,
    pub short_label: String,
}

/// Binds human-readable cartridge keys (e.g., `"elem_steel"`) to fixed engine array indices (`0..15`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct RegisterAllocation {
    /// Length `1..=16` (`MAX_DOMAIN_SLOTS`).
    pub active_domains: Vec<DomainRegisterDef>,
    /// Length `1..=8` (`MAX_PARAM_SLOTS`).
    pub active_params: Vec<ParamRegisterDef>,
    /// Named additive sums of domain keys (e.g., `"metal_empire": ["elem_steel", "elem_electric"]`).
    #[serde(default)]
    pub field_macros: BTreeMap<String, Vec<String>>,
}

/// Self-registered routing rule: maps a universal Mod-01 signal to cartridge registers (`mod-05b`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SensoryRouteRule {
    pub on_category: CanonicalActivityCategory,
    /// Must exist in `register_allocation.active_domains`.
    pub primary_domain: String,
    /// If `Some`, must exist in `register_allocation.active_domains`.
    #[serde(default)]
    pub secondary_domain: Option<String>,
    /// Must exist in `register_allocation.active_params`.
    pub primary_param: String,
    /// Primary/secondary domain weight split, e.g., `(0.75, 0.25)`.
    pub domain_weight_split: (f32, f32),
    /// Optional convergence threshold override for this category (`[0.0, 1.0]`).
    #[serde(default)]
    pub min_convergence_eta: Option<f32>,
    /// When `true`, high-threshold compliance shifts polarity/strain inversely (e.g. crunch risk).
    #[serde(default)]
    pub invert_over_threshold: bool,
}

/// Self-Registration Manifest Header (`CartridgeHeader` in `mod-05b-cartridge-contract`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CartridgeHeader {
    pub cartridge_id: String,
    /// SemVer string: must satisfy `^3.0.0`.
    pub contract_version: String,
    pub display_name: String,
    pub author: String,
    #[serde(default)]
    pub description: String,
    pub engine_capabilities: EngineCapabilities,
    pub register_allocation: RegisterAllocation,
    pub sensory_routing: Vec<SensoryRouteRule>,
    pub tie_breaker_weights: TieBreakerWeights,
}

/// Localized posture metadata (`lexicon_map.postures`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PostureLexicon {
    pub name: String,
    pub badge: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// Localized atomic domain metadata (`lexicon_map.domains`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DomainLexicon {
    pub name: String,
    pub field_group: String,
    pub tint_rgba: [f32; 4],
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// Localized capacity parameter metadata (`lexicon_map.capacity_params`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ParamLexicon {
    pub name: String,
    pub short_label: String,
}

/// Localized strain metric metadata (`lexicon_map.strain_metrics`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct StrainLexicon {
    pub name: String,
    pub icon: String,
}

/// Localized catalyst ceremony metadata (`lexicon_map.catalysts`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CatalystLexicon {
    pub name: String,
    pub ceremony_shader: String,
}

/// Localized Virtue <-> Vice polarity terminology and Socratic rub prompt (`lexicon_map.polarities`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PolarityLexicon {
    pub virtue_name: String,
    pub vice_name: String,
    pub virtue_badge: String,
    #[serde(default)]
    pub corrupted_trigger_label: String,
    #[serde(alias = "socratic_rub_prompt")]
    pub socratic_rub: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// Localized generational inheritance & ABI terminology (`lexicon_map.inheritance`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct InheritanceLexicon {
    pub aptitude_abi_name: String,
    pub aptitude_abi_short: String,
    pub lineage_imprint_name: String,
    pub rebirth_ceremony_name: String,
}

/// Complete lexicon mapping abstract engine identifiers to diegetic lore (`mod-05b-cartridge-contract`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct LexiconMap {
    pub postures: BTreeMap<PostureAxis, PostureLexicon>,
    #[serde(default)]
    pub domains: BTreeMap<String, DomainLexicon>,
    #[serde(default)]
    pub field_macros: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub capacity_params: BTreeMap<ParamId, ParamLexicon>,
    pub strain_metrics: BTreeMap<String, StrainLexicon>,
    pub catalysts: BTreeMap<CatalystTriggerType, CatalystLexicon>,
    #[serde(default)]
    pub polarities: BTreeMap<BehavioralPolarity, PolarityLexicon>,
    #[serde(default)]
    pub inheritance: InheritanceLexicon,
}

/// Developmental progression rule for a stage tier (`tier_definitions`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressionMode {
    #[serde(rename = "automatic_hatch")]
    AutomaticHatch,
    #[serde(rename = "kinetic_routine")]
    KineticRoutine,
    #[serde(rename = "catalyst_required")]
    CatalystRequired,
    #[serde(rename = "synthesis_catalyst_only")]
    SynthesisCatalystOnly,
}

/// Global developmental tier definition (`tier_definitions` in `manifest.yaml`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TierDefinition {
    pub tier: u8,
    pub stage_id: String,
    pub stage_label: String,
    pub default_lifespan_hours: u32,
    pub progression_mode: ProgressionMode,
    pub allows_jogress: bool,
    #[serde(default)]
    pub aptitude_inheritance_rate: f32,
    #[serde(default)]
    pub base_abi_cap: f32,
}

/// Single contiguous animation clip span inside a sprite atlas (`mod-05b` ABI v3.1.0).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameSpan {
    pub start_frame: u16,
    pub frame_count: u8,
    pub fps: u8,
}

impl FrameSpan {
    /// Returns the exclusive ending frame index (`start_frame + frame_count`).
    #[inline]
    pub fn end_frame_exclusive(&self) -> u32 {
        (self.start_frame as u32).saturating_add(self.frame_count as u32)
    }

    /// Returns `true` if `frame_index` falls within `[start_frame, start_frame + frame_count)`.
    #[inline]
    pub fn contains(&self, frame_index: u16) -> bool {
        let idx = frame_index as u32;
        idx >= (self.start_frame as u32) && idx < self.end_frame_exclusive()
    }
}

/// Required behavioral animation clips mapped onto a species sprite atlas (`mod-05b` ABI v3.1.0).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct AnimationClipMap {
    /// Default ambient idle loop when `MirrorState::Idle` / `Resonance`.
    pub idle_loop: FrameSpan,
    /// Sweating, panting, desynced, or wounded loop when `fatigue_score >= 0.75`.
    pub strain_loop: FrameSpan,
    /// Sleeping, meditating, or campfire rest loop when `MirrorState::DormantHibernation`.
    pub dormant_loop: FrameSpan,
    /// Short celebratory or evolutionary pose played strictly at session end.
    pub boundary_payoff: FrameSpan,
}

impl AnimationClipMap {
    /// Returns all four standard clips as `(name, span)` pairs.
    #[inline]
    pub fn all_clips(&self) -> [(&'static str, FrameSpan); 4] {
        [
            ("idle_loop", self.idle_loop),
            ("strain_loop", self.strain_loop),
            ("dormant_loop", self.dormant_loop),
            ("boundary_payoff", self.boundary_payoff),
        ]
    }
}

/// Multi-entity compositing geometry for desktop overlay rendering (`mod-05b` ABI v3.1.0).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub enum FormationLayout {
    /// Single entity sprite (Tiers 0–5).
    #[default]
    SingleEntity,
    /// Quad-entity camp formation for Tier 6 `UltraJogress` Party Synthesis.
    QuadPartyCamp {
        companion_offsets_px: [(i16, i16); 3],
    },
}

/// Optional compositing layers for modular equipment overlays and party synthesis (`mod-05b` ABI v3.1.0).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct CompositingLayerSpec {
    /// Maps low/mid/high Convergence Ratio or `equip_armory_tier` to visual gear overlays.
    #[serde(default)]
    pub equipment_overlay_paths: Option<[String; 3]>,
    #[serde(default)]
    pub formation_layout: FormationLayout,
}

/// Standardized sprite atlas, grid geometry, compositing, and shader uniform descriptor
/// (`atlas_descriptor` in `species_registry`, `mod-05b` ABI v3.1.0).
/// Enforces the Zero-Distraction Contract by separating the mandatory 0-FPS `static_focus_frame`
/// from boundary/idle animation frame spans.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AtlasDescriptor {
    /// Internal archive path (e.g., `"atlases/entities/tier2_node.png"`).
    pub atlas_path: String,
    /// Pixel width/height of a single sprite grid cell (e.g., `(32, 32)` or `(48, 48)`).
    pub cell_size_px: (u16, u16),
    pub grid_columns: u8,
    pub grid_rows: u8,
    /// Bottom-center grounding pixel inside a cell for desktop overlay alignment.
    pub anchor_pivot_px: (u16, u16),
    /// Mandatory 0-FPS static keyframe index rendered while `MirrorState::Working` is active.
    pub static_focus_frame: u16,
    pub clips: AnimationClipMap,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compositing: Option<CompositingLayerSpec>,
    #[serde(default = "default_aura_tint")]
    pub elemental_aura_tint: [f32; 4],
    #[serde(default = "default_glitch_resistance")]
    pub glitch_resistance: f32,
}

impl AtlasDescriptor {
    /// Highest frame index referenced by `static_focus_frame` or any `AnimationClipMap` span.
    pub fn max_referenced_frame(&self) -> u16 {
        let mut max_f = self.static_focus_frame;
        for (_, span) in self.clips.all_clips() {
            if span.frame_count > 0 {
                let last = span
                    .start_frame
                    .saturating_add((span.frame_count - 1) as u16);
                if last > max_f {
                    max_f = last;
                }
            }
        }
        max_f
    }

    /// Total number of grid cells declared by `grid_columns * grid_rows`.
    #[inline]
    pub fn declared_cell_capacity(&self) -> u32 {
        (self.grid_columns as u32) * (self.grid_rows as u32)
    }

    /// Expected pixel `(width, height)` for a sprite sheet matching `cell_size_px` and grid layout.
    #[inline]
    pub fn expected_pixel_dimensions(&self) -> (u32, u32) {
        (
            (self.cell_size_px.0 as u32) * (self.grid_columns as u32),
            (self.cell_size_px.1 as u32) * (self.grid_rows as u32),
        )
    }
}

#[derive(Deserialize)]
struct AtlasDescriptorV31Wire {
    atlas_path: String,
    cell_size_px: (u16, u16),
    grid_columns: u8,
    grid_rows: u8,
    anchor_pivot_px: (u16, u16),
    #[serde(alias = "static_focus_keyframe")]
    static_focus_frame: u16,
    clips: AnimationClipMap,
    #[serde(default)]
    compositing: Option<CompositingLayerSpec>,
    #[serde(default = "default_aura_tint")]
    elemental_aura_tint: [f32; 4],
    #[serde(default = "default_glitch_resistance")]
    glitch_resistance: f32,
}

#[derive(Deserialize)]
struct AtlasDescriptorLegacyV30Wire {
    sprite_sheet_path: String,
    #[serde(alias = "static_focus_keyframe")]
    static_focus_frame: u16,
    idle_frames: [u16; 2],
    strain_frames: [u16; 2],
    dormant_frames: [u16; 2],
    #[serde(alias = "boundary_celebration_frames")]
    boundary_payoff_frames: [u16; 2],
    #[serde(default = "default_aura_tint")]
    elemental_aura_tint: [f32; 4],
    #[serde(default = "default_glitch_resistance")]
    glitch_resistance: f32,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum AtlasDescriptorWire {
    V31(AtlasDescriptorV31Wire),
    V30(AtlasDescriptorLegacyV30Wire),
}

fn span_from_inclusive_pair(pair: [u16; 2], fps: u8) -> FrameSpan {
    if pair[1] < pair[0] {
        FrameSpan {
            start_frame: pair[0],
            frame_count: 0,
            fps,
        }
    } else {
        let len = pair[1]
            .saturating_sub(pair[0])
            .saturating_add(1)
            .min(u8::MAX as u16) as u8;
        FrameSpan {
            start_frame: pair[0],
            frame_count: len,
            fps,
        }
    }
}

impl<'de> Deserialize<'de> for AtlasDescriptor {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match AtlasDescriptorWire::deserialize(deserializer)? {
            AtlasDescriptorWire::V31(v31) => Ok(AtlasDescriptor {
                atlas_path: v31.atlas_path,
                cell_size_px: v31.cell_size_px,
                grid_columns: v31.grid_columns,
                grid_rows: v31.grid_rows,
                anchor_pivot_px: v31.anchor_pivot_px,
                static_focus_frame: v31.static_focus_frame,
                clips: v31.clips,
                compositing: v31.compositing,
                elemental_aura_tint: v31.elemental_aura_tint,
                glitch_resistance: v31.glitch_resistance,
            }),
            AtlasDescriptorWire::V30(v30) => {
                let clips = AnimationClipMap {
                    idle_loop: span_from_inclusive_pair(v30.idle_frames, 4),
                    strain_loop: span_from_inclusive_pair(v30.strain_frames, 6),
                    dormant_loop: span_from_inclusive_pair(v30.dormant_frames, 2),
                    boundary_payoff: span_from_inclusive_pair(v30.boundary_payoff_frames, 8),
                };
                let mut desc = AtlasDescriptor {
                    atlas_path: v30.sprite_sheet_path,
                    cell_size_px: (32, 32),
                    grid_columns: 8,
                    grid_rows: 1,
                    anchor_pivot_px: (16, 31),
                    static_focus_frame: v30.static_focus_frame,
                    clips,
                    compositing: None,
                    elemental_aura_tint: v30.elemental_aura_tint,
                    glitch_resistance: v30.glitch_resistance,
                };
                let needed_cells = (desc.max_referenced_frame() as u32).saturating_add(1);
                let rows = needed_cells.div_ceil(8).clamp(1, u8::MAX as u32) as u8;
                desc.grid_rows = rows;
                Ok(desc)
            }
        }
    }
}

fn default_aura_tint() -> [f32; 4] {
    [0.5, 0.5, 0.5, 1.0]
}

fn default_glitch_resistance() -> f32 {
    0.85
}

/// Cryptographic digest and optional pixel dimensions for a single bundled asset (`assets.lock.json`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct AssetLockEntry {
    pub sha256_hex: String,
    pub byte_len: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimensions_px: Option<(u16, u16)>,
}

/// Integrity lockfile (`assets.lock.json`) bundled inside every `.symcart` archive (ABI v3.1.0).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct AssetManifestLock {
    pub contract_version: String,
    pub total_uncompressed_bytes: u64,
    pub entries: BTreeMap<String, AssetLockEntry>,
}

/// Archive-internal backdrop and shader paths declared by an ABI v3.1.0 cartridge (`theme_assets`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct ThemeAssetManifest {
    #[serde(default)]
    pub backdrops: BTreeMap<String, String>,
    #[serde(default)]
    pub shaders: BTreeMap<String, String>,
}

/// Asset category referenced in `manifest.yaml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclaredAssetKind {
    EntityAtlas,
    EquipmentOverlay,
    Icon,
    Backdrop,
    Shader,
}

/// Single asset path declared by a `ManifestationCartridge` (`mod-05b`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredAssetRef {
    pub path: String,
    pub kind: DeclaredAssetKind,
    pub species_id: Option<String>,
}

/// Immutable entity metadata and standardized atlas contract (`species_registry` in `manifest.yaml`).
/// Contains zero evolution edges; generational adjacency lives strictly inside `egg_rosters`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Species {
    pub lore_name: String,
    pub tier: u8,
    #[serde(alias = "native_attribute")]
    pub native_posture: PostureAxis,
    #[serde(default, alias = "primary_element")]
    pub primary_domain: Option<String>,
    #[serde(default, alias = "secondary_element")]
    pub secondary_domain: Option<String>,
    #[serde(default)]
    pub base_aptitude_gain: f32,
    #[serde(default)]
    pub lifespan_override_hours: Option<u32>,
    #[serde(alias = "atlas_binding")]
    pub atlas_descriptor: AtlasDescriptor,
}

/// Resolves a cartridge domain slug (e.g. `"dom_runic_forge"` or `"elem_fire"`) to its
/// declared register `slot_index` (`0..15`), falling back to canonical `DomainId::from_key`.
#[inline]
pub fn resolve_domain_slot_index(
    domain_key: &str,
    domain_slots: &BTreeMap<String, u8>,
) -> Option<u8> {
    domain_slots
        .get(domain_key)
        .copied()
        .or_else(|| DomainId::from_key(domain_key).map(|d| d.slot_index()))
}

/// Resolves a cartridge domain slug to its canonical `DomainId` slot (`0..=15`);
/// out-of-range registers (`>= 16`) return `None`.
#[inline]
pub fn resolve_domain_id(
    domain_key: &str,
    domain_slots: &BTreeMap<String, u8>,
) -> Option<DomainId> {
    resolve_domain_slot_index(domain_key, domain_slots).and_then(DomainId::from_slot)
}

/// Strongly-typed pointer to a specific behavioral register (`mod-05b-cartridge-contract`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MetricPointer {
    Posture(PostureAxis),
    Domain(String),
    FieldMacro(String),
    Param(String),
    Strain(String),
}

impl Serialize for MetricPointer {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(1))?;
        match self {
            MetricPointer::Posture(axis) => map.serialize_entry("Posture", axis)?,
            MetricPointer::Domain(dom) => map.serialize_entry("Domain", dom)?,
            MetricPointer::FieldMacro(mac) => map.serialize_entry("FieldMacro", mac)?,
            MetricPointer::Param(param) => map.serialize_entry("Param", param)?,
            MetricPointer::Strain(strain) => map.serialize_entry("Strain", strain)?,
        }
        map.end()
    }
}

struct MetricPointerVisitor;

impl<'de> Visitor<'de> for MetricPointerVisitor {
    type Value = MetricPointer;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .write_str("a single-entry map targeting Posture, Domain, FieldMacro, Param, or Strain")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<MetricPointer, M::Error> {
        let Some(key) = map.next_key::<String>()? else {
            return Err(de::Error::custom("MetricPointer map cannot be empty"));
        };
        let ptr = match key.as_str() {
            "Posture" => MetricPointer::Posture(map.next_value::<PostureAxis>()?),
            "Domain" => MetricPointer::Domain(map.next_value::<String>()?),
            "FieldMacro" => MetricPointer::FieldMacro(map.next_value::<String>()?),
            "Param" => MetricPointer::Param(map.next_value::<String>()?),
            "Strain" => MetricPointer::Strain(map.next_value::<String>()?),
            _ => {
                return Err(de::Error::unknown_variant(
                    &key,
                    &["Posture", "Domain", "FieldMacro", "Param", "Strain"],
                ))
            }
        };
        if map.next_key::<String>()?.is_some() {
            return Err(de::Error::custom(
                "MetricPointer map must contain exactly one key",
            ));
        }
        Ok(ptr)
    }
}

impl<'de> Deserialize<'de> for MetricPointer {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(MetricPointerVisitor)
    }
}

/// Closed `[min_val, max_val]` interval check for a single behavioral dimension (`mod-05b`).
/// Eliminates dynamic string AST parsing in favor of static struct bounds evaluation.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CriterionRange {
    pub target_metric: MetricPointer,
    pub min_val: f32,
    pub max_val: f32,
}

impl CriterionRange {
    #[inline]
    pub fn matches(&self, value: f32) -> bool {
        value >= self.min_val && value <= self.max_val
    }

    /// Resolves the current value of `target_metric` using canonical `DomainId` keys.
    pub fn resolve_metric_value(
        &self,
        state: &impl CartridgeEvalState,
        field_macros: &BTreeMap<String, Vec<String>>,
    ) -> f32 {
        let empty_slots = BTreeMap::new();
        self.resolve_metric_value_with_slots(state, field_macros, &empty_slots)
    }

    /// Resolves the current value of `target_metric` using cartridge `domain_slots` mappings.
    pub fn resolve_metric_value_with_slots(
        &self,
        state: &impl CartridgeEvalState,
        field_macros: &BTreeMap<String, Vec<String>>,
        domain_slots: &BTreeMap<String, u8>,
    ) -> f32 {
        match &self.target_metric {
            MetricPointer::Posture(axis) => {
                state.posture_vector().get(axis).copied().unwrap_or(0.0) as f32
            }
            MetricPointer::Domain(dom_key) => resolve_domain_id(dom_key, domain_slots)
                .and_then(|d| state.domain_affinities().get(&d).copied())
                .unwrap_or(0.0) as f32,
            MetricPointer::FieldMacro(macro_key) => field_macros
                .get(macro_key)
                .map(|domains| {
                    domains
                        .iter()
                        .filter_map(|dk| resolve_domain_id(dk, domain_slots))
                        .map(|d| state.domain_affinities().get(&d).copied().unwrap_or(0.0) as f32)
                        .sum()
                })
                .unwrap_or(0.0),
            MetricPointer::Param(param_key) => state.param_by_key(param_key).unwrap_or(0.0) as f32,
            MetricPointer::Strain(strain_key) => match strain_key.as_str() {
                "fatigue_score" => state.fatigue_score() as f32,
                "discipline_score" => state.discipline_score() as f32,
                "care_mistakes" => state.care_mistakes() as f32,
                _ => 0.0,
            },
        }
    }

    /// Resolves a human-readable label for this metric from the active cartridge's lexicon/registers.
    pub fn target_display_label(
        &self,
        lexicon_map: &LexiconMap,
        register_allocation: &RegisterAllocation,
    ) -> String {
        match &self.target_metric {
            MetricPointer::Posture(axis) => lexicon_map
                .postures
                .get(axis)
                .map(|p| format!("Posture: {}", p.name))
                .unwrap_or_else(|| format!("Posture: {}", axis.as_str())),
            MetricPointer::Domain(dom_key) => lexicon_map
                .domains
                .get(dom_key)
                .map(|d| d.name.clone())
                .or_else(|| {
                    register_allocation
                        .active_domains
                        .iter()
                        .find(|d| d.domain_id == *dom_key)
                        .map(|d| d.display_name.clone())
                })
                .unwrap_or_else(|| dom_key.clone()),
            MetricPointer::FieldMacro(macro_key) => format!("FieldMacro: {macro_key}"),
            MetricPointer::Param(param_key) => {
                let param_id = match param_key.as_str() {
                    "param_depth" => Some(ParamId::ParamDepth),
                    "param_output" => Some(ParamId::ParamOutput),
                    "param_speed" => Some(ParamId::ParamSpeed),
                    "param_endurance" => Some(ParamId::ParamEndurance),
                    "param_recovery" => Some(ParamId::ParamRecovery),
                    _ => None,
                };
                param_id
                    .and_then(|pid| lexicon_map.capacity_params.get(&pid))
                    .map(|p| format!("{} ({})", p.name, p.short_label))
                    .or_else(|| {
                        register_allocation
                            .active_params
                            .iter()
                            .find(|p| p.param_id == *param_key)
                            .map(|p| format!("{} ({})", p.display_name, p.short_label))
                    })
                    .unwrap_or_else(|| param_key.clone())
            }
            MetricPointer::Strain(strain_key) => lexicon_map
                .strain_metrics
                .get(strain_key)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| match strain_key.as_str() {
                    "fatigue_score" => "Fatigue Score".to_string(),
                    "discipline_score" => "Discipline Score".to_string(),
                    "care_mistakes" => "Care Mistakes".to_string(),
                    _ => strain_key.clone(),
                }),
        }
    }
}

/// Hard boolean prerequisites that cannot be bypassed by soft quota (`mod-05b-cartridge-contract`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct MandatoryGates {
    #[serde(default)]
    pub required_catalyst: Option<CatalystTriggerType>,
    #[serde(default)]
    pub required_polarity: Option<BehavioralPolarity>,
    #[serde(default)]
    pub max_care_mistakes: Option<u32>,
    #[serde(default, alias = "min_aptitude")]
    pub min_aptitude_abi: Option<f32>,
    #[serde(default)]
    pub shadow_domain_requirement: Option<String>,
}

fn equipped_sanctuary_spirits<'a, S: SpiritBuffView>(
    state: &impl CartridgeEvalState,
    sanctuary_spirits: &'a [S],
) -> Vec<&'a S> {
    let equipped_ids = state.equipped_spirit_ids();
    sanctuary_spirits
        .iter()
        .filter(|spirit| {
            spirit.has_vault_signature() && equipped_ids.contains(&Some(spirit.vessel_uuid()))
        })
        .collect()
}

impl MandatoryGates {
    pub fn is_satisfied(
        &self,
        state: &impl CartridgeEvalState,
        active_catalyst: Option<&CatalystTrigger>,
    ) -> bool {
        self.is_satisfied_with_sanctuary(state, active_catalyst, &[] as &[NoSpirit])
    }

    pub fn is_satisfied_with_sanctuary(
        &self,
        state: &impl CartridgeEvalState,
        active_catalyst: Option<&CatalystTrigger>,
        sanctuary_spirits: &[impl SpiritBuffView],
    ) -> bool {
        let empty_slots = BTreeMap::new();
        self.is_satisfied_with_sanctuary_and_slots(
            state,
            active_catalyst,
            sanctuary_spirits,
            &empty_slots,
        )
    }

    pub fn is_satisfied_with_sanctuary_and_slots(
        &self,
        state: &impl CartridgeEvalState,
        active_catalyst: Option<&CatalystTrigger>,
        sanctuary_spirits: &[impl SpiritBuffView],
        domain_slots: &BTreeMap<String, u8>,
    ) -> bool {
        self.evaluate_internal(
            state,
            active_catalyst,
            sanctuary_spirits,
            domain_slots,
            false,
        )
        .0
    }

    /// Evaluates mandatory gates returning `(passed, failure_reasons)` for UI/X-ray reporting.
    pub fn evaluate_detailed_with_sanctuary_and_slots(
        &self,
        state: &impl CartridgeEvalState,
        active_catalyst: Option<&CatalystTrigger>,
        sanctuary_spirits: &[impl SpiritBuffView],
        domain_slots: &BTreeMap<String, u8>,
    ) -> (bool, Vec<String>) {
        self.evaluate_internal(
            state,
            active_catalyst,
            sanctuary_spirits,
            domain_slots,
            true,
        )
    }

    fn evaluate_internal(
        &self,
        state: &impl CartridgeEvalState,
        active_catalyst: Option<&CatalystTrigger>,
        sanctuary_spirits: &[impl SpiritBuffView],
        domain_slots: &BTreeMap<String, u8>,
        collect_reasons: bool,
    ) -> (bool, Vec<String>) {
        let equipped = equipped_sanctuary_spirits(state, sanctuary_spirits);
        let mut passed = true;
        let mut reasons = Vec::new();

        if let Some(req_cat) = self.required_catalyst {
            let effective_req = if req_cat == CatalystTriggerType::Anomaly_Resonance_Open {
                CatalystTriggerType::Anomaly_Resonance_Resolved
            } else {
                req_cat
            };
            let ok = matches!(
                active_catalyst,
                Some(cat) if cat.trigger_type.is_evolution_catalyst() && cat.trigger_type == effective_req
            );
            if !ok {
                if !collect_reasons {
                    return (false, reasons);
                }
                passed = false;
                reasons.push(format!("Requires catalyst {:?}", effective_req));
            }
        }

        if let Some(req_pol) = self.required_polarity {
            let cat_matches_pol = active_catalyst
                .and_then(|c| c.polarity_axis)
                .map(|p| p == req_pol)
                .unwrap_or(false);
            let is_corruption_gate =
                self.required_catalyst == Some(CatalystTriggerType::Corrupted_Evolution);
            let bit_awakened = !is_corruption_gate && state.has_awakened_virtue(req_pol);
            let sanctuary_matches_pol = !is_corruption_gate
                && equipped
                    .iter()
                    .any(|s| s.awakened_polarity() == Some(req_pol));
            if !cat_matches_pol && !bit_awakened && !sanctuary_matches_pol {
                if !collect_reasons {
                    return (false, reasons);
                }
                passed = false;
                reasons.push(format!(
                    "Requires polarity {:?} (awakened virtue or active catalyst)",
                    req_pol
                ));
            }
        }

        if let Some(ref shadow_dom_key) = self.shadow_domain_requirement {
            let expected_slot = resolve_domain_slot_index(shadow_dom_key, domain_slots);
            let dom_affinity = expected_slot
                .and_then(DomainId::from_slot)
                .and_then(|d| state.domain_affinities().get(&d).copied())
                .unwrap_or(0.0);
            let cat_matches_dom = match (active_catalyst.and_then(|c| c.domain_slot), expected_slot)
            {
                (Some(cat_slot), Some(exp_slot)) => cat_slot == exp_slot,
                _ => false,
            };
            let sanctuary_matches_dom = expected_slot
                .map(|exp_slot| {
                    equipped
                        .iter()
                        .any(|s| s.mastered_domain_slot() == exp_slot)
                })
                .unwrap_or(false);
            if dom_affinity <= 0.0 && !cat_matches_dom && !sanctuary_matches_dom {
                if !collect_reasons {
                    return (false, reasons);
                }
                passed = false;
                reasons.push(format!(
                    "Requires affinity or synthesis catalyst in '{}'",
                    shadow_dom_key
                ));
            }
        }

        if let Some(max_cm) = self.max_care_mistakes {
            if state.care_mistakes() > max_cm {
                if !collect_reasons {
                    return (false, reasons);
                }
                passed = false;
                reasons.push(format!(
                    "Care mistakes ({}) exceed max ({max_cm})",
                    state.care_mistakes()
                ));
            }
        }

        if let Some(min_abi) = self.min_aptitude_abi {
            if (state.aptitude_ceiling() as f32) < min_abi {
                if !collect_reasons {
                    return (false, reasons);
                }
                passed = false;
                reasons.push(format!(
                    "Aptitude ABI ({:.1}) below minimum ({min_abi:.1})",
                    state.aptitude_ceiling()
                ));
            }
        }

        (passed, reasons)
    }
}

/// Soft pool where M-of-N (`min_quota_required` out of `criteria_pool.len()`) conditions must pass (`mod-05b`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct QuotaBucket {
    /// Must be `<= criteria_pool.len()`.
    #[serde(default)]
    pub min_quota_required: u8,
    #[serde(default)]
    pub criteria_pool: Vec<CriterionRange>,
}

impl QuotaBucket {
    /// Evaluates every `CriterionRange` in `criteria_pool`, returning `(satisfied_count, total_count)`.
    pub fn evaluate_counts(
        &self,
        state: &impl CartridgeEvalState,
        field_macros: &BTreeMap<String, Vec<String>>,
    ) -> (u8, u8) {
        let empty_slots = BTreeMap::new();
        self.evaluate_counts_with_slots(state, field_macros, &empty_slots)
    }

    /// Evaluates every `CriterionRange` using explicit cartridge `domain_slots` mappings.
    pub fn evaluate_counts_with_slots(
        &self,
        state: &impl CartridgeEvalState,
        field_macros: &BTreeMap<String, Vec<String>>,
        domain_slots: &BTreeMap<String, u8>,
    ) -> (u8, u8) {
        let mut satisfied: u8 = 0;
        let total = self.criteria_pool.len() as u8;
        for range in &self.criteria_pool {
            let val = range.resolve_metric_value_with_slots(state, field_macros, domain_slots);
            if range.matches(val) {
                satisfied = satisfied.saturating_add(1);
            }
        }
        (satisfied, total)
    }

    /// Evaluates every `CriterionRange`, returning `(satisfied_count, total_count, per_criterion_results)`.
    pub fn evaluate_detailed_with_slots(
        &self,
        state: &impl CartridgeEvalState,
        field_macros: &BTreeMap<String, Vec<String>>,
        domain_slots: &BTreeMap<String, u8>,
        lexicon_map: &LexiconMap,
        register_allocation: &RegisterAllocation,
    ) -> (u8, u8, Vec<CriterionCheckResult>) {
        let mut satisfied: u8 = 0;
        let total = self.criteria_pool.len() as u8;
        let mut details = Vec::with_capacity(self.criteria_pool.len());
        for range in &self.criteria_pool {
            let current_value =
                range.resolve_metric_value_with_slots(state, field_macros, domain_slots);
            let passed = range.matches(current_value);
            if passed {
                satisfied = satisfied.saturating_add(1);
            }
            details.push(CriterionCheckResult {
                target_label: range.target_display_label(lexicon_map, register_allocation),
                current_value,
                min_val: range.min_val,
                max_val: range.max_val,
                passed,
            });
        }
        (satisfied, total, details)
    }
}

/// Result of evaluating a `MandatoryGates` + `QuotaBucket` pair against an `EntityStateSnapshot`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct CriteriaEvaluation {
    pub mandatory_passed: bool,
    pub quota_satisfied: u8,
    pub quota_total: u8,
    pub min_quota_required: u8,
    pub quota_passed: bool,
    pub quota_completion_ratio: f32,
}

impl CriteriaEvaluation {
    #[inline]
    pub fn passed(&self) -> bool {
        self.mandatory_passed && self.quota_passed
    }
}

/// Evaluates `MandatoryGates` and `QuotaBucket` deterministically without AST parsing.
pub fn evaluate_gates_and_quota(
    mandatory_gates: &MandatoryGates,
    quota_bucket: &QuotaBucket,
    state: &impl CartridgeEvalState,
    field_macros: &BTreeMap<String, Vec<String>>,
    active_catalyst: Option<&CatalystTrigger>,
) -> CriteriaEvaluation {
    evaluate_gates_and_quota_with_sanctuary(
        mandatory_gates,
        quota_bucket,
        state,
        field_macros,
        active_catalyst,
        &[] as &[NoSpirit],
    )
}

/// Evaluates `MandatoryGates` and `QuotaBucket` using cartridge `domain_slots` mappings.
pub fn evaluate_gates_and_quota_with_slots(
    mandatory_gates: &MandatoryGates,
    quota_bucket: &QuotaBucket,
    state: &impl CartridgeEvalState,
    field_macros: &BTreeMap<String, Vec<String>>,
    active_catalyst: Option<&CatalystTrigger>,
    domain_slots: &BTreeMap<String, u8>,
) -> CriteriaEvaluation {
    evaluate_gates_and_quota_with_sanctuary_and_slots(
        mandatory_gates,
        quota_bucket,
        state,
        field_macros,
        active_catalyst,
        &[] as &[NoSpirit],
        domain_slots,
    )
}

pub fn evaluate_gates_and_quota_with_sanctuary(
    mandatory_gates: &MandatoryGates,
    quota_bucket: &QuotaBucket,
    state: &impl CartridgeEvalState,
    field_macros: &BTreeMap<String, Vec<String>>,
    active_catalyst: Option<&CatalystTrigger>,
    sanctuary_spirits: &[impl SpiritBuffView],
) -> CriteriaEvaluation {
    let empty_slots = BTreeMap::new();
    evaluate_gates_and_quota_with_sanctuary_and_slots(
        mandatory_gates,
        quota_bucket,
        state,
        field_macros,
        active_catalyst,
        sanctuary_spirits,
        &empty_slots,
    )
}

pub fn evaluate_gates_and_quota_with_sanctuary_and_slots(
    mandatory_gates: &MandatoryGates,
    quota_bucket: &QuotaBucket,
    state: &impl CartridgeEvalState,
    field_macros: &BTreeMap<String, Vec<String>>,
    active_catalyst: Option<&CatalystTrigger>,
    sanctuary_spirits: &[impl SpiritBuffView],
    domain_slots: &BTreeMap<String, u8>,
) -> CriteriaEvaluation {
    let mandatory_passed = mandatory_gates.is_satisfied_with_sanctuary_and_slots(
        state,
        active_catalyst,
        sanctuary_spirits,
        domain_slots,
    );
    let (quota_satisfied, quota_total) =
        quota_bucket.evaluate_counts_with_slots(state, field_macros, domain_slots);
    let min_quota_required = quota_bucket.min_quota_required;
    let quota_passed = quota_satisfied >= min_quota_required;
    let quota_completion_ratio = if quota_total == 0 {
        1.0
    } else {
        (quota_satisfied as f32) / (quota_total as f32)
    };

    CriteriaEvaluation {
        mandatory_passed,
        quota_satisfied,
        quota_total,
        min_quota_required,
        quota_passed,
        quota_completion_ratio,
    }
}

/// Transition category in a DiM Card `EggRoster` flat cyclic edge table (`mod-05b-cartridge-contract`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EdgeType {
    /// Normal forward progression (Tiers 0 -> 3) evaluated at stage lifespan expiry.
    Standard,
    /// Forward progression into Tiers 4, 5, or 6 requiring an active `CatalystTrigger`.
    #[serde(alias = "Catalyst_Ascension")]
    CatalystAscension,
    /// Volatile mutation triggered by `Corrupted_Evolution` or extreme strain.
    #[serde(alias = "Dark_Corruption")]
    DarkCorruption,
    /// Tier 3->4 or Tier 4->5 DNA fusion triggered by `Shadow_Synthesis`.
    #[serde(alias = "Parallel_Jogress")]
    ParallelJogress,
    /// Tier 5->6 Apex synthesis (e.g., `stage_5_a` or `stage_5_b` -> `stage_6_apex`).
    #[serde(alias = "Ultra_Jogress")]
    UltraJogress,
    /// Controlled backward De-Digivolution converting a percentage of current stats into permanent `aptitude_ceiling` (ABI).
    #[serde(alias = "Degenerate_Revert")]
    DegenerateRevert,
}

/// Directed cyclic transition edge inside an `EggRoster` (`mod-05b-cartridge-contract`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct EvolutionEdgeV3 {
    #[serde(default)]
    pub edge_id: String,
    pub from_species_id: String,
    pub to_species_id: String,
    pub edge_type: EdgeType,
    #[serde(default)]
    pub is_fallback: bool,
    #[serde(default)]
    pub mandatory_gates: MandatoryGates,
    #[serde(default)]
    pub quota_bucket: QuotaBucket,
}

/// Type alias preserving compatibility with callers referencing `RosterEdge`.
pub type RosterEdge = EvolutionEdgeV3;

/// Generational seed unlock condition (`unlock_inheritance_rule` in `egg_rosters`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct UnlockInheritanceRule {
    #[serde(default)]
    pub min_field_macro_affinities: BTreeMap<String, f32>,
    #[serde(default)]
    pub required_dominant_domains: Vec<String>,
    #[serde(default)]
    pub required_awakened_polarities: Vec<BehavioralPolarity>,
    #[serde(default)]
    pub min_generation: u32,
    #[serde(default)]
    pub description: String,
}

impl UnlockInheritanceRule {
    /// Checks whether an `EntityStateSnapshot` (at rebirth) unlocks this `EggRoster` using canonical `DomainId` keys.
    pub fn is_unlocked(
        &self,
        state: &impl CartridgeEvalState,
        field_macros: &BTreeMap<String, Vec<String>>,
    ) -> bool {
        let empty_slots = BTreeMap::new();
        self.is_unlocked_with_slots(state, field_macros, &empty_slots)
    }

    /// Checks whether an `EntityStateSnapshot` (at rebirth) unlocks this `EggRoster` using cartridge `domain_slots`.
    pub fn is_unlocked_with_slots(
        &self,
        state: &impl CartridgeEvalState,
        field_macros: &BTreeMap<String, Vec<String>>,
        domain_slots: &BTreeMap<String, u8>,
    ) -> bool {
        if state.generation() < self.min_generation {
            return false;
        }
        if self.min_field_macro_affinities.is_empty()
            && self.required_dominant_domains.is_empty()
            && self.required_awakened_polarities.is_empty()
        {
            return true;
        }

        let macro_match = !self.min_field_macro_affinities.is_empty()
            && self
                .min_field_macro_affinities
                .iter()
                .any(|(m_key, min_val)| {
                    let sum: f32 = field_macros
                        .get(m_key)
                        .map(|doms| {
                            doms.iter()
                                .filter_map(|dk| resolve_domain_id(dk, domain_slots))
                                .map(|d| {
                                    state.domain_affinities().get(&d).copied().unwrap_or(0.0) as f32
                                })
                                .sum()
                        })
                        .unwrap_or(0.0);
                    sum >= *min_val
                });

        let top_dom = state.top_domain();
        let dom_match = self
            .required_dominant_domains
            .iter()
            .filter_map(|dk| resolve_domain_id(dk, domain_slots))
            .any(|d| Some(d) == top_dom);
        let polarity_match = self
            .required_awakened_polarities
            .iter()
            .any(|pol| state.has_awakened_virtue(*pol));

        macro_match || dom_match || polarity_match
    }
}

/// Self-contained generational roster (`egg_rosters` in `manifest.yaml`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct EggRoster {
    pub roster_id: String,
    pub display_name: String,
    pub description: String,
    pub root_species_id: String,
    pub unlock_inheritance_rule: UnlockInheritanceRule,
    pub active_slots: Vec<String>,
    #[serde(alias = "flat_edges")]
    pub edges: Vec<EvolutionEdgeV3>,
}

/// Combinatorial somatic grammar template keyed by `MandatoryGates` + `QuotaBucket` (`condition_grammars`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ConditionGrammar {
    pub grammar_id: String,
    #[serde(default)]
    pub mandatory_gates: MandatoryGates,
    pub quota_bucket: QuotaBucket,
    pub templates: Vec<String>,
}

/// Tone, philosophical stance, and prompt constraints for the 3-Turn Socratic Protocol (`archetypal_lenses`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ArchetypalLens {
    pub persona_title: String,
    pub philosophical_stance: String,
    pub max_words_per_turn: u32,
    #[serde(default)]
    pub turn_1_ambiguity_prompt: String,
    #[serde(default)]
    pub turn_2_excavation_prompt: String,
    #[serde(default)]
    pub oracle_epitaph_constraint: String,
}

/// Type alias matching `SystemPromptConstraint` in `ARCHITECTURE.md` and `mod-03-morphology-communion`.
pub type SystemPromptConstraint = ArchetypalLens;

/// Consolidated graph node view retained for `MorphologyFsmTrait` compatibility.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct GraphNodeDefinition {
    pub node_id: String,
    pub tier: u8,
    pub stage_lifespan_hours: u32,
    pub progression_mode: ProgressionMode,
    pub fallback_node_id: String,
    pub outbound_edges: Vec<EvolutionEdgeV3>,
}

/// Per-criterion `[min_val, max_val]` evaluation breakdown for UI X-ray reporting (`mod-03` / `symbiote_workbench`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CriterionCheckResult {
    pub target_label: String,
    pub current_value: f32,
    pub min_val: f32,
    pub max_val: f32,
    pub passed: bool,
}

/// Complete explainability report for one outbound `EvolutionEdgeV3` (`mod-03` / `symbiote_workbench`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct EdgeEvaluationReport {
    pub edge_id: String,
    pub target_species_id: String,
    pub edge_type: EdgeType,
    pub mandatory_gates_passed: bool,
    pub mandatory_failure_reasons: Vec<String>,
    pub quota_met_count: u8,
    pub quota_required_count: u8,
    pub criterion_results: Vec<CriterionCheckResult>,
    pub computed_edge_score: f32,
    pub is_currently_eligible: bool,
}

/// Detailed deterministic score and ABI breakdown for a candidate `EvolutionEdgeV3`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct EdgeEvaluationResult {
    pub edge_id: String,
    pub from_species_id: String,
    pub to_species_id: String,
    pub edge_type: EdgeType,
    pub is_fallback: bool,
    pub mandatory_passed: bool,
    pub quota_satisfied: u8,
    pub quota_total: u8,
    pub min_quota_required: u8,
    pub quota_completion_ratio: f32,
    pub posture_cosine_similarity: f32,
    pub target_element_resonance: f32,
    pub novelty_bonus: f32,
    pub total_edge_score: f32,
    pub abi_gain_on_transition: f32,
    pub updated_aptitude_ceiling: f32,
}

/// Formal ABI v3.0.0 contract errors emitted during `CartridgeLoader::register` & `validate_referential_integrity` (`mod-05b`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum CartridgeContractError {
    /// `contract_version` does not satisfy `^3.0.0`.
    InvalidContractVersion(String),
    /// `active_domains` or `active_params` is empty or exceeds `MAX_DOMAIN_SLOTS` (16) / `MAX_PARAM_SLOTS` (8).
    RegisterCapacityExceeded {
        register_kind: String,
        requested: usize,
        max_allowed: usize,
    },
    /// Duplicate or out-of-range slot index in `register_allocation`.
    InvalidRegisterSlotIndex {
        register_kind: String,
        identifier: String,
        slot_index: u8,
    },
    /// One or more of the 9 `CanonicalActivityCategory` variants has no `SensoryRouteRule`.
    OrphanedSensoryCategory(CanonicalActivityCategory),
    /// A routing rule, field macro, or `CriterionRange` references an undeclared domain, macro, param, or strain key.
    UndeclaredRegisterReference { context: String, reference: String },
    /// A roster or edge references a species ID missing from `species_registry` or `active_slots`.
    UnknownSpeciesReference { context: String, species_id: String },
    /// A species has an empty `sprite_sheet_path` or fails the 0-FPS `static_focus_frame` separation contract.
    InvalidAtlasContract { species_id: String, reason: String },
    /// `min_quota_required > criteria_pool.len()`.
    InvalidQuotaThreshold {
        context: String,
        min_quota_required: u8,
        pool_size: usize,
    },
    /// `lexicon_map.polarities` is missing or has an empty entry for a canonical `BehavioralPolarity`.
    MissingPolarityLexicon(BehavioralPolarity),
}

/// Resolved runtime domain/param targets for a [`CanonicalActivityCategory`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResolvedSensoryRoute {
    pub primary_domain: DomainId,
    pub secondary_domain: Option<DomainId>,
    pub domain_weight_split: (f32, f32),
    pub primary_param: Option<ParamId>,
    pub min_convergence_eta: Option<f32>,
    pub invert_over_threshold: bool,
}

/// Compiled fixed-register lookup table produced at boot by `CartridgeLoader::register` (`mod-05b`).
#[derive(Clone, Debug, PartialEq)]
pub struct CompiledCartridgeBinding {
    pub domain_slot_map: BTreeMap<String, u8>,
    pub param_slot_map: BTreeMap<String, u8>,
    pub sensory_routing_table: BTreeMap<CanonicalActivityCategory, SensoryRouteRule>,
    pub capabilities: EngineCapabilities,
}

impl CompiledCartridgeBinding {
    /// Returns all allocated [`DomainId`] slots (`0..=15`) declared by this cartridge in ascending slot order.
    pub fn allocated_domain_ids(&self) -> Vec<DomainId> {
        let mut slots: Vec<u8> = self.domain_slot_map.values().copied().collect();
        slots.sort_unstable();
        slots.dedup();
        slots.into_iter().filter_map(DomainId::from_slot).collect()
    }

    /// Resolves a [`CanonicalActivityCategory`] through `sensory_routing_table` into typed runtime slots.
    pub fn resolve_route(
        &self,
        category: CanonicalActivityCategory,
    ) -> Option<ResolvedSensoryRoute> {
        let rule = self.sensory_routing_table.get(&category)?;
        let primary_domain = resolve_domain_id(&rule.primary_domain, &self.domain_slot_map)?;
        let secondary_domain = rule
            .secondary_domain
            .as_deref()
            .and_then(|key| resolve_domain_id(key, &self.domain_slot_map));
        let (w0, w1) = rule.domain_weight_split;
        let w_sum = (w0.max(0.0) + w1.max(0.0)).max(1e-6);
        let split = (w0.max(0.0) / w_sum, w1.max(0.0) / w_sum);
        let primary_param = ParamId::from_key(&rule.primary_param);
        Some(ResolvedSensoryRoute {
            primary_domain,
            secondary_domain,
            domain_weight_split: split,
            primary_param,
            min_convergence_eta: rule.min_convergence_eta,
            invert_over_threshold: rule.invert_over_threshold,
        })
    }
}

/// Declarative ABI v3.1.0 Manifestation Cartridge bundle (`manifest.yaml` / `.symcart`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ManifestationCartridge {
    pub header: CartridgeHeader,
    pub lexicon_map: LexiconMap,
    pub tier_definitions: Vec<TierDefinition>,
    pub species_registry: BTreeMap<String, Species>,
    pub egg_rosters: BTreeMap<String, EggRoster>,
    pub condition_grammars: Vec<ConditionGrammar>,
    pub archetypal_lenses: BTreeMap<String, ArchetypalLens>,
    #[serde(default)]
    pub theme_assets: ThemeAssetManifest,
}

impl ManifestationCartridge {
    /// Returns the cartridge identifier from `header.cartridge_id`.
    #[inline]
    pub fn cartridge_id(&self) -> &str {
        &self.header.cartridge_id
    }

    /// Returns all asset paths declared across species atlases, equipment overlays, icons, backdrops, and shaders.
    pub fn declared_assets(&self) -> Vec<DeclaredAssetRef> {
        let mut refs = Vec::new();
        let mut seen = BTreeSet::new();
        let mut push = |path: &str, kind: DeclaredAssetKind, species_id: Option<&str>| {
            let trimmed = path.trim();
            if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
                refs.push(DeclaredAssetRef {
                    path: trimmed.to_string(),
                    kind,
                    species_id: species_id.map(str::to_string),
                });
            }
        };

        for (species_id, species) in &self.species_registry {
            push(
                &species.atlas_descriptor.atlas_path,
                DeclaredAssetKind::EntityAtlas,
                Some(species_id),
            );
            if let Some(ref comp) = species.atlas_descriptor.compositing {
                if let Some(ref overlays) = comp.equipment_overlay_paths {
                    for overlay_path in overlays {
                        push(
                            overlay_path,
                            DeclaredAssetKind::EquipmentOverlay,
                            Some(species_id),
                        );
                    }
                }
            }
        }

        for dom in &self.header.register_allocation.active_domains {
            if let Some(ref icon) = dom.icon {
                push(icon, DeclaredAssetKind::Icon, None);
            }
        }
        for dom in self.lexicon_map.domains.values() {
            if let Some(ref icon) = dom.icon {
                push(icon, DeclaredAssetKind::Icon, None);
            }
        }
        for posture in self.lexicon_map.postures.values() {
            if let Some(ref icon) = posture.icon {
                push(icon, DeclaredAssetKind::Icon, None);
            }
        }
        for strain in self.lexicon_map.strain_metrics.values() {
            push(&strain.icon, DeclaredAssetKind::Icon, None);
        }
        for polarity in self.lexicon_map.polarities.values() {
            if let Some(ref icon) = polarity.icon {
                push(icon, DeclaredAssetKind::Icon, None);
            }
        }
        for catalyst in self.lexicon_map.catalysts.values() {
            push(&catalyst.ceremony_shader, DeclaredAssetKind::Shader, None);
        }
        for backdrop in self.theme_assets.backdrops.values() {
            push(backdrop, DeclaredAssetKind::Backdrop, None);
        }
        for shader in self.theme_assets.shaders.values() {
            push(shader, DeclaredAssetKind::Shader, None);
        }

        refs
    }

    /// Returns the active field macro definitions from `header.register_allocation.field_macros`.
    #[inline]
    pub fn field_macros(&self) -> &BTreeMap<String, Vec<String>> {
        &self.header.register_allocation.field_macros
    }

    /// Builds a lookup table mapping each declared cartridge `domain_id` slug to its `slot_index`.
    pub fn domain_slot_map(&self) -> BTreeMap<String, u8> {
        let mut map = BTreeMap::new();
        for def in &self.header.register_allocation.active_domains {
            map.insert(def.domain_id.clone(), def.slot_index);
        }
        map
    }

    /// Resolves the localized lore display name for a canonical `DomainId` slot via `active_domains` and `lexicon_map.domains`.
    pub fn domain_lore_name(&self, domain_id: DomainId) -> String {
        let target_slot = domain_id.slot_index();
        if let Some(slot_def) = self
            .header
            .register_allocation
            .active_domains
            .iter()
            .find(|d| d.slot_index == target_slot || d.domain_id == domain_id.as_str())
        {
            if let Some(lex) = self.lexicon_map.domains.get(&slot_def.domain_id) {
                return lex.name.clone();
            }
            if !slot_def.display_name.trim().is_empty() {
                return slot_def.display_name.clone();
            }
        }
        if let Some(lex) = self.lexicon_map.domains.get(domain_id.as_str()) {
            return lex.name.clone();
        }
        domain_id.as_str().to_string()
    }

    /// Returns the localized `PolarityLexicon` for a given `BehavioralPolarity` axis.
    #[inline]
    pub fn polarity_lexicon(&self, polarity: BehavioralPolarity) -> Option<&PolarityLexicon> {
        self.lexicon_map.polarities.get(&polarity)
    }

    /// Resolves the `TierDefinition` for a given numeric tier (`0..=6`).
    pub fn tier_definition(&self, tier: u8) -> Option<&TierDefinition> {
        self.tier_definitions.iter().find(|t| t.tier == tier)
    }

    /// Resolves the active `EggRoster` ID (either `preferred_roster_id` if valid, or `"dim_01_composite_origin"`, or the first roster).
    pub fn resolve_roster_id<'a>(&'a self, preferred_roster_id: &'a str) -> Option<&'a str> {
        if self.egg_rosters.contains_key(preferred_roster_id) {
            Some(preferred_roster_id)
        } else if self.egg_rosters.contains_key("dim_01_composite_origin") {
            Some("dim_01_composite_origin")
        } else {
            self.egg_rosters.keys().next().map(|k| k.as_str())
        }
    }

    /// Resolves the effective stage lifespan in hours for a `species_id`.
    pub fn node_lifespan_hours(&self, species_id: &str) -> Option<u32> {
        let species = self.species_registry.get(species_id)?;
        if let Some(override_hours) = species.lifespan_override_hours {
            return Some(override_hours);
        }
        self.tier_definition(species.tier)
            .map(|t| t.default_lifespan_hours)
    }

    /// Synthesizes `Vec<GraphNodeDefinition>` for the default roster (`MorphologyFsmTrait` compatibility).
    pub fn build_morphology_dag(&self) -> Vec<GraphNodeDefinition> {
        let default_roster = self
            .egg_rosters
            .get("dim_01_composite_origin")
            .or_else(|| self.egg_rosters.values().next());
        let Some(roster) = default_roster else {
            return Vec::new();
        };

        let mut nodes = Vec::with_capacity(roster.active_slots.len());
        for species_id in &roster.active_slots {
            let Some(species) = self.species_registry.get(species_id) else {
                continue;
            };
            let tier_def = self.tier_definition(species.tier);
            let default_lifespan = tier_def.map(|t| t.default_lifespan_hours).unwrap_or(24);
            let progression_mode = tier_def
                .map(|t| t.progression_mode)
                .unwrap_or(ProgressionMode::KineticRoutine);
            let stage_lifespan_hours = species.lifespan_override_hours.unwrap_or(default_lifespan);

            let outbound_edges: Vec<EvolutionEdgeV3> = roster
                .edges
                .iter()
                .filter(|e| &e.from_species_id == species_id)
                .cloned()
                .collect();

            let fallback_node_id = outbound_edges
                .iter()
                .find(|e| e.is_fallback)
                .map(|e| e.to_species_id.clone())
                .unwrap_or_else(|| species_id.clone());

            nodes.push(GraphNodeDefinition {
                node_id: species_id.clone(),
                tier: species.tier,
                stage_lifespan_hours,
                progression_mode,
                fallback_node_id,
                outbound_edges,
            });
        }
        nodes
    }

    /// Returns partial progress (`EdgeEvaluationResult`) for all outbound edges of `state.current_node_id()`
    /// in `roster_id` so the UI/Digidex can display `k/N Conditions Met` without revealing hidden math.
    pub fn inspect_roster_edge_quotas(
        &self,
        state: &impl CartridgeEvalState,
        roster_id: &str,
        active_catalyst: Option<&CatalystTrigger>,
        seen_species_ids: &BTreeSet<String>,
    ) -> Vec<EdgeEvaluationResult> {
        let Some(resolved_id) = self.resolve_roster_id(roster_id) else {
            return Vec::new();
        };
        let Some(roster) = self.egg_rosters.get(resolved_id) else {
            return Vec::new();
        };
        let Some(from_species) = self.species_registry.get(state.current_node_id()) else {
            return Vec::new();
        };
        let from_tier_def = self.tier_definition(from_species.tier);
        let domain_slots = self.domain_slot_map();

        let evolution_catalyst = active_catalyst.filter(|c| c.trigger_type.is_evolution_catalyst());

        roster
            .edges
            .iter()
            .filter(|e| e.from_species_id == state.current_node_id())
            .filter_map(|edge| {
                let target_species = self.species_registry.get(&edge.to_species_id)?;
                Some(score_single_edge_with_sanctuary(
                    edge,
                    from_species,
                    from_tier_def,
                    target_species,
                    state,
                    self.field_macros(),
                    &domain_slots,
                    &self.header.tie_breaker_weights,
                    evolution_catalyst,
                    seen_species_ids,
                    &[] as &[NoSpirit],
                ))
            })
            .collect()
    }

    /// Pure read-only X-ray of outbound edges from `state.current_node_id()` (plus unlocked
    /// `PrimeAnchor` warp targets) in `roster_id`, sorted descending by `computed_edge_score`.
    pub fn inspect_candidate_edge_reports_with_sanctuary(
        &self,
        state: &impl CartridgeEvalState,
        roster_id: &str,
        active_catalyst: Option<&CatalystTrigger>,
        discovered_nodes: &BTreeSet<String>,
        timer_expired: Option<bool>,
        sanctuary_spirits: &[impl SpiritBuffView],
    ) -> Vec<EdgeEvaluationReport> {
        let Some(resolved_id) = self.resolve_roster_id(roster_id) else {
            return Vec::new();
        };
        let Some(roster) = self.egg_rosters.get(resolved_id) else {
            return Vec::new();
        };
        let Some(from_species) = self.species_registry.get(state.current_node_id()) else {
            return Vec::new();
        };

        let capabilities = &self.header.engine_capabilities;
        let from_tier_def = self.tier_definition(from_species.tier);
        let allows_jogress = from_tier_def.map(|t| t.allows_jogress).unwrap_or(false);
        let has_equipped_sanctuary =
            !equipped_sanctuary_spirits(state, sanctuary_spirits).is_empty();
        let domain_slots = self.domain_slot_map();

        let evolution_catalyst = active_catalyst.filter(|c| c.trigger_type.is_evolution_catalyst());

        let mut reports = Vec::new();
        for edge in &roster.edges {
            if !roster.active_slots.contains(&edge.to_species_id) {
                continue;
            }
            let Some(target_species) = self.species_registry.get(&edge.to_species_id) else {
                continue;
            };
            let is_warp_ascension =
                is_edge_warp_ascension(state, edge, target_species, evolution_catalyst);
            if edge.from_species_id != state.current_node_id() && !is_warp_ascension {
                continue;
            }

            let target_tier_def = self.tier_definition(target_species.tier);
            let (runtime_ok, mut runtime_reasons) = check_edge_runtime_applicability(
                edge,
                target_species,
                target_tier_def,
                capabilities,
                self,
                evolution_catalyst,
                allows_jogress,
                has_equipped_sanctuary,
                is_warp_ascension,
                timer_expired,
                true,
            );
            let (gates_passed, mut failure_reasons) = edge
                .mandatory_gates
                .evaluate_detailed_with_sanctuary_and_slots(
                    state,
                    evolution_catalyst,
                    sanctuary_spirits,
                    &domain_slots,
                );
            if matches!(active_catalyst, Some(c) if !c.trigger_type.is_evolution_catalyst()) {
                failure_reasons.push(
                    "Anomaly_Resonance_Open is a reflection window opener; complete AnomalyResonance Communion to emit Anomaly_Resonance_Resolved".to_string(),
                );
            }
            failure_reasons.append(&mut runtime_reasons);

            let (quota_met_count, _, criterion_results) =
                edge.quota_bucket.evaluate_detailed_with_slots(
                    state,
                    self.field_macros(),
                    &domain_slots,
                    &self.lexicon_map,
                    &self.header.register_allocation,
                );
            let scored = score_single_edge_with_sanctuary(
                edge,
                from_species,
                from_tier_def,
                target_species,
                state,
                self.field_macros(),
                &domain_slots,
                &self.header.tie_breaker_weights,
                evolution_catalyst,
                discovered_nodes,
                sanctuary_spirits,
            );

            let mandatory_gates_passed = gates_passed && runtime_ok;
            let quota_required_count = edge.quota_bucket.min_quota_required;
            let is_currently_eligible =
                mandatory_gates_passed && quota_met_count >= quota_required_count;

            reports.push(EdgeEvaluationReport {
                edge_id: edge.edge_id.clone(),
                target_species_id: edge.to_species_id.clone(),
                edge_type: edge.edge_type,
                mandatory_gates_passed,
                mandatory_failure_reasons: failure_reasons,
                quota_met_count,
                quota_required_count,
                criterion_results,
                computed_edge_score: scored.total_edge_score,
                is_currently_eligible,
            });
        }

        reports.sort_by(|a, b| {
            let diff = b.computed_edge_score - a.computed_edge_score;
            if diff.abs() > 1e-6 {
                diff.partial_cmp(&0.0).unwrap_or(Ordering::Equal)
            } else {
                a.edge_id.cmp(&b.edge_id)
            }
        });
        reports
    }
}

/// `#![no_std]` boot-time Cartridge Contract validator and static register binder (`mod-05b-cartridge-contract`).
pub struct CartridgeLoader;

/// Type alias for callers referencing `CartridgeValidator`.
pub type CartridgeValidator = CartridgeLoader;

impl CartridgeLoader {
    /// Executes the 4-step Boot Handshake (`mod-05b-cartridge-contract` Section 4):
    /// 1. Manifest Parse & ABI Version Check (`^3.0.0`)
    /// 2. Static Register Binding (`MAX_DOMAIN_SLOTS = 16`, `MAX_PARAM_SLOTS = 8`)
    /// 3. Referential Integrity Pass (Sensory Routing, Species Registry, Egg Rosters, Quota Buckets, Condition Grammars)
    /// 4. Engine Configuration Injection (`CompiledCartridgeBinding`)
    pub fn register(
        cartridge: &ManifestationCartridge,
    ) -> Result<CompiledCartridgeBinding, CartridgeContractError> {
        Self::validate_referential_integrity(cartridge)
    }

    /// Validates all ABI v3.0.0 invariants and returns the compiled `O(1)` register binding table.
    pub fn validate_referential_integrity(
        cartridge: &ManifestationCartridge,
    ) -> Result<CompiledCartridgeBinding, CartridgeContractError> {
        let header = &cartridge.header;

        // Step 1: ABI Version Check (^3.0.0)
        let ver = header.contract_version.trim().trim_start_matches('^');
        if !ver.starts_with("3.") {
            return Err(CartridgeContractError::InvalidContractVersion(
                header.contract_version.clone(),
            ));
        }

        // Step 2: Static Register Binding
        let dom_defs = &header.register_allocation.active_domains;
        if dom_defs.is_empty() || dom_defs.len() > MAX_DOMAIN_SLOTS {
            return Err(CartridgeContractError::RegisterCapacityExceeded {
                register_kind: "active_domains".to_string(),
                requested: dom_defs.len(),
                max_allowed: MAX_DOMAIN_SLOTS,
            });
        }

        let mut domain_slot_map: BTreeMap<String, u8> = BTreeMap::new();
        let mut used_domain_slots: BTreeSet<u8> = BTreeSet::new();
        for def in dom_defs {
            if (def.slot_index as usize) >= MAX_DOMAIN_SLOTS
                || !used_domain_slots.insert(def.slot_index)
                || domain_slot_map.contains_key(&def.domain_id)
            {
                return Err(CartridgeContractError::InvalidRegisterSlotIndex {
                    register_kind: "active_domains".to_string(),
                    identifier: def.domain_id.clone(),
                    slot_index: def.slot_index,
                });
            }
            domain_slot_map.insert(def.domain_id.clone(), def.slot_index);
        }

        let param_defs = &header.register_allocation.active_params;
        if param_defs.is_empty() || param_defs.len() > MAX_PARAM_SLOTS {
            return Err(CartridgeContractError::RegisterCapacityExceeded {
                register_kind: "active_params".to_string(),
                requested: param_defs.len(),
                max_allowed: MAX_PARAM_SLOTS,
            });
        }

        let mut param_slot_map: BTreeMap<String, u8> = BTreeMap::new();
        let mut used_param_slots: BTreeSet<u8> = BTreeSet::new();
        for def in param_defs {
            if (def.slot_index as usize) >= MAX_PARAM_SLOTS
                || !used_param_slots.insert(def.slot_index)
                || param_slot_map.contains_key(&def.param_id)
            {
                return Err(CartridgeContractError::InvalidRegisterSlotIndex {
                    register_kind: "active_params".to_string(),
                    identifier: def.param_id.clone(),
                    slot_index: def.slot_index,
                });
            }
            param_slot_map.insert(def.param_id.clone(), def.slot_index);
        }

        // Validate field_macros references against active_domains
        for (macro_name, domain_keys) in &header.register_allocation.field_macros {
            for dom_key in domain_keys {
                if !domain_slot_map.contains_key(dom_key) {
                    return Err(CartridgeContractError::UndeclaredRegisterReference {
                        context: format!("register_allocation.field_macros.{macro_name}"),
                        reference: dom_key.clone(),
                    });
                }
            }
        }

        // Step 3a: Sensory Routing Matrix completeness & register validation
        let mut sensory_routing_table: BTreeMap<CanonicalActivityCategory, SensoryRouteRule> =
            BTreeMap::new();
        for rule in &header.sensory_routing {
            if !domain_slot_map.contains_key(&rule.primary_domain) {
                return Err(CartridgeContractError::UndeclaredRegisterReference {
                    context: format!("sensory_routing.{:?}.primary_domain", rule.on_category),
                    reference: rule.primary_domain.clone(),
                });
            }
            if let Some(ref sec_dom) = rule.secondary_domain {
                if !domain_slot_map.contains_key(sec_dom) {
                    return Err(CartridgeContractError::UndeclaredRegisterReference {
                        context: format!("sensory_routing.{:?}.secondary_domain", rule.on_category),
                        reference: sec_dom.clone(),
                    });
                }
            }
            if !param_slot_map.contains_key(&rule.primary_param) {
                return Err(CartridgeContractError::UndeclaredRegisterReference {
                    context: format!("sensory_routing.{:?}.primary_param", rule.on_category),
                    reference: rule.primary_param.clone(),
                });
            }
            if let Some(eta) = rule.min_convergence_eta {
                if !eta.is_finite() || !(0.0..=1.0).contains(&eta) {
                    return Err(CartridgeContractError::UndeclaredRegisterReference {
                        context: format!(
                            "sensory_routing.{:?}.min_convergence_eta",
                            rule.on_category
                        ),
                        reference: format!("{eta}"),
                    });
                }
            }
            sensory_routing_table.insert(rule.on_category, rule.clone());
        }

        for category in CanonicalActivityCategory::ALL {
            if !sensory_routing_table.contains_key(&category) {
                return Err(CartridgeContractError::OrphanedSensoryCategory(category));
            }
        }

        // Step 3a-bis: Canonical BehavioralPolarity Lexicon completeness (all 7 axes)
        for polarity in BehavioralPolarity::ALL {
            let Some(entry) = cartridge.lexicon_map.polarities.get(&polarity) else {
                return Err(CartridgeContractError::MissingPolarityLexicon(polarity));
            };
            if entry.virtue_name.trim().is_empty()
                || entry.vice_name.trim().is_empty()
                || entry.virtue_badge.trim().is_empty()
                || entry.socratic_rub.trim().is_empty()
            {
                return Err(CartridgeContractError::MissingPolarityLexicon(polarity));
            }
        }

        // Step 3b: Species Registry & Zero-Distraction Atlas Contract validation
        for (species_id, species) in &cartridge.species_registry {
            if species.tier > header.engine_capabilities.max_tier_ceiling {
                return Err(CartridgeContractError::InvalidAtlasContract {
                    species_id: species_id.clone(),
                    reason: format!(
                        "tier {} exceeds header.engine_capabilities.max_tier_ceiling {}",
                        species.tier, header.engine_capabilities.max_tier_ceiling
                    ),
                });
            }
            let atlas = &species.atlas_descriptor;
            if atlas.atlas_path.trim().is_empty() {
                return Err(CartridgeContractError::InvalidAtlasContract {
                    species_id: species_id.clone(),
                    reason: "atlas_path cannot be empty".to_string(),
                });
            }
            if atlas.cell_size_px.0 == 0 || atlas.cell_size_px.1 == 0 {
                return Err(CartridgeContractError::InvalidAtlasContract {
                    species_id: species_id.clone(),
                    reason: "cell_size_px dimensions must be positive".to_string(),
                });
            }
            if atlas.grid_columns == 0 || atlas.grid_rows == 0 {
                return Err(CartridgeContractError::InvalidAtlasContract {
                    species_id: species_id.clone(),
                    reason: "grid_columns and grid_rows must be positive".to_string(),
                });
            }
            if atlas.anchor_pivot_px.0 > atlas.cell_size_px.0
                || atlas.anchor_pivot_px.1 > atlas.cell_size_px.1
            {
                return Err(CartridgeContractError::InvalidAtlasContract {
                    species_id: species_id.clone(),
                    reason: format!(
                        "anchor_pivot_px {:?} exceeds cell_size_px {:?}",
                        atlas.anchor_pivot_px, atlas.cell_size_px
                    ),
                });
            }
            if atlas.clips.idle_loop.frame_count == 0
                || atlas.clips.idle_loop.start_frame == atlas.static_focus_frame
                || atlas.clips.idle_loop.contains(atlas.static_focus_frame)
            {
                return Err(CartridgeContractError::InvalidAtlasContract {
                    species_id: species_id.clone(),
                    reason:
                        "idle_loop must be non-empty and separated from 0-FPS static_focus_frame"
                            .to_string(),
                });
            }
            let total_cells = atlas.declared_cell_capacity();
            if (atlas.static_focus_frame as u32) >= total_cells {
                return Err(CartridgeContractError::InvalidAtlasContract {
                    species_id: species_id.clone(),
                    reason: format!(
                        "static_focus_frame {} exceeds grid capacity ({}x{} = {})",
                        atlas.static_focus_frame, atlas.grid_columns, atlas.grid_rows, total_cells
                    ),
                });
            }
            for (clip_name, span) in atlas.clips.all_clips() {
                if span.frame_count == 0 {
                    return Err(CartridgeContractError::InvalidAtlasContract {
                        species_id: species_id.clone(),
                        reason: format!("clips.{clip_name}.frame_count must be >= 1"),
                    });
                }
                if span.end_frame_exclusive() > total_cells {
                    return Err(CartridgeContractError::InvalidAtlasContract {
                        species_id: species_id.clone(),
                        reason: format!(
                            "clips.{clip_name} end frame {} exceeds grid capacity ({}x{} = {})",
                            span.end_frame_exclusive(),
                            atlas.grid_columns,
                            atlas.grid_rows,
                            total_cells
                        ),
                    });
                }
            }
            if let Some(ref comp) = atlas.compositing {
                if let Some(ref overlays) = comp.equipment_overlay_paths {
                    for (idx, overlay_path) in overlays.iter().enumerate() {
                        if overlay_path.trim().is_empty() {
                            return Err(CartridgeContractError::InvalidAtlasContract {
                                species_id: species_id.clone(),
                                reason: format!(
                                    "compositing.equipment_overlay_paths[{idx}] cannot be empty"
                                ),
                            });
                        }
                    }
                }
            }
            if let Some(ref dom) = species.primary_domain {
                if !domain_slot_map.contains_key(dom) {
                    return Err(CartridgeContractError::UndeclaredRegisterReference {
                        context: format!("species_registry.{species_id}.primary_domain"),
                        reference: dom.clone(),
                    });
                }
            }
            if let Some(ref dom) = species.secondary_domain {
                if !domain_slot_map.contains_key(dom) {
                    return Err(CartridgeContractError::UndeclaredRegisterReference {
                        context: format!("species_registry.{species_id}.secondary_domain"),
                        reference: dom.clone(),
                    });
                }
            }
        }

        for dom_key in cartridge.lexicon_map.domains.keys() {
            if !domain_slot_map.contains_key(dom_key) {
                return Err(CartridgeContractError::UndeclaredRegisterReference {
                    context: "lexicon_map.domains".to_string(),
                    reference: dom_key.clone(),
                });
            }
        }
        for (macro_name, domain_keys) in &cartridge.lexicon_map.field_macros {
            for dom_key in domain_keys {
                if !domain_slot_map.contains_key(dom_key) {
                    return Err(CartridgeContractError::UndeclaredRegisterReference {
                        context: format!("lexicon_map.field_macros.{macro_name}"),
                        reference: dom_key.clone(),
                    });
                }
            }
        }

        // Step 3c: Egg Rosters & EvolutionEdgeV3 QuotaBuckets validation
        for (roster_key, roster) in &cartridge.egg_rosters {
            for dom_key in &roster.unlock_inheritance_rule.required_dominant_domains {
                if !domain_slot_map.contains_key(dom_key) {
                    return Err(CartridgeContractError::UndeclaredRegisterReference {
                        context: format!(
                            "egg_rosters.{roster_key}.unlock_inheritance_rule.required_dominant_domains"
                        ),
                        reference: dom_key.clone(),
                    });
                }
            }
            if !cartridge
                .species_registry
                .contains_key(&roster.root_species_id)
            {
                return Err(CartridgeContractError::UnknownSpeciesReference {
                    context: format!("egg_rosters.{roster_key}.root_species_id"),
                    species_id: roster.root_species_id.clone(),
                });
            }
            for slot_id in &roster.active_slots {
                if !cartridge.species_registry.contains_key(slot_id) {
                    return Err(CartridgeContractError::UnknownSpeciesReference {
                        context: format!("egg_rosters.{roster_key}.active_slots"),
                        species_id: slot_id.clone(),
                    });
                }
            }
            for (idx, edge) in roster.edges.iter().enumerate() {
                let ctx = if edge.edge_id.is_empty() {
                    format!("egg_rosters.{roster_key}.edges[{idx}]")
                } else {
                    format!("egg_rosters.{roster_key}.edges.{}", edge.edge_id)
                };

                if !roster.active_slots.contains(&edge.from_species_id)
                    || !cartridge
                        .species_registry
                        .contains_key(&edge.from_species_id)
                {
                    return Err(CartridgeContractError::UnknownSpeciesReference {
                        context: format!("{ctx}.from_species_id"),
                        species_id: edge.from_species_id.clone(),
                    });
                }
                if !roster.active_slots.contains(&edge.to_species_id)
                    || !cartridge.species_registry.contains_key(&edge.to_species_id)
                {
                    return Err(CartridgeContractError::UnknownSpeciesReference {
                        context: format!("{ctx}.to_species_id"),
                        species_id: edge.to_species_id.clone(),
                    });
                }
                if let Some(ref shadow_dom) = edge.mandatory_gates.shadow_domain_requirement {
                    if !domain_slot_map.contains_key(shadow_dom) {
                        return Err(CartridgeContractError::UndeclaredRegisterReference {
                            context: format!("{ctx}.mandatory_gates.shadow_domain_requirement"),
                            reference: shadow_dom.clone(),
                        });
                    }
                }
                Self::validate_quota_bucket(
                    &ctx,
                    &edge.quota_bucket,
                    &domain_slot_map,
                    &param_slot_map,
                    &header.register_allocation.field_macros,
                    &cartridge.lexicon_map.strain_metrics,
                )?;
            }
        }

        // Step 3d: ConditionGrammars QuotaBuckets validation
        for grammar in &cartridge.condition_grammars {
            let ctx = format!("condition_grammars.{}", grammar.grammar_id);
            Self::validate_quota_bucket(
                &ctx,
                &grammar.quota_bucket,
                &domain_slot_map,
                &param_slot_map,
                &header.register_allocation.field_macros,
                &cartridge.lexicon_map.strain_metrics,
            )?;
        }

        Ok(CompiledCartridgeBinding {
            domain_slot_map,
            param_slot_map,
            sensory_routing_table,
            capabilities: header.engine_capabilities,
        })
    }

    fn validate_quota_bucket(
        context: &str,
        bucket: &QuotaBucket,
        domain_slot_map: &BTreeMap<String, u8>,
        param_slot_map: &BTreeMap<String, u8>,
        field_macros: &BTreeMap<String, Vec<String>>,
        strain_metrics: &BTreeMap<String, StrainLexicon>,
    ) -> Result<(), CartridgeContractError> {
        let pool_size = bucket.criteria_pool.len();
        if (bucket.min_quota_required as usize) > pool_size {
            return Err(CartridgeContractError::InvalidQuotaThreshold {
                context: context.to_string(),
                min_quota_required: bucket.min_quota_required,
                pool_size,
            });
        }

        for criterion in &bucket.criteria_pool {
            match &criterion.target_metric {
                MetricPointer::Posture(_) => {}
                MetricPointer::Domain(dom_id) => {
                    if !domain_slot_map.contains_key(dom_id) {
                        return Err(CartridgeContractError::UndeclaredRegisterReference {
                            context: context.to_string(),
                            reference: dom_id.clone(),
                        });
                    }
                }
                MetricPointer::FieldMacro(macro_id) => {
                    if !field_macros.contains_key(macro_id) {
                        return Err(CartridgeContractError::UndeclaredRegisterReference {
                            context: context.to_string(),
                            reference: macro_id.clone(),
                        });
                    }
                }
                MetricPointer::Param(param_id) => {
                    if !param_slot_map.contains_key(param_id) {
                        return Err(CartridgeContractError::UndeclaredRegisterReference {
                            context: context.to_string(),
                            reference: param_id.clone(),
                        });
                    }
                }
                MetricPointer::Strain(strain_id) => {
                    let is_canonical = matches!(
                        strain_id.as_str(),
                        "fatigue_score" | "discipline_score" | "care_mistakes"
                    );
                    if !is_canonical && !strain_metrics.contains_key(strain_id) {
                        return Err(CartridgeContractError::UndeclaredRegisterReference {
                            context: context.to_string(),
                            reference: strain_id.clone(),
                        });
                    }
                }
            }
        }

        Ok(())
    }
}

/// Computes $\text{CosineSim}(\text{UserPosture}, \text{TargetNativePosture}) \in [0.0, 1.0]$
/// where `TargetNativePosture` is the canonical unit basis vector for `target_native_posture`.
pub fn compute_posture_cosine_similarity(
    user_posture: &BTreeMap<PostureAxis, f64>,
    target_native_posture: PostureAxis,
) -> f32 {
    let mut norm_sq = 0.0;
    for axis in PostureAxis::ALL {
        let v = user_posture.get(&axis).copied().unwrap_or(0.0).max(0.0);
        norm_sq += v * v;
    }
    if norm_sq <= 1e-12 {
        return 0.0;
    }
    let target_val = user_posture
        .get(&target_native_posture)
        .copied()
        .unwrap_or(0.0)
        .max(0.0);
    ((target_val / sqrt_f64(norm_sq)) as f32).clamp(0.0, 1.0)
}

/// Computes $\text{TargetElementResonance} \in [0.0, 1.0]$ measuring normalized alignment
/// between the user's `domain_affinities` and the target species' `primary_domain` and `secondary_domain`.
pub fn compute_target_element_resonance(
    domain_affinities: &BTreeMap<DomainId, f64>,
    primary_domain: Option<DomainId>,
    secondary_domain: Option<DomainId>,
) -> f32 {
    let total_affinity: f64 = domain_affinities
        .values()
        .copied()
        .map(|v| v.max(0.0))
        .sum();
    if total_affinity <= 1e-12 {
        return 0.0;
    }
    let primary_val = primary_domain
        .and_then(|d| domain_affinities.get(&d).copied())
        .unwrap_or(0.0)
        .max(0.0);
    let secondary_val = secondary_domain
        .and_then(|d| domain_affinities.get(&d).copied())
        .unwrap_or(0.0)
        .max(0.0);

    (((primary_val + 0.5 * secondary_val) / total_affinity) as f32).clamp(0.0, 1.0)
}

/// Computes $\text{TargetElementResonance} \in [0.0, 1.0]$ for arbitrary cartridge domain keys
/// resolved via `domain_slots`.
pub fn compute_target_element_resonance_for_keys(
    domain_affinities: &BTreeMap<DomainId, f64>,
    primary_domain: Option<&str>,
    secondary_domain: Option<&str>,
    domain_slots: &BTreeMap<String, u8>,
) -> f32 {
    let resolved_primary = primary_domain.and_then(|dk| resolve_domain_id(dk, domain_slots));
    let resolved_secondary = secondary_domain.and_then(|dk| resolve_domain_id(dk, domain_slots));
    compute_target_element_resonance(domain_affinities, resolved_primary, resolved_secondary)
}

/// Computes the permanent `aptitude_ceiling` (ABI) gain granted during a `DegenerateRevert`
/// (De-Digivolution) transition:
/// $$\Delta \text{ABI} = \text{base\_aptitude\_gain} + \text{TotalStats} \times \text{aptitude\_inheritance\_rate}$$
pub fn calculate_de_digivolution_abi_gain(
    state: &impl CartridgeEvalState,
    from_species: &Species,
    from_tier_def: Option<&TierDefinition>,
) -> f32 {
    let inheritance_rate = from_tier_def
        .map(|t| t.aptitude_inheritance_rate)
        .unwrap_or(0.10);
    let total_stats = (state.total_stats() as f32).max(0.0);
    let raw_gain = from_species.base_aptitude_gain + (total_stats * inheritance_rate);
    if let Some(t_def) = from_tier_def {
        if t_def.base_abi_cap > 0.0 {
            return raw_gain.min(t_def.base_abi_cap);
        }
    }
    raw_gain
}

#[allow(clippy::too_many_arguments)]
fn score_single_edge_with_sanctuary(
    edge: &EvolutionEdgeV3,
    from_species: &Species,
    from_tier_def: Option<&TierDefinition>,
    target_species: &Species,
    state: &impl CartridgeEvalState,
    field_macros: &BTreeMap<String, Vec<String>>,
    domain_slots: &BTreeMap<String, u8>,
    weights: &TieBreakerWeights,
    active_catalyst: Option<&CatalystTrigger>,
    seen_species_ids: &BTreeSet<String>,
    sanctuary_spirits: &[impl SpiritBuffView],
) -> EdgeEvaluationResult {
    let eval = evaluate_gates_and_quota_with_sanctuary_and_slots(
        &edge.mandatory_gates,
        &edge.quota_bucket,
        state,
        field_macros,
        active_catalyst,
        sanctuary_spirits,
        domain_slots,
    );

    let posture_cosine_similarity =
        compute_posture_cosine_similarity(state.posture_vector(), target_species.native_posture);
    let target_element_resonance = compute_target_element_resonance_for_keys(
        state.domain_affinities(),
        target_species.primary_domain.as_deref(),
        target_species.secondary_domain.as_deref(),
        domain_slots,
    );
    let novelty_bonus = if seen_species_ids.contains(&edge.to_species_id) {
        0.0
    } else {
        1.0
    };

    let total_edge_score = (weights.quota_completion_weight * eval.quota_completion_ratio)
        + (weights.posture_affinity_weight * posture_cosine_similarity)
        + (weights.element_affinity_weight * target_element_resonance)
        + (weights.unseen_dex_bonus * novelty_bonus);

    let abi_gain_on_transition = if edge.edge_type == EdgeType::DegenerateRevert {
        calculate_de_digivolution_abi_gain(state, from_species, from_tier_def)
    } else {
        target_species.base_aptitude_gain
    };

    EdgeEvaluationResult {
        edge_id: edge.edge_id.clone(),
        from_species_id: edge.from_species_id.clone(),
        to_species_id: edge.to_species_id.clone(),
        edge_type: edge.edge_type,
        is_fallback: edge.is_fallback,
        mandatory_passed: eval.mandatory_passed,
        quota_satisfied: eval.quota_satisfied,
        quota_total: eval.quota_total,
        min_quota_required: eval.min_quota_required,
        quota_completion_ratio: eval.quota_completion_ratio,
        posture_cosine_similarity,
        target_element_resonance,
        novelty_bonus,
        total_edge_score,
        abi_gain_on_transition,
        updated_aptitude_ceiling: (state.aptitude_ceiling() as f32) + abi_gain_on_transition,
    }
}

/// Pure, `#![no_std]` deterministic evolution resolver (`resolve_best_edge` in `mod-05b-cartridge-contract`).
///
/// Evaluates `MandatoryGates` + `QuotaBucket` pools, enforces `EngineCapabilities` flags
/// (`enable_abi_degeneration`, `enable_shadow_synthesis`, `max_tier_ceiling`), ranks qualifying
/// outbound edges by the 4-factor `TieBreakerWeights` formula, and computes permanent
/// De-Digivolution `aptitude_ceiling` (ABI) gains.
pub fn resolve_best_edge(
    state: &impl CartridgeEvalState,
    cartridge: &ManifestationCartridge,
    roster_id: &str,
    active_catalyst: Option<&CatalystTrigger>,
    seen_species_ids: &BTreeSet<String>,
    timer_expired: bool,
) -> Option<EdgeEvaluationResult> {
    resolve_best_edge_with_sanctuary(
        state,
        cartridge,
        roster_id,
        active_catalyst,
        seen_species_ids,
        timer_expired,
        &[] as &[NoSpirit],
    )
}

/// Resolves the highest-scoring evolution edge, supporting `PrimeAnchor` Warp Ascension
/// from `home_node_id` to previously unlocked Tier 4/5/6 nodes as well as Tier 6
/// `ParallelJogress`/`UltraJogress` requirements satisfied by equipped `SanctuaryVesselSpirit` companions.
fn is_edge_warp_ascension(
    state: &impl CartridgeEvalState,
    edge: &EvolutionEdgeV3,
    target_species: &Species,
    active_catalyst: Option<&CatalystTrigger>,
) -> bool {
    match state.persistence_mode() {
        LifecyclePersistenceMode::PrimeAnchor {
            home_node_id,
            unlocked_matrix,
            ..
        } => {
            state.current_node_id() == *home_node_id
                && unlocked_matrix.contains(&edge.to_species_id)
                && target_species.tier >= 4
                && edge.edge_type != EdgeType::DegenerateRevert
                && active_catalyst
                    .map(|c| {
                        c.trigger_type.is_evolution_catalyst()
                            && matches!(
                                c.trigger_type,
                                CatalystTriggerType::Virtue_Awakened
                                    | CatalystTriggerType::Shadow_Synthesis
                                    | CatalystTriggerType::Anomaly_Resonance_Resolved
                            )
                    })
                    .unwrap_or(false)
        }
        LifecyclePersistenceMode::ExpeditionVessel { .. } => false,
    }
}

#[allow(clippy::too_many_arguments)]
fn check_edge_runtime_applicability(
    edge: &EvolutionEdgeV3,
    target_species: &Species,
    target_tier_def: Option<&TierDefinition>,
    capabilities: &EngineCapabilities,
    cartridge: &ManifestationCartridge,
    active_catalyst: Option<&CatalystTrigger>,
    allows_jogress: bool,
    has_equipped_sanctuary: bool,
    is_warp_ascension: bool,
    timer_expired: Option<bool>,
    collect_reasons: bool,
) -> (bool, Vec<String>) {
    let mut ok = true;
    let mut reasons = Vec::new();

    let evolution_catalyst = active_catalyst.filter(|c| c.trigger_type.is_evolution_catalyst());

    if target_species.tier > capabilities.max_tier_ceiling {
        if !collect_reasons {
            return (false, reasons);
        }
        ok = false;
        reasons.push(format!(
            "Target tier {} exceeds max_tier_ceiling {}",
            target_species.tier, capabilities.max_tier_ceiling
        ));
    }

    // 1. Check EngineCapabilities feature flags & EdgeType timing
    match edge.edge_type {
        EdgeType::Standard => {
            if timer_expired == Some(false) && !is_warp_ascension {
                if !collect_reasons {
                    return (false, reasons);
                }
                ok = false;
                reasons.push("Stage lifespan timer has not expired".to_string());
            }
        }
        EdgeType::CatalystAscension => {
            if evolution_catalyst.is_none() {
                if !collect_reasons {
                    return (false, reasons);
                }
                ok = false;
                if edge.mandatory_gates.required_catalyst.is_none() {
                    reasons
                        .push("Requires active CatalystTrigger for CatalystAscension".to_string());
                }
            }
        }
        EdgeType::DarkCorruption => {
            if evolution_catalyst.is_none() && timer_expired == Some(false) {
                if !collect_reasons {
                    return (false, reasons);
                }
                ok = false;
                reasons.push("Requires Corrupted catalyst or stage timer expiry".to_string());
            }
        }
        EdgeType::ParallelJogress | EdgeType::UltraJogress => {
            let edge_from_allows_jogress = cartridge
                .species_registry
                .get(&edge.from_species_id)
                .and_then(|s| cartridge.tier_definition(s.tier))
                .map(|t| t.allows_jogress)
                .unwrap_or(false);
            let jogress_permitted =
                allows_jogress || (is_warp_ascension && edge_from_allows_jogress);
            if !capabilities.enable_shadow_synthesis {
                if !collect_reasons {
                    return (false, reasons);
                }
                ok = false;
                reasons.push("Shadow synthesis is disabled in cartridge capabilities".to_string());
            } else if !jogress_permitted {
                if !collect_reasons {
                    return (false, reasons);
                }
                ok = false;
                reasons.push("Current stage does not allow Jogress synthesis".to_string());
            } else if evolution_catalyst.is_none() && !has_equipped_sanctuary {
                if !collect_reasons {
                    return (false, reasons);
                }
                ok = false;
                reasons.push(
                    "Requires Shadow_Synthesis catalyst or equipped Sanctuary spirit".to_string(),
                );
            }
        }
        EdgeType::DegenerateRevert => {
            if !capabilities.enable_abi_degeneration {
                if !collect_reasons {
                    return (false, reasons);
                }
                ok = false;
                reasons.push("ABI degeneration is disabled in cartridge capabilities".to_string());
            } else if edge.is_fallback && timer_expired == Some(false) {
                if !collect_reasons {
                    return (false, reasons);
                }
                ok = false;
                reasons.push("Fallback revert requires stage timer expiry".to_string());
            } else if !edge.is_fallback
                && timer_expired == Some(false)
                && evolution_catalyst.is_none()
            {
                if !collect_reasons {
                    return (false, reasons);
                }
                ok = false;
                reasons.push("Requires active catalyst or stage timer expiry".to_string());
            }
        }
    }

    // 2. Target Tier progression_mode check (for forward transitions)
    if edge.edge_type != EdgeType::DegenerateRevert {
        if let Some(t_def) = target_tier_def {
            match t_def.progression_mode {
                ProgressionMode::CatalystRequired => {
                    if evolution_catalyst.is_none() && edge.edge_type != EdgeType::CatalystAscension
                    {
                        if !collect_reasons {
                            return (false, reasons);
                        }
                        ok = false;
                        if edge.mandatory_gates.required_catalyst.is_none() {
                            reasons
                                .push("Target tier requires an active CatalystTrigger".to_string());
                        }
                    } else if evolution_catalyst.is_none() {
                        ok = false;
                    }
                }
                ProgressionMode::SynthesisCatalystOnly => {
                    let valid_apex_cat = evolution_catalyst
                        .map(|c| {
                            matches!(
                                c.trigger_type,
                                CatalystTriggerType::Shadow_Synthesis
                                    | CatalystTriggerType::Anomaly_Resonance_Resolved
                            ) || (is_warp_ascension
                                && c.trigger_type == CatalystTriggerType::Virtue_Awakened)
                        })
                        .unwrap_or(false);
                    if !valid_apex_cat {
                        if !collect_reasons {
                            return (false, reasons);
                        }
                        ok = false;
                        reasons.push("Target tier requires Shadow_Synthesis or Anomaly_Resonance_Resolved catalyst".to_string());
                    }
                }
                ProgressionMode::AutomaticHatch | ProgressionMode::KineticRoutine => {}
            }
        }
    }

    (ok, reasons)
}

pub fn resolve_best_edge_with_sanctuary(
    state: &impl CartridgeEvalState,
    cartridge: &ManifestationCartridge,
    roster_id: &str,
    active_catalyst: Option<&CatalystTrigger>,
    seen_species_ids: &BTreeSet<String>,
    timer_expired: bool,
    sanctuary_spirits: &[impl SpiritBuffView],
) -> Option<EdgeEvaluationResult> {
    let evolution_catalyst = active_catalyst.filter(|c| c.trigger_type.is_evolution_catalyst());
    if !timer_expired && evolution_catalyst.is_none() {
        return None;
    }

    let capabilities = &cartridge.header.engine_capabilities;
    let resolved_roster_id = cartridge.resolve_roster_id(roster_id)?;
    let roster = cartridge.egg_rosters.get(resolved_roster_id)?;

    if !roster
        .active_slots
        .iter()
        .any(|s| s == state.current_node_id())
    {
        return None;
    }

    let from_species = cartridge.species_registry.get(state.current_node_id())?;
    let from_tier_def = cartridge.tier_definition(from_species.tier);
    let allows_jogress = from_tier_def.map(|t| t.allows_jogress).unwrap_or(false);
    let has_equipped_sanctuary = !equipped_sanctuary_spirits(state, sanctuary_spirits).is_empty();
    let domain_slots = cartridge.domain_slot_map();

    let mut primary_candidates: Vec<EdgeEvaluationResult> = Vec::new();
    let mut fallback_candidates: Vec<EdgeEvaluationResult> = Vec::new();

    for edge in &roster.edges {
        if !roster.active_slots.contains(&edge.to_species_id) {
            continue;
        }
        let Some(target_species) = cartridge.species_registry.get(&edge.to_species_id) else {
            continue;
        };

        let is_warp_ascension =
            is_edge_warp_ascension(state, edge, target_species, evolution_catalyst);

        if edge.from_species_id != state.current_node_id() && !is_warp_ascension {
            continue;
        }
        let target_tier_def = cartridge.tier_definition(target_species.tier);

        let (runtime_ok, _) = check_edge_runtime_applicability(
            edge,
            target_species,
            target_tier_def,
            capabilities,
            cartridge,
            evolution_catalyst,
            allows_jogress,
            has_equipped_sanctuary,
            is_warp_ascension,
            Some(timer_expired),
            false,
        );
        if !runtime_ok {
            continue;
        }

        // 3. Evaluate MandatoryGates, QuotaBucket & 4-Factor TieBreakerWeights score
        let scored = score_single_edge_with_sanctuary(
            edge,
            from_species,
            from_tier_def,
            target_species,
            state,
            cartridge.field_macros(),
            &domain_slots,
            &cartridge.header.tie_breaker_weights,
            evolution_catalyst,
            seen_species_ids,
            sanctuary_spirits,
        );

        if !scored.mandatory_passed || scored.quota_satisfied < scored.min_quota_required {
            continue;
        }

        if edge.is_fallback {
            fallback_candidates.push(scored);
        } else {
            primary_candidates.push(scored);
        }
    }

    let cmp_candidates = |a: &EdgeEvaluationResult, b: &EdgeEvaluationResult| -> Ordering {
        let diff = b.total_edge_score - a.total_edge_score;
        if diff.abs() > 1e-6 {
            diff.partial_cmp(&0.0).unwrap_or(Ordering::Equal)
        } else {
            a.edge_id.cmp(&b.edge_id)
        }
    };

    if !primary_candidates.is_empty() {
        primary_candidates.sort_by(cmp_candidates);
        return primary_candidates.into_iter().next();
    }

    if timer_expired && !fallback_candidates.is_empty() {
        fallback_candidates.sort_by(cmp_candidates);
        return fallback_candidates.into_iter().next();
    }

    None
}
