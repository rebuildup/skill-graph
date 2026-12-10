//! Link-effect measurement for the standard-link product.
//!
//! The semantic-skill funnel in [`crate::observe`] measures whether the
//! agent accepted a *suggested skill*. That is a different question from
//! the one the standard-link product answers: did a link the agent was
//! shown lead it to open the linked document?
//!
//! This module joins the two observations the event log already holds:
//!
//! * a delivery — a [`crate::events::EventKind::ReferenceRecommendation`]
//!   event carrying the direct edges that reached the agent, and
//! * an access — a [`crate::events::EventKind::DocumentRead`] event
//!   carrying the identity of the document that was actually opened.
//!
//! The join is by RESOURCE IDENTITY, never by name: a delivered edge
//! names its target by `target_id` (the SHA-256 resource identity of the
//! destination) and a read names its document by `document_id` (the same
//! identity function). Two different documents therefore never join, and
//! one document reached through two different sources is counted once as
//! a reached target while both origins are reported.
//!
//! The join is also SCOPE-LOCAL: a delivery in one session never joins
//! a read in another. The union across sessions aggregates the results
//! of those local joins; it does not re-join them.
//!
//! Every number here is an ASSOCIATION. A read that follows a delivery is
//! consistent with the link causing it, but the log does not contain the
//! agent's reasoning, so it does not prove causality, and it says nothing
//! about whether the content informed a decision.
//!
//! Coverage is explicit rather than optimistic: a target whose delivered
//! edge list was truncated in the event log, a source whose eligible set
//! was never enumerated, and an event from before the census existed are
//! each reported as unknown — never as zero.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::engine::model::{ReferenceAvailability, ReferenceRelation, ReferenceSourceKind};
use crate::events::{EventKind, SkillUsageEvent};

/// Maximum number of per-source rows the eligibility report lists. The
/// counts themselves stay exact; only the listing is bounded.
const MAX_ELIGIBILITY_ROWS: usize = 64;

type SourceRevision = (String, Option<String>, bool);
type TargetEdge = (String, Option<(String, ReferenceRelation)>);
type DocumentRead = (u64, Option<i64>, Option<ReferenceSourceKind>);
type Origin = (u64, Option<ReferenceSourceKind>);

/// The raw observations of one scope, in the scope's event order.
#[derive(Debug, Default)]
struct Observations {
    /// Eligibility and delivery keyed by source identity and observed revision.
    census: BTreeMap<SourceRevision, Census>,
    /// Delivered edges, keyed by source revision and authored destination.
    edges: BTreeMap<(SourceRevision, TargetEdge), Edge>,
    /// Delivered targets, keyed by target identity.
    targets: BTreeMap<String, Target>,
    /// Reads, keyed by document identity: position and timestamp.
    reads: BTreeMap<String, Vec<DocumentRead>>,
    /// Delivered edge records observed, and the count the events claim.
    edge_records: usize,
    delivered_records: usize,
    reference_recommendations: usize,
    pages_with_remainder: usize,
    max_page_remainder: usize,
    context_bytes: usize,
    pages_with_context_bytes: usize,
    duplicate_edge_occurrences: usize,
    document_reads: usize,
    reads_without_timestamp: usize,
}

/// One delivered direct edge, collapsed over its occurrences.
#[derive(Debug, Default)]
struct Edge {
    occurrences: usize,
    availabilities: BTreeSet<ReferenceAvailability>,
    relations: BTreeSet<ReferenceRelation>,
}

/// One delivered target, collapsed over the sources that delivered it.
#[derive(Debug, Default)]
struct Target {
    origins: BTreeMap<String, Origin>,
    /// Position of the FIRST delivery of this target in the scope.
    first_order: u64,
    /// Timestamp of the first delivery, when it parsed.
    first_ts: Option<i64>,
    availabilities: BTreeSet<ReferenceAvailability>,
    relations: BTreeSet<ReferenceRelation>,
}

/// The eligible-edge census of one source revision, as observed.
#[derive(Debug, Default)]
struct Census {
    counts: Option<(usize, usize)>,
    complete: bool,
    delivered: BTreeSet<TargetEdge>,
}

