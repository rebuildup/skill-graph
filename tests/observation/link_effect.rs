//! Regression tests for the link-effect measurement (FR1).
//!
//! The contract these tests protect: delivery is joined to a later
//! document access by RESOURCE IDENTITY and ordering inside one
//! session; the eligible-edge census is an independent denominator; and
//! every unknown is reported as unknown, never as zero.

use serde_json::Value;
use skill_graph::engine::model::{
    ReferenceAvailability, ReferencePage as ModelPage, ReferenceRecommendation as ModelReference,
    ReferenceRelation, ReferenceSourceCensus, ReferenceSourceKind,
};
use skill_graph::events::{EventKind, ObservedVia, Runtime, SessionId, SkillUsageEvent, Trigger};

/// The identity of a document: what a delivered edge names its target
/// by, and what a read names its document by.
fn id(seed: &str) -> String {
    let mut out = String::new();
    while out.len() < 64 {
        out.push_str(seed);
    }
    out.truncate(64);
    out
}

fn document_id(document: &str) -> String {
    read("identity", "2026-01-01T00:00:00Z", document)
        .document_id
        .expect("document identity")
}

fn reference(source: &str, target: &str, availability: ReferenceAvailability) -> ModelReference {
    ModelReference {
        source: format!("/tmp/{source}.md"),
        source_id: document_id(source),
        source_digest: format!("digest-{source}"),
        source_kind: ReferenceSourceKind::Document,
        label: "label".into(),
        original_locator: format!("{target}.md"),
        locator_digest: id(&format!("locator-{target}")),
        target_id: document_id(target),
        canonical_identity: None,
        availability,
        relation: ReferenceRelation::Navigation,
        locator_truncated: false,
    }
}

/// A delivery event: the edges that reached the agent, plus the
/// eligible-edge census of the source they came from.
fn delivery(
    session: &str,
    timestamp: &str,
    references: Vec<ModelReference>,
    census: Vec<ReferenceSourceCensus>,
) -> SkillUsageEvent {
    let page = ModelPage {
        total: references.len(),
        delivered: references.len(),
        remaining: 0,
        next_cursor: None,
        references,
        sources: census,
    };
    SkillUsageEvent::reference_recommendation(
        Runtime::ClaudeCode,
        ObservedVia::Hook,
        &SessionId::normalize(session),
        timestamp,
        Trigger::DocumentRead,
        &page,
    )
}

/// A read event: the document that was actually opened.
fn read(session: &str, timestamp: &str, document: &str) -> SkillUsageEvent {
    SkillUsageEvent::document_read(
        Runtime::ClaudeCode,
        ObservedVia::Hook,
        &SessionId::normalize(session),
        timestamp,
        std::path::Path::new(&format!("/tmp/{document}.md")),
        Some(&id(&format!("content-{document}"))),
        Some("Read".into()),
    )
}

fn census(source: &str, eligible: usize) -> ReferenceSourceCensus {
    ReferenceSourceCensus {
        source_id: document_id(source),
        source_digest: format!("digest-{source}"),
        eligible_edges: eligible,
        distinct_locators: true,
        authored_occurrences: eligible,
        complete: true,
    }
}

fn report(events: Vec<SkillUsageEvent>) -> Value {
    let refs: Vec<&SkillUsageEvent> = events.iter().collect();
    skill_graph::measure::linkreach::link_reach(&refs)
}

fn reach(events: Vec<SkillUsageEvent>) -> Value {
    report(events)["reach"].clone()
}

fn eligibility(events: Vec<SkillUsageEvent>) -> Value {
    report(events)["eligibility"].clone()
}

