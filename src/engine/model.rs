use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub keywords: Vec<String>,
    pub path: PathBuf,
    pub root: PathBuf,
    pub digest: String,
    pub metadata: HashMap<String, String>,
    pub links: Vec<SkillLink>,
    pub body_text: String,
    pub parse_error: Option<String>,
    /// Agent Skills spec violations that do NOT make the skill unusable
    /// (#225 B07): the skill stays discoverable/recommendable under a
    /// sanitized name, but consumers can distinguish spec-conformant
    /// skills (`[]`) from compatibility-accepted ones. Hard parse
    /// failures live in `parse_error` — and a `parse_error` skill may
    /// still carry spec violations recorded from fallback/default
    /// metadata, so the two fields are not mutually exclusive.
    pub spec_violations: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SkillLink {
    pub target: String,
    pub kind: LinkKind,
    pub resolved_name: Option<String>,
    pub resolved_path: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    Markdown,
    Requires,
    Mention,
    External,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    Available,
    ParseError,
}

#[derive(Clone, Debug, Serialize)]
pub struct SkillSummary {
    pub name: String,
    pub description: String,
    pub path: PathBuf,
    pub root: PathBuf,
    pub digest: String,
    pub availability: Availability,
    /// Spec violations recorded at parse time (#225 B07). Present on
    /// every summary; empty for spec-conformant skills. `parse_error`
    /// availability implies this list may also be non-empty.
    pub spec_violations: Vec<String>,
}

impl Skill {
    pub fn summary(&self) -> SkillSummary {
        SkillSummary {
            name: self.name.clone(),
            description: self.description.clone(),
            path: self.path.clone(),
            root: self.root.clone(),
            digest: self.digest.clone(),
            availability: if self.parse_error.is_some() {
                Availability::ParseError
            } else {
                Availability::Available
            },
            spec_violations: self.spec_violations.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Recommendation {
    pub skill: SkillSummary,
    pub score: f64,
    pub reasons: Vec<String>,
    pub observation: String,
}

/// The document identity and authored relationship for one standard
/// Markdown destination. A recommendation preserves the locator even
/// when the target is absent, unreadable, external, or unsafe to resolve.
#[derive(Clone, Debug, Serialize)]
pub struct ReferenceRecommendation {
    pub source: String,
    /// Non-reversible resource identity used to join later read events.
    pub source_id: String,
    pub source_digest: String,
    pub source_kind: ReferenceSourceKind,
    pub label: String,
    pub original_locator: String,
    pub locator_digest: String,
    /// Non-reversible target identity; never contains a local path or URL.
    pub target_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canonical_identity: Option<String>,
    pub availability: ReferenceAvailability,
    pub relation: ReferenceRelation,
    #[serde(skip_serializing_if = "is_false")]
    pub locator_truncated: bool,
}

fn is_false(value: &bool) -> bool {
    !value
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceSourceKind {
    Skill,
    Document,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceAvailability {
    Available,
    External,
    InDocument,
    Unresolved,
    Inaccessible,
    Unsafe,
    Malformed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceRelation {
    Navigation,
    ImageEmbed,
}

/// The eligible edge census of one observed source revision: the
/// authored direct edges the source contains, counted independently of
/// what any renderer delivered.
///
/// `eligible_edges` counts DISTINCT target identities authored from the
/// source, so it is comparable with a unique delivered-edge count.
/// `authored_occurrences` counts authored link occurrences, which is
/// larger when a source links the same target twice. `complete` is
/// false when the enumeration hit a bound: the counts are then lower
/// bounds and the eligible set is UNKNOWN, never zero.
///
/// The census carries identities and counts only — no path, label or
/// locator — so it is safe to persist in the observation log.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReferenceSourceCensus {
    /// Non-reversible identity of the source the edges were authored in.
    pub source_id: String,
    /// Revision of the source the census was taken from.
    pub source_digest: String,
    /// Distinct authored target identities from this source.
    pub eligible_edges: usize,
    /// Whether eligible edges distinguish authored locators and relations.
    #[serde(default, skip_serializing_if = "is_false")]
    pub distinct_locators: bool,
    /// Authored link occurrences from this source.
    pub authored_occurrences: usize,
    /// False when the enumeration stopped at a bound and the counts are
    /// lower bounds rather than the complete eligible set.
    pub complete: bool,
}

/// Bounded page of direct reference edges. `total`, `delivered`, and
/// `remaining` make pagination explicit; `next_cursor` continues this
/// exact source set and is rejected if its identities/revisions changed.
///
/// `sources` is the eligible-edge census of the scanned source set: the
/// authored edges of each source revision, counted independently of the
/// delivered page. It is what makes delivery completeness measurable
/// against a denominator that is not the delivered set itself.
#[derive(Clone, Debug, Serialize)]
pub struct ReferencePage {
    pub references: Vec<ReferenceRecommendation>,
    pub total: usize,
    pub delivered: usize,
    pub remaining: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// Eligible-edge census per scanned source revision.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<ReferenceSourceCensus>,
}

/// Shared result contract for search-backed recommendations. The `max`
/// setting controls only semantic skill suggestions; direct document
/// references are paged independently.
#[derive(Clone, Debug, Serialize)]
pub struct RecommendationOutput {
    pub recommendations: Vec<Recommendation>,
    pub references: ReferencePage,
}

/// Safe resolution metadata for one arbitrary Markdown destination. It
/// never carries target content; `source` is present only when the caller
/// supplied an origin document for relative-link resolution.
#[derive(Clone, Debug, Serialize)]
pub struct ReferenceTargetResolution {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    pub original_locator: String,
    pub locator_digest: String,
    pub target_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canonical_identity: Option<String>,
    pub availability: ReferenceAvailability,
    #[serde(skip_serializing_if = "is_false")]
    pub locator_truncated: bool,
}

/// Evidence class of a skill-load-time recommendation candidate
/// (#480 / ADR-0008). The class decides the injection wording — only
/// `Dependency` may be described as a declared dependency (#225 B08).
/// Declaration order is the dedup strength order
/// (Dependency > Conditional > Related); direct Markdown links use the
/// separate ReferencePage contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadRecommendationKind {
    Dependency,
    Conditional,
    Related,
}

/// One skill-load recommendation candidate: the resolved readable
/// target plus the evidence class that surfaced it. `path` is the
/// concrete SKILL.md the injection label points at.
#[derive(Clone, Debug, Serialize)]
pub struct LoadRecommendation {
    pub name: String,
    pub digest: String,
    pub path: PathBuf,
    pub kind: LoadRecommendationKind,
}

#[derive(Clone, Debug, Serialize)]
pub struct DiscoveryOutput {
    pub skills: Vec<SkillSummary>,
    pub errors: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResolveResult {
    Name {
        ambiguous: bool,
        skills: Vec<SkillSummary>,
    },
    Path {
        skill: SkillSummary,
    },
    Unresolved {
        target: String,
    },
    Reference {
        reference: ReferenceTargetResolution,
    },
}