impl Observations {
    /// Fold one event into the observations, at its position in the
    /// scope's order.
    fn observe(&mut self, event: &SkillUsageEvent, order: u64) {
        match event.kind {
            EventKind::ReferenceRecommendation if event.emitted == Some(true) => {
                self.reference_recommendations += 1;
                let Some(page) = &event.references else {
                    return;
                };
                if let Some(bytes) = page.context_bytes {
                    self.context_bytes += bytes;
                    self.pages_with_context_bytes += 1;
                }
                self.pages_with_remainder += usize::from(page.remaining > 0);
                self.max_page_remainder = self.max_page_remainder.max(page.remaining);
                let mut revisions = BTreeMap::new();
                for source in &page.sources {
                    revisions
                        .entry(source.source_id.as_str())
                        .and_modify(|digest| {
                            if *digest != Some(source.source_digest.as_str()) {
                                *digest = None;
                            }
                        })
                        .or_insert(Some(source.source_digest.as_str()));

                    let key = (
                        source.source_id.clone(),
                        Some(source.source_digest.clone()),
                        page.distinct_locators,
                    );
                    let counts = Some((source.eligible_edges, source.authored_occurrences));
                    let entry = self.census.entry(key).or_insert_with(|| Census {
                        counts,
                        complete: source.complete,
                        ..Census::default()
                    });
                    entry.complete &= source.complete && entry.counts == counts;
                }
                self.delivered_records += page.delivered;
                for edge in &page.edges {
                    self.edge_records += 1;
                    let locator = edge
                        .locator_digest
                        .clone()
                        .map(|digest| (digest, edge.relation));
                    let revision = if page.distinct_locators && locator.is_none() {
                        None
                    } else {
                        edge.source_digest
                            .as_deref()
                            .or_else(|| revisions.get(edge.source_id.as_str()).copied().flatten())
                    };
                    let source_key = (
                        edge.source_id.clone(),
                        revision.map(str::to_owned),
                        page.distinct_locators,
                    );
                    let target_key = (
                        edge.target_id.clone(),
                        locator.filter(|_| page.distinct_locators),
                    );
                    self.census
                        .entry(source_key.clone())
                        .or_default()
                        .delivered
                        .insert(target_key.clone());
                    let entry = self.edges.entry((source_key, target_key)).or_default();
                    self.duplicate_edge_occurrences += usize::from(entry.occurrences > 0);
                    entry.occurrences += 1;
                    entry.availabilities.insert(edge.availability);
                    entry.relations.insert(edge.relation);

                    let target = self.targets.entry(edge.target_id.clone()).or_default();
                    target.availabilities.insert(edge.availability);
                    target.relations.insert(edge.relation);
                    if edge.availability == ReferenceAvailability::InDocument {
                        continue;
                    }
                    if target.origins.is_empty() {
                        target.first_order = order;
                        target.first_ts = crate::observe::rfc3339_ms(&event.timestamp);
                    }
                    target
                        .origins
                        .entry(edge.source_id.clone())
                        .or_insert((order, edge.source_kind));
                }
            }
            EventKind::DocumentRead => {
                self.document_reads += 1;
                let Some(document_id) = &event.document_id else {
                    return;
                };
                let ts = crate::observe::rfc3339_ms(&event.timestamp);
                if ts.is_none() {
                    self.reads_without_timestamp += 1;
                }
                self.reads.entry(document_id.clone()).or_default().push((
                    order,
                    ts,
                    event.document_kind,
                ));
            }
            _ => {}
        }
    }
}

/// The measurement of one scope: the scope's own join results plus the
/// structural data the union needs.
#[derive(Debug, Default)]
struct Measurement {
    observations: Observations,
    /// Counters that only make sense within the scope's join.
    reachable_targets: usize,
    previously_read_targets: usize,
    reached_targets: usize,
    unobserved_targets: usize,
    unobservable_targets: usize,
    in_document_anchors: usize,
    ambiguous_identity_targets: usize,
    multi_origin_targets: usize,
    unrelated_reads: usize,
    latencies_ms: Vec<i64>,
    sources_reaching_targets: BTreeMap<String, Option<ReferenceSourceKind>>,
    reached_by_kind: BTreeMap<&'static str, usize>,
}