#[test]
fn a_delivered_target_read_afterwards_counts_as_reached() {
    let out = reach(vec![
        delivery(
            "s1",
            "2026-01-01T00:00:00Z",
            vec![reference(
                "guide",
                "target",
                ReferenceAvailability::Available,
            )],
            vec![census("guide", 1)],
        ),
        read("s1", "2026-01-01T00:00:05Z", "target"),
    ]);
    assert_eq!(out["observable_delivered_targets"], 1);
    assert_eq!(out["not_previously_read_targets"], 1);
    assert_eq!(out["reached_after_delivery"], 1);
    assert_eq!(out["newly_reached_ratio_pct"], 100.0);
    assert_eq!(out["unobserved_targets"], 0);
    assert_eq!(out["time_to_first_read_ms"]["count"], 1);
    assert_eq!(out["time_to_first_read_ms"]["p50"], 5000);
}

#[test]
fn a_read_before_the_delivery_is_not_a_reach() {
    // The agent already had the document; the link told it nothing new.
    let out = reach(vec![
        read("s1", "2026-01-01T00:00:00Z", "target"),
        delivery(
            "s1",
            "2026-01-01T00:00:05Z",
            vec![reference(
                "guide",
                "target",
                ReferenceAvailability::Available,
            )],
            vec![census("guide", 1)],
        ),
    ]);
    assert_eq!(out["observable_delivered_targets"], 1);
    assert_eq!(out["previously_read_targets"], 1);
    assert_eq!(out["not_previously_read_targets"], 0);
    assert_eq!(out["reached_after_delivery"], 0);
    // A zero denominator is reported as null, not as 0%.
    assert_eq!(out["newly_reached_ratio_pct"], Value::Null);
}

#[test]
fn the_join_is_by_identity_and_not_by_name() {
    // Two different documents with similar names must never join.
    let out = reach(vec![
        delivery(
            "s1",
            "2026-01-01T00:00:00Z",
            vec![reference(
                "guide",
                "target",
                ReferenceAvailability::Available,
            )],
            vec![census("guide", 1)],
        ),
        read("s1", "2026-01-01T00:00:05Z", "other-target"),
    ]);
    assert_eq!(out["reached_after_delivery"], 0);
    assert_eq!(out["unobserved_targets"], 1);
    // The read matched no delivered target: it is reported as
    // unrelated, never as a failure of the link.
    assert_eq!(out["unrelated_reads"], 1);
}

#[test]
fn a_read_in_another_session_never_reaches_the_delivery() {
    let out = reach(vec![
        delivery(
            "s1",
            "2026-01-01T00:00:00Z",
            vec![reference(
                "guide",
                "target",
                ReferenceAvailability::Available,
            )],
            vec![census("guide", 1)],
        ),
        read("s2", "2026-01-01T00:00:05Z", "target"),
    ]);
    assert_eq!(out["reached_after_delivery"], 0);
    assert_eq!(out["unobserved_targets"], 1);
    // The union does not re-join across sessions either.
    let union = reach(vec![
        delivery(
            "s1",
            "2026-01-01T00:00:00Z",
            vec![reference(
                "guide",
                "target",
                ReferenceAvailability::Available,
            )],
            vec![census("guide", 1)],
        ),
        read("s2", "2026-01-01T00:00:05Z", "target"),
    ]);
    assert_eq!(union["reached_after_delivery"], 0);
}

#[test]
fn a_target_reached_through_two_sources_is_counted_once() {
    let out = reach(vec![
        delivery(
            "s1",
            "2026-01-01T00:00:00Z",
            vec![reference(
                "guide",
                "target",
                ReferenceAvailability::Available,
            )],
            vec![census("guide", 1)],
        ),
        delivery(
            "s1",
            "2026-01-01T00:00:01Z",
            vec![reference(
                "manual",
                "target",
                ReferenceAvailability::Available,
            )],
            vec![census("manual", 1)],
        ),
        read("s1", "2026-01-01T00:00:05Z", "target"),
    ]);
    assert_eq!(out["observable_delivered_targets"], 1);
    assert_eq!(out["reached_after_delivery"], 1);
    assert_eq!(out["multi_origin_targets"], 1);
    assert_eq!(out["sources_reaching_targets"], 2);
}

