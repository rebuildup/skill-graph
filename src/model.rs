use serde::Serialize;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    Markdown,
    Requires,
    Mention,
    External,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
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

/// Evidence class of a skill-load-time recommendation candidate
/// (#480 / ADR-0008). The class decides the injection wording — only
/// `Dependency` may be described as a declared dependency (#225 B08).
/// Declaration order is the dedup strength order
/// (Dependency > Reference > Conditional > Related); `Ord` derives
/// from it, so do not reorder variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadRecommendationKind {
    Dependency,
    Reference,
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
}