impl Measurement {
    /// Merge another scope's measurement into this one.
    ///
    /// The joins are NOT redone across scopes: the counters are summed
    /// and the structural data is unioned, so a delivery in one session
    /// can never be read as reaching a document opened in another.
    fn merge(&mut self, other: Measurement) {
        self.reachable_targets += other.reachable_targets;
        self.previously_read_targets += other.previously_read_targets;
        self.reached_targets += other.reached_targets;
        self.unobserved_targets += other.unobserved_targets;
        self.unobservable_targets += other.unobservable_targets;
        self.in_document_anchors += other.in_document_anchors;
        self.ambiguous_identity_targets += other.ambiguous_identity_targets;
        self.multi_origin_targets += other.multi_origin_targets;
        self.unrelated_reads += other.unrelated_reads;
        self.latencies_ms.extend(other.latencies_ms);
        self.sources_reaching_targets
            .extend(other.sources_reaching_targets);
        for (kind, count) in other.reached_by_kind {
            *self.reached_by_kind.entry(kind).or_default() += count;
        }

        let observations = other.observations;
        for (key, entry) in observations.census {
            self.observations
                .census
                .entry(key)
                .and_modify(|slot| {
                    slot.complete &= entry.complete && slot.counts == entry.counts;
                    slot.delivered.extend(entry.delivered.iter().cloned());
                })
                .or_insert(entry);
        }
        for (key, edge) in observations.edges {
            let entry = self.observations.edges.entry(key).or_default();
            entry.occurrences += edge.occurrences;
            entry.availabilities.extend(edge.availabilities);
            entry.relations.extend(edge.relations);
        }
        for (target_id, target) in observations.targets {
            let entry = self.observations.targets.entry(target_id).or_default();
            entry.origins.extend(target.origins);
            entry.availabilities.extend(target.availabilities);
            entry.relations.extend(target.relations);
        }
        self.observations.edge_records += observations.edge_records;
        self.observations.delivered_records += observations.delivered_records;
        self.observations.reference_recommendations += observations.reference_recommendations;
        self.observations.pages_with_remainder += observations.pages_with_remainder;
        self.observations.max_page_remainder = self
            .observations
            .max_page_remainder
            .max(observations.max_page_remainder);
        self.observations.context_bytes += observations.context_bytes;
        self.observations.duplicate_edge_occurrences += observations.duplicate_edge_occurrences;
        self.observations.pages_with_context_bytes += observations.pages_with_context_bytes;
        self.observations.document_reads += observations.document_reads;
        self.observations.reads_without_timestamp += observations.reads_without_timestamp;
    }
}

/// Compute the link-effect report for every session, plus the union.
pub fn link_reach(events: &[&SkillUsageEvent]) -> Value {
    let mut groups: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
    let mut unattributed_events = 0usize;
    for (index, event) in events.iter().enumerate() {
        if event.session_id.is_empty() {
            unattributed_events += 1;
            continue;
        }
        groups
            .entry((
                event.runtime.as_str().to_string(),
                event.session_id.as_str().to_string(),
            ))
            .or_default()
            .push(index);
    }

    let mut union = Measurement::default();
    let mut by_session = serde_json::Map::new();
    let total_sessions = groups.len();
    for (index, ((runtime, session_id), indexes)) in groups.into_iter().enumerate() {
        let measurement = measure(events, &indexes);
        if index < crate::observe::MAX_SUMMARY_SESSIONS {
            by_session.insert(format!("{runtime}:{session_id}"), measurement.report());
        }
        union.merge(measurement);
    }

    let mut report = union.report();
    report["by_session"] = Value::Object(by_session);
    report["by_session_omitted"] =
        json!(total_sessions.saturating_sub(crate::observe::MAX_SUMMARY_SESSIONS));
    report["unattributed_events"] = json!(unattributed_events);
    report
}