#[test]
fn a_later_origin_does_not_get_credit_for_an_earlier_read() {
    let out = reach(vec![
        delivery(
            "s1",
            "2026-01-01T00:00:00Z",
            vec![reference(
                "guide",
                "target",
                ReferenceAvailability::Available,
            )],
            vec![census("guide", 1)],
        ),
        read("s1", "2026-01-01T00:00:01Z", "target"),
        delivery(
            "s1",
            "2026-01-01T00:00:02Z",
            vec![reference(
                "manual",
                "target",
                ReferenceAvailability::Available,
            )],
            vec![census("manual", 1)],
        ),
    ]);
    assert_eq!(out["reached_after_delivery"], 1);
    assert_eq!(out["sources_reaching_targets"], 1);
}

#[test]
fn a_target_read_before_and_after_delivery_is_not_newly_reached() {
    let out = reach(vec![
        read("s1", "2026-01-01T00:00:00Z", "target"),
        delivery(
            "s1",
            "2026-01-01T00:00:01Z",
            vec![reference(
                "guide",
                "target",
                ReferenceAvailability::Available,
            )],
            vec![census("guide", 1)],
        ),
        read("s1", "2026-01-01T00:00:02Z", "target"),
    ]);
    assert_eq!(out["previously_read_targets"], 1);
    assert_eq!(out["reached_after_delivery"], 0);
    assert_eq!(out["newly_reached_ratio_pct"], Value::Null);
}

#[test]
fn an_external_or_unresolvable_target_is_not_observable() {
    let out = reach(vec![
        delivery(
            "s1",
            "2026-01-01T00:00:00Z",
            vec![
                reference("guide", "site", ReferenceAvailability::External),
                reference("guide", "gone", ReferenceAvailability::Unresolved),
            ],
            vec![census("guide", 2)],
        ),
        read("s1", "2026-01-01T00:00:05Z", "site"),
    ]);
    assert_eq!(out["observable_delivered_targets"], 0);
    assert_eq!(out["unobservable_targets"], 2);
    assert_eq!(out["reached_after_delivery"], 0);
}

#[test]
fn a_fragment_link_to_the_source_document_is_not_a_reach() {
    // The source's own identity is the target: reading the source
    // again does not show that a link was followed.
    let mut fragment = reference("guide", "elsewhere", ReferenceAvailability::InDocument);
    fragment.target_id = document_id("guide");
    let out = reach(vec![
        delivery(
            "s1",
            "2026-01-01T00:00:00Z",
            vec![fragment],
            vec![census("guide", 1)],
        ),
        read("s1", "2026-01-01T00:00:05Z", "guide"),
    ]);
    assert_eq!(out["in_document_anchors"], 1);
    assert_eq!(out["observable_delivered_targets"], 0);
    assert_eq!(out["reached_after_delivery"], 0);
}

#[test]
fn an_in_document_anchor_does_not_hide_reach_from_another_source() {
    let mut fragment = reference("target", "target", ReferenceAvailability::InDocument);
    fragment.locator_digest = "anchor".into();
    let out = reach(vec![
        delivery(
            "s1",
            "2026-01-01T00:00:00Z",
            vec![fragment],
            vec![census("target", 1)],
        ),
        delivery(
            "s1",
            "2026-01-01T00:00:01Z",
            vec![reference(
                "guide",
                "target",
                ReferenceAvailability::Available,
            )],
            vec![census("guide", 1)],
        ),
        read("s1", "2026-01-01T00:00:02Z", "target"),
    ]);
    assert_eq!(out["in_document_anchors"], 1);
    assert_eq!(out["reached_after_delivery"], 1);
    assert_eq!(out["sources_reaching_targets"], 1);
}

#[test]
fn the_eligible_census_is_the_denominator_not_the_delivered_set() {
    // The source authored ten edges; only three were delivered.
    let mut edges = Vec::new();
    for index in 0..3 {
        edges.push(reference(
            "guide",
            &format!("target-{index}"),
            ReferenceAvailability::Available,
        ));
    }
    let out = eligibility(vec![delivery(
        "s1",
        "2026-01-01T00:00:00Z",
        edges,
        vec![census("guide", 10)],
    )]);
    assert_eq!(out["status"], "complete");
    assert_eq!(out["eligible_unique_edges"], 10);
    assert_eq!(out["delivered_unique_edges"], 3);
    assert_eq!(out["delivery_completeness_pct"], 30.0);
}

