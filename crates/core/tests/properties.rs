//! Property tests, optional (not in CI): random diagrams must come back the same after being
//! written and read in each format.
//!
//! ```bash
//! cargo test -p bpmn-craft-core --release --test properties -- --ignored
//! PROPTEST_CASES=5000 cargo test -p bpmn-craft-core --release --test properties -- --ignored
//! ```
//!
//! A failure prints the smallest diagram that still fails, and proptest keeps its seed in
//! `crates/core/tests/properties.proptest-regressions` so the next run tries it first.

use bpmn_craft_core::{Diagram, Flow, Kind, Lane, Node, Pool, Trigger, bpmn, excalidraw, mermaid, n8n};
use proptest::prelude::*;

/// Flow nodes that stand on their own: no boundary events (they need an activity) and no
/// artifacts (they are linked by associations, not flows).
const KINDS: &[Kind] = &[
    Kind::StartEvent,
    Kind::EndEvent,
    Kind::IntermediateThrowEvent,
    Kind::IntermediateCatchEvent,
    Kind::Task,
    Kind::UserTask,
    Kind::ServiceTask,
    Kind::ScriptTask,
    Kind::ManualTask,
    Kind::SendTask,
    Kind::ReceiveTask,
    Kind::BusinessRuleTask,
    Kind::CallActivity,
    Kind::SubProcess,
    Kind::Transaction,
    Kind::AdHocSubProcess,
    Kind::ExclusiveGateway,
    Kind::ParallelGateway,
    Kind::InclusiveGateway,
    Kind::EventBasedGateway,
    Kind::ComplexGateway,
];

/// Names with what tends to break writers: XML and Mermaid specials, quotes, accents, line breaks.
fn name() -> impl Strategy<Value = String> {
    "[a-zA-Z0-9 áéñü¿?&<>\"'|()\\[\\]{}#;:\\n-]{0,14}".prop_map(|s| s.trim().to_string())
}

/// A process: nodes, sequence flows between them, and maybe a pool with lanes.
fn diagram() -> impl Strategy<Value = Diagram> {
    let nodes = prop::collection::vec((prop::sample::select(KINDS), name(), any::<prop::sample::Index>()), 1..10);
    (nodes, prop::collection::vec((any::<prop::sample::Index>(), any::<prop::sample::Index>(), name()), 0..14), 0..3usize).prop_map(
        |(nodes, flows, lanes)| {
            let mut d = Diagram { name: "P".into(), ..Default::default() };
            for (i, (kind, name, pick)) in nodes.into_iter().enumerate() {
                let mut n = Node::new(format!("n{i}"), kind, name);
                // One of the triggers the standard allows on that kind, or none.
                let fits: Vec<Trigger> = Trigger::ALL.into_iter().filter(|t| t.fits(kind) && !t.is_multiple()).collect();
                if kind.is_event() && !fits.is_empty() && pick.index(2) == 0 {
                    n.event = Some(*pick.get(&fits));
                }
                d.nodes.push(n);
            }
            if lanes > 0 {
                d.pools.push(Pool { id: "pool".into(), name: "Pool".into(), ..Default::default() });
                for l in 0..lanes {
                    d.lanes.push(Lane { id: format!("lane{l}"), name: format!("Lane {l}"), pool: "pool".into(), ..Default::default() });
                }
                for (i, n) in d.nodes.iter_mut().enumerate() {
                    n.pool = Some("pool".into());
                    n.lane = Some(format!("lane{}", i % lanes));
                }
            }
            let count = d.nodes.len();
            for (i, (a, b, name)) in flows.into_iter().enumerate() {
                let (a, b) = (a.index(count), b.index(count));
                if a == b || d.flows.iter().any(|f| f.source == format!("n{a}") && f.target == format!("n{b}")) {
                    continue;
                }
                d.flows.push(Flow { id: format!("f{i}"), source: format!("n{a}"), target: format!("n{b}"), name, ..Default::default() });
            }
            d
        },
    )
}

/// What a diagram means, without positions or sizes. Mermaid has no ids for its arrows,
/// so `flow_ids` is off for it.
fn meaning(d: &Diagram, flow_ids: bool) -> Vec<String> {
    let mut v: Vec<String> = d.nodes.iter().map(|n| format!("{} {} {:?} {:?} {:?}", n.id, n.kind.tag(), n.name, n.event, n.lane)).collect();
    v.extend(d.flows.iter().map(|f| format!("{} {} {} {:?}", if flow_ids { &f.id } else { "" }, f.source, f.target, f.name)));
    v.extend(d.lanes.iter().map(|l| format!("lane {} {:?} {}", l.id, l.name, l.pool)));
    v.sort();
    v
}

/// Written, read back, and written again: the same meaning, and the second write is the first.
fn round_trip(
    d: &Diagram,
    write: fn(&Diagram) -> String,
    parse: fn(&str) -> anyhow::Result<Diagram>,
    flow_ids: bool,
) -> Result<(), TestCaseError> {
    let meaning = |d: &Diagram| meaning(d, flow_ids);
    let first = write(d);
    let back = parse(&first).map_err(|e| TestCaseError::fail(format!("no se lee lo escrito: {e:#}\n{first}")))?;
    prop_assert_eq!(meaning(d), meaning(&back), "{}", first);
    let again = parse(&write(&back)).map_err(|e| TestCaseError::fail(format!("{e:#}")))?;
    prop_assert_eq!(meaning(&back), meaning(&again));
    Ok(())
}

proptest! {
    #[test]
    #[ignore = "opcional: cargo test -p bpmn-craft-core --release --test properties -- --ignored"]
    fn bpmn_round_trip(d in diagram()) {
        round_trip(&d, bpmn::write, bpmn::parse, true)?;
    }

    #[test]
    #[ignore = "opcional"]
    fn mermaid_round_trip(d in diagram()) {
        round_trip(&d, mermaid::write, mermaid::parse, false)?;
    }

    #[test]
    #[ignore = "opcional"]
    fn excalidraw_round_trip(d in diagram()) {
        round_trip(&d, excalidraw::write, excalidraw::parse, true)?;
    }

    #[test]
    #[ignore = "opcional"]
    fn n8n_round_trip(d in diagram()) {
        round_trip(&d, n8n::write, n8n::parse, true)?;
    }

    /// Any text at all: reading never panics, in any format.
    #[test]
    #[ignore = "opcional"]
    fn any_text_reads_without_panicking(text in ".{0,400}") {
        let _ = bpmn::parse_partial(&text);
        let _ = mermaid::parse_checked(&text);
        let _ = excalidraw::parse(&text);
        let _ = n8n::parse(&text);
    }
}