/// Measure one scope: the events at `indexes`, ordered by timestamp
/// (input order breaks ties and orders events without a usable
/// timestamp last, matching the observer's funnel rule).
fn measure(events: &[&SkillUsageEvent], indexes: &[usize]) -> Measurement {
    let mut ordered: Vec<usize> = indexes.to_vec();
    ordered.sort_by_key(|&i| {
        (
            crate::observe::rfc3339_ms(&events[i].timestamp).unwrap_or(i64::MAX),
            i,
        )
    });

    let mut measurement = Measurement::default();
    for (position, &index) in ordered.iter().enumerate() {
        measurement
            .observations
            .observe(events[index], position as u64);
    }

    // ---- reach: join each delivered target to the reads of the same
    // document identity inside this scope ------------------------------
    for (target_id, target) in &measurement.observations.targets {
        let in_document = target
            .availabilities
            .contains(&ReferenceAvailability::InDocument);
        let ambiguous = target.availabilities.len() - usize::from(in_document) > 1;
        if in_document {
            // A fragment link points at the source document itself:
            // reading it again does not show that the agent followed a
            // link.
            measurement.in_document_anchors += 1;
        }
        if ambiguous {
            measurement.ambiguous_identity_targets += 1;
        }
        let observable = target
            .availabilities
            .contains(&ReferenceAvailability::Available)
            && !ambiguous;
        if !observable {
            measurement.unobservable_targets += 1;
            continue;
        }
        measurement.reachable_targets += 1;
        let mut previously_read = false;
        let mut first_reach = None;
        if let Some(positions) = measurement.observations.reads.get(target_id) {
            for &(position, ts, kind) in positions {
                if position < target.first_order {
                    previously_read = true;
                } else if let (Some(delivery_ts), Some(read_ts)) = (target.first_ts, ts)
                    && position > target.first_order
                {
                    first_reach = Some((position, read_ts.saturating_sub(delivery_ts), kind));
                    break;
                }
            }
        }
        if previously_read {
            measurement.previously_read_targets += 1;
        }
        if let Some((read_order, latency, kind)) = first_reach.filter(|_| !previously_read) {
            measurement.reached_targets += 1;
            *measurement
                .reached_by_kind
                .entry(source_kind_name(kind))
                .or_default() += 1;
            measurement.sources_reaching_targets.extend(
                target
                    .origins
                    .iter()
                    .filter(|&(_, &(order, _))| order < read_order)
                    .map(|(source, &(_, kind))| (source.clone(), kind)),
            );
            measurement.latencies_ms.push(latency);
        } else if !previously_read {
            measurement.unobserved_targets += 1;
        }
        if target.origins.len() > 1 {
            measurement.multi_origin_targets += 1;
        }
    }

    // Reads that match no delivered target are unrelated to the links:
    // they are reported as such and never judged.
    for (document_id, positions) in &measurement.observations.reads {
        if !measurement.observations.targets.contains_key(document_id) {
            measurement.unrelated_reads += positions.len();
        }
    }

    measurement
}