#[test]
fn a_source_without_a_census_is_unknown_and_not_zero() {
    let out = eligibility(vec![delivery(
        "s1",
        "2026-01-01T00:00:00Z",
        vec![reference(
            "guide",
            "target",
            ReferenceAvailability::Available,
        )],
        Vec::new(),
    )]);
    assert_eq!(out["status"], "unknown");
    assert_eq!(out["sources_with_known_eligible"], 0);
    assert_eq!(out["sources_with_unknown_eligible"], 1);
    // The completeness ratio has no denominator: null, never 0%.
    assert_eq!(out["delivery_completeness_pct"], Value::Null);
}

#[test]
fn a_historic_event_without_the_census_leaves_the_eligibility_unknown() {
    // A v2 event carries no census. It must not be read as "the source
    // has no eligible edges".
    let mut event = delivery(
        "s1",
        "2026-01-01T00:00:00Z",
        vec![reference(
            "guide",
            "target",
            ReferenceAvailability::Available,
        )],
        vec![census("guide", 1)],
    );
    event.schema_version = 2;
    event
        .references
        .as_mut()
        .expect("references")
        .sources
        .clear();
    let out = eligibility(vec![event]);
    assert_eq!(out["status"], "unknown");
    assert_eq!(out["eligible_unique_edges"], 0);
    assert_eq!(out["delivery_completeness_pct"], Value::Null);
}

#[test]
fn a_historic_delivery_cannot_borrow_the_current_revision_census() {
    let mut historic = delivery(
        "s1",
        "2026-01-01T00:00:01Z",
        vec![reference(
            "guide",
            "old-target",
            ReferenceAvailability::Available,
        )],
        Vec::new(),
    );
    historic.schema_version = 2;
    let historic_page = historic.references.as_mut().unwrap();
    historic_page.distinct_locators = false;
    for edge in &mut historic_page.edges {
        edge.source_digest = None;
        edge.locator_digest = None;
    }
    let current = delivery(
        "s1",
        "2026-01-01T00:00:00Z",
        vec![reference(
            "guide",
            "current-target",
            ReferenceAvailability::Available,
        )],
        vec![census("guide", 2)],
    );
    let out = eligibility(vec![current, historic]);
    assert_eq!(out["status"], "partial", "{out}");
    assert_eq!(out["delivered_unique_edges"], 1);
    assert_eq!(out["eligible_unique_edges"], 2);
    assert_eq!(out["delivery_completeness_pct"], 50.0);
}

#[test]
fn distinct_source_revisions_have_distinct_eligibility_denominators() {
    let first = census("guide", 2);
    let second = ReferenceSourceCensus {
        source_digest: "second-revision".into(),
        ..census("guide", 4)
    };
    let mut next_edge = reference("guide", "target", ReferenceAvailability::Available);
    next_edge.source_digest = second.source_digest.clone();
    let out = eligibility(vec![
        delivery(
            "s1",
            "2026-01-01T00:00:00Z",
            vec![reference(
                "guide",
                "target",
                ReferenceAvailability::Available,
            )],
            vec![first],
        ),
        delivery(
            "s1",
            "2026-01-01T00:00:01Z",
            vec![next_edge.clone()],
            vec![second.clone()],
        ),
        delivery("s1", "2026-01-01T00:00:02Z", vec![next_edge], vec![second]),
    ]);
    assert_eq!(out["status"], "complete", "{out}");
    assert_eq!(out["delivered_unique_edges"], 2);
    assert_eq!(out["eligible_unique_edges"], 6);
    assert_eq!(out["delivery_completeness_pct"], 33.333);
}