impl Measurement {
    /// The link-effect report for this scope.
    ///
    /// Each measure carries its own denominator. A measure whose
    /// denominator is unknown is reported as `null` with a reason, never
    /// as zero.
    fn report(&self) -> Value {
        let observations = &self.observations;

        // ---- delivery -------------------------------------------------
        let mut by_availability: BTreeMap<String, usize> = BTreeMap::new();
        let mut by_relation: BTreeMap<String, usize> = BTreeMap::new();
        let mut edge_occurrences = 0usize;
        for edge in observations.edges.values() {
            edge_occurrences += edge.occurrences;
            for availability in &edge.availabilities {
                *by_availability
                    .entry(availability_name(*availability))
                    .or_default() += 1;
            }
            for relation in &edge.relations {
                *by_relation.entry(relation_name(*relation)).or_default() += 1;
            }
        }

        // ---- eligibility ----------------------------------------------
        // The denominator is the source's independently enumerated
        // eligible set, never the delivered set.
        let mut eligible_sources = 0usize;
        let mut unknown_eligible_sources = 0usize;
        let mut eligible_unique_edges = 0usize;
        let mut authored_occurrences = 0usize;
        let mut delivered_unique_edges_over_eligible = 0usize;
        let mut eligibility_rows = Vec::new();
        let distinct_locators_present =
            observations.census.keys().any(|(_, _, distinct)| *distinct);
        for ((source_id, revision, distinct_locators), census) in &observations.census {
            let delivered = census.delivered.len();
            let known_counts = census.counts.filter(|&(eligible, _)| {
                census.complete
                    && delivered <= eligible
                    && (!distinct_locators_present || *distinct_locators)
            });
            if let Some((eligible, authored)) = known_counts {
                eligible_sources += 1;
                eligible_unique_edges += eligible;
                authored_occurrences += authored;
                delivered_unique_edges_over_eligible += delivered;
            } else {
                unknown_eligible_sources += 1;
            }
            if eligibility_rows.len() < MAX_ELIGIBILITY_ROWS {
                eligibility_rows.push(json!({
                    "source_id": source_id,
                    "source_digest": revision,
                    "distinct_locators": distinct_locators,
                    "eligible_unique_edges": known_counts.map(|(eligible, _)| eligible),
                    "authored_occurrences": known_counts.map(|(_, authored)| authored),
                    "delivered_unique_edges": delivered,
                    "complete": known_counts.is_some(),
                }));
            }
        }
        let eligibility_status = if eligible_sources == 0 {
            "unknown"
        } else if unknown_eligible_sources > 0 {
            "partial"
        } else {
            "complete"
        };
        let pct = |num: usize, den: usize| -> Value {
            if den == 0 {
                Value::Null
            } else {
                json!((num as f64 / den as f64 * 100_000.0).round() / 1000.0)
            }
        };
        let sources_omitted = observations
            .census
            .len()
            .saturating_sub(MAX_ELIGIBILITY_ROWS);

        // ---- reach ------------------------------------------------------
        let mut latencies_ms = self.latencies_ms.clone();
        latencies_ms.sort_unstable();
        let percentile = |p: f64| -> Value {
            if latencies_ms.is_empty() {
                return Value::Null;
            }
            let index = ((latencies_ms.len() as f64 - 1.0) * p).round() as usize;
            json!(latencies_ms[index])
        };
        let not_previously_read = self
            .reachable_targets
            .saturating_sub(self.previously_read_targets);

        let mut sources_reaching_by_kind = BTreeMap::new();
        for &kind in self.sources_reaching_targets.values() {
            *sources_reaching_by_kind
                .entry(source_kind_name(kind))
                .or_insert(0usize) += 1;
        }
        json!({
            "scope": "standard-link delivery joined to later document access by resource identity",
            "attribution": "association only — a later read does not prove the link caused it",
            "delivery": {
                "reference_recommendations": observations.reference_recommendations,
                "document_reads": observations.document_reads,
                "edge_occurrences": edge_occurrences,
                "unique_edges": observations.edges.len(),
                "unique_targets": observations.targets.len(),
                "duplicate_edge_occurrences": observations.duplicate_edge_occurrences,
                "edge_records_observed": observations.edge_records,
                "edge_records_delivered": observations.delivered_records,
                "edge_records_truncated": observations.delivered_records > observations.edge_records,
                "pages_with_continuation_remainder": observations.pages_with_remainder,
                "max_page_continuation_remainder": observations.max_page_remainder,
                "context_bytes": (observations.pages_with_context_bytes > 0)
                    .then_some(observations.context_bytes),
                "pages_with_context_bytes": observations.pages_with_context_bytes,
                "pages_without_context_bytes": observations.reference_recommendations
                    .saturating_sub(observations.pages_with_context_bytes),
                "by_availability": by_availability,
                "by_relation": by_relation,
            },
            "eligibility": {
                "status": eligibility_status,
                "sources_with_known_eligible": eligible_sources,
                "sources_with_unknown_eligible": unknown_eligible_sources,
                "eligible_unique_edges": eligible_unique_edges,
                "authored_occurrences": authored_occurrences,
                "distinct_locators": distinct_locators_present,
                "delivered_unique_edges": delivered_unique_edges_over_eligible,
                "delivery_completeness_pct": pct(delivered_unique_edges_over_eligible, eligible_unique_edges),
                "sources": eligibility_rows,
                "sources_omitted": sources_omitted,
            },
            "reach": {
                "observable_delivered_targets": self.reachable_targets,
                "previously_read_targets": self.previously_read_targets,
                "not_previously_read_targets": not_previously_read,
                "reached_after_delivery": self.reached_targets,
                "newly_reached_ratio_pct": pct(self.reached_targets, not_previously_read),
                "unobserved_targets": self.unobserved_targets,
                "unobservable_targets": self.unobservable_targets,
                "in_document_anchors": self.in_document_anchors,
                "ambiguous_identity_targets": self.ambiguous_identity_targets,
                "multi_origin_targets": self.multi_origin_targets,
                "unrelated_reads": self.unrelated_reads,
                "reads_without_timestamp": observations.reads_without_timestamp,
                "time_to_first_read_ms": {
                    "count": latencies_ms.len(),
                    "p50": percentile(0.50),
                    "p95": percentile(0.95),
                    "max": latencies_ms.last().map(|v| json!(v)).unwrap_or(Value::Null),
                },
                "sources_reaching_targets": self.sources_reaching_targets.len(),
                "sources_reaching_by_kind": sources_reaching_by_kind,
                "reached_by_kind": self.reached_by_kind,
            },
        })
    }
}

fn availability_name(availability: ReferenceAvailability) -> String {
    match availability {
        ReferenceAvailability::Available => "available",
        ReferenceAvailability::External => "external",
        ReferenceAvailability::InDocument => "in_document",
        ReferenceAvailability::Unresolved => "unresolved",
        ReferenceAvailability::Inaccessible => "inaccessible",
        ReferenceAvailability::Unsafe => "unsafe",
        ReferenceAvailability::Malformed => "malformed",
    }
    .to_string()
}

fn relation_name(relation: ReferenceRelation) -> String {
    match relation {
        ReferenceRelation::Navigation => "navigation",
        ReferenceRelation::ImageEmbed => "image_embed",
    }
    .to_string()
}

fn source_kind_name(kind: Option<ReferenceSourceKind>) -> &'static str {
    match kind {
        Some(ReferenceSourceKind::Skill) => "skill",
        Some(ReferenceSourceKind::Document) => "document",
        None => "unknown",
    }
}