#[test]
fn a_repeated_edge_is_counted_once_and_the_repeat_is_visible() {
    let out = report(vec![
        delivery(
            "s1",
            "2026-01-01T00:00:00Z",
            vec![reference(
                "guide",
                "target",
                ReferenceAvailability::Available,
            )],
            vec![census("guide", 1)],
        ),
        delivery(
            "s1",
            "2026-01-01T00:00:10Z",
            vec![reference(
                "guide",
                "target",
                ReferenceAvailability::Available,
            )],
            vec![census("guide", 1)],
        ),
    ]);
    assert_eq!(out["delivery"]["edge_occurrences"], 2);
    assert_eq!(out["delivery"]["unique_edges"], 1);
    assert_eq!(out["delivery"]["duplicate_edge_occurrences"], 1);
}

#[test]
fn an_ordinary_document_and_an_ordinary_skill_are_measured_alike() {
    let mut skill_edge = reference("skill", "target", ReferenceAvailability::Available);
    skill_edge.source_kind = ReferenceSourceKind::Skill;
    let out = reach(vec![
        delivery(
            "s1",
            "2026-01-01T00:00:00Z",
            vec![skill_edge],
            vec![census("skill", 1)],
        ),
        read("s1", "2026-01-01T00:00:05Z", "target"),
    ]);
    assert_eq!(out["reached_after_delivery"], 1);
    assert_eq!(out["newly_reached_ratio_pct"], 100.0);
    assert_eq!(out["sources_reaching_by_kind"]["skill"], 1);
    assert_eq!(out["reached_by_kind"]["document"], 1);
}

#[test]
fn a_truncated_edge_list_is_reported_as_truncated() {
    // The event recorded fewer edges than the delivery claimed.
    let mut event = delivery(
        "s1",
        "2026-01-01T00:00:00Z",
        vec![reference(
            "guide",
            "target",
            ReferenceAvailability::Available,
        )],
        vec![census("guide", 5)],
    );
    {
        let page = event.references.as_mut().expect("references");
        page.delivered = 5;
    }
    let out = report(vec![event]);
    assert_eq!(out["delivery"]["edge_records_observed"], 1);
    assert_eq!(out["delivery"]["edge_records_delivered"], 5);
    assert_eq!(out["delivery"]["edge_records_truncated"], true);
}

#[test]
fn the_link_effect_is_separate_from_the_skill_funnel() {
    // A skill that was recommended and loaded is the skill funnel's
    // subject; it says nothing about whether a link was reached.
    let events = vec![delivery(
        "s1",
        "2026-01-01T00:00:00Z",
        vec![reference(
            "guide",
            "target",
            ReferenceAvailability::Available,
        )],
        vec![census("guide", 1)],
    )];
    let summary = skill_graph::observe::summary(&skill_graph::observe::Observation {
        events: events.into_iter().collect(),
        ..Default::default()
    });
    assert!(summary["link_effect"].is_object());
    assert!(
        summary["skill_funnel_scope"]
            .as_str()
            .expect("scope")
            .contains("not the standard-link effect")
    );
}

#[test]
fn the_event_contract_carries_the_census_and_the_page_reports_it() {
    let page = ModelPage {
        references: Vec::new(),
        total: 0,
        delivered: 0,
        remaining: 0,
        next_cursor: None,
        sources: vec![census("guide", 4)],
    };
    let event = SkillUsageEvent::reference_recommendation(
        Runtime::Opencode,
        ObservedVia::Plugin,
        &SessionId::normalize("s1"),
        "2026-01-01T00:00:00Z",
        Trigger::DocumentRead,
        &page,
    );
    let value = serde_json::to_value(&event).expect("event json");
    let census = &value["references"]["sources"];
    assert_eq!(census.as_array().map(Vec::len), Some(1));
    assert_eq!(census[0]["eligible_edges"], 4);
    assert_eq!(census[0]["complete"], true);
    // The census carries identities and counts only: no path, no
    // locator, no label.
    let text = serde_json::to_string(&value).expect("json");
    assert!(!text.contains("/tmp/"));
    assert!(!text.contains("label"));
    assert!(event.kind == EventKind::ReferenceRecommendation);
}
