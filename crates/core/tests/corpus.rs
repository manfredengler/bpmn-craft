//! Compatibility report over a folder of real `.bpmn` files, such as the OMG interchange test
//! suite (https://github.com/bpmn-miwg/bpmn-miwg-test-suite):
//!
//!     BPMN_CORPUS=path/to/suite cargo test -p bpmn-craft-core --test corpus -- --ignored --nocapture
//!
//! For each file: does it open, what does it hold that the model drops, is it valid, and does
//! writing and reading it back keep every element and flow.
//!
//! With `BPMN_FLOOR=1` it fails when a count falls below `FLOOR`, measured on the suite at
//! commit `4d7d9ffd33387613bf865d791c84c0c67ced03a3` (the one the CI checks out).

use bpmn_craft_core::{Diagram, bpmn};
use quick_xml::NsReader;
use quick_xml::events::Event;
use quick_xml::name::ResolveResult;

/// The first element or attribute in `xml` whose prefix no namespace declares.
fn unbound_prefix(xml: &str) -> Option<String> {
    let mut r = NsReader::from_str(xml);
    loop {
        match r.read_resolved_event() {
            Ok((ResolveResult::Unknown(p), _)) => return Some(String::from_utf8_lossy(&p).into_owned()),
            Ok((_, Event::Start(e) | Event::Empty(e))) => {
                for a in e.attributes().flatten() {
                    if let (ResolveResult::Unknown(p), _) = r.resolver().resolve_attribute(a.key) {
                        return Some(String::from_utf8_lossy(&p).into_owned());
                    }
                }
            }
            Ok((_, Event::Eof)) => return None,
            Err(e) => return Some(format!("XML: {e}")),
            _ => {}
        }
    }
}
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            files(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("bpmn")) {
            out.push(p);
        }
    }
}

fn meaning(d: &Diagram) -> Vec<String> {
    let mut v: Vec<String> = d
        .nodes
        .iter()
        .map(|n| {
            format!("{} {} {:?} {:?} {:?} {} {} {:?}", n.id, n.kind.tag(), n.event, n.parent, n.lane, n.name, n.extras().join(" "), n.raw)
        })
        .collect();
    v.extend(d.flows.iter().map(|f| format!("{} {} {} {} {} {:?}", f.source, f.target, f.message, f.condition, f.default, f.raw)));
    v.extend(d.lanes.iter().map(|l| format!("lane {} {} {:?} {:?} {:?}", l.id, l.name, l.pool, l.parent, l.raw)));
    v.extend(d.pools.iter().map(|p| format!("pool {} {:?}", p.id, p.raw)));
    v.push(format!("root {:?} {:?}", d.raw, d.process));
    v.sort();
    v
}

/// BPMN 2.0.2 elements, so what is left in `unsupported` can be told apart from vendor extensions.
const STANDARD: &[&str] = &[
    "ioSpecification",
    "inputSet",
    "outputSet",
    "dataInput",
    "dataOutput",
    "dataInputRefs",
    "dataOutputRefs",
    "message",
    "itemDefinition",
    "dataStore",
    "property",
    "resourceRef",
    "resource",
    "potentialOwner",
    "performer",
    "humanPerformer",
    "resourceAssignmentExpression",
    "resourceParameter",
    "resourceParameterBinding",
    "import",
    "error",
    "escalation",
    "signal",
    "interface",
    "operation",
    "inMessageRef",
    "outMessageRef",
    "operationRef",
    "dataState",
    "correlationKey",
    "correlationProperty",
    "correlationPropertyRetrievalExpression",
    "correlationSubscription",
    "messagePath",
    "conversation",
    "subConversation",
    "callConversation",
    "conversationLink",
    "conversationAssociation",
    "choreography",
    "choreographyTask",
    "subChoreography",
    "callChoreography",
    "participantMultiplicity",
    "partnerRole",
    "partnerEntity",
    "participantAssociation",
    "messageFlowAssociation",
    "globalTask",
    "globalUserTask",
    "globalScriptTask",
    "globalManualTask",
    "globalBusinessRuleTask",
    "inputDataItem",
    "outputDataItem",
    "loopCardinality",
    "completionCondition",
    "loopDataInputRef",
    "loopDataOutputRef",
    "complexBehaviorDefinition",
    "loopCondition",
    "assignment",
    "from",
    "to",
    "transformation",
    "script",
    "rendering",
    "relationship",
    "documentation",
    "extension",
    "eventDefinitionRef",
    "activationCondition",
    "category",
    "auditing",
    "monitoring",
    "lanes",
];

fn tag_of(xml: &str, id: &str) -> String {
    let Some(at) = xml.find(&format!("id=\"{id}\"")) else { return "<?>".into() };
    let open = xml[..at].rfind('<').unwrap_or(0);
    let name = xml[open + 1..at].split_whitespace().next().unwrap_or("");
    format!("<{}>", name.rsplit(':').next().unwrap_or(name))
}

fn bump(m: &mut BTreeMap<String, usize>, k: impl Into<String>) {
    *m.entry(k.into()).or_default() += 1;
}

fn top(title: &str, m: &BTreeMap<String, usize>, n: usize) {
    let mut v: Vec<_> = m.iter().collect();
    v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    println!("\n{title} ({} distintos)", m.len());
    for (k, c) in v.into_iter().take(n) {
        println!("  {c:5}  {k}");
    }
}

/// The least each count may be on the pinned suite: raise them when the reader gets better.
const FLOOR: [(&str, usize); 4] =
    [("abren", 1010), ("sin nada que se pierda", 977), ("sin errores", 919), ("iguales tras guardar y leer", 944)];

#[test]
#[ignore = "needs BPMN_CORPUS"]
fn corpus_report() {
    let Ok(root) = std::env::var("BPMN_CORPUS") else { return };
    let mut all = vec![];
    files(Path::new(&root), &mut all);
    all.sort();
    let (mut opened, mut clean, mut valid, mut stable, mut vendor_only, mut spotless) = (0, 0, 0, 0, 0, 0);
    let (mut errors, mut dropped, mut issues, mut drift) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    let mut unbound = BTreeMap::new();
    let mut by_tool: BTreeMap<String, [usize; 2]> = BTreeMap::new();
    let only = std::env::var("BPMN_ONLY").ok();
    for p in all.iter().filter(|p| only.as_ref().is_none_or(|o| p.to_string_lossy().contains(o.as_str()))) {
        let tool = p.strip_prefix(&root).unwrap().components().next().unwrap().as_os_str().to_string_lossy().into_owned();
        let e = by_tool.entry(tool).or_default();
        e[0] += 1;
        let text = match std::fs::read(p) {
            Ok(b) => String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string(),
            Err(err) => {
                bump(&mut errors, format!("no se lee: {err}"));
                continue;
            }
        };
        let d = match bpmn::parse(&text) {
            Ok(d) => d,
            Err(err) => {
                let msg = err.to_string();
                bump(&mut errors, msg.chars().take(90).collect::<String>());
                continue;
            }
        };
        opened += 1;
        if d.unsupported.is_empty() {
            clean += 1;
            e[1] += 1;
        }
        for t in &d.unsupported {
            bump(&mut dropped, t.clone());
        }
        if !d.unsupported.is_empty() && d.unsupported.iter().all(|t| !STANDARD.contains(&t.as_str())) {
            vendor_only += 1;
        }
        // Valid: nothing wrongly written. Warnings (unfinished, advised) are counted apart.
        let all_issues = d.check();
        if all_issues.iter().all(|i| i.severity == bpmn_craft_core::Severity::Warning) {
            valid += 1;
        }
        if all_issues.is_empty() {
            spotless += 1;
        }
        for i in all_issues.iter().filter(|i| i.severity == bpmn_craft_core::Severity::Error).map(|i| i.es.clone()) {
            // Group by the rule, not by the element names in the message.
            // Each quoted id becomes the XML element it names, so rules group by what they hit.
            let rule: String =
                i.split('`').enumerate().map(|(k, part)| if k % 2 == 1 { tag_of(&text, part) } else { part.to_string() }).collect();
            if std::env::var("BPMN_WHY").is_ok_and(|w| rule.contains(&w)) {
                println!("WHY {} :: {i}", p.display());
            }
            bump(&mut issues, rule);
        }
        let written = bpmn::write(&d);
        if let Some(prefix) = unbound_prefix(&written) {
            bump(&mut unbound, format!("{}: {prefix}", p.file_name().unwrap().to_string_lossy()));
        }
        match bpmn::parse(&written) {
            Ok(back) if meaning(&back) == meaning(&d) => stable += 1,
            Ok(back) => {
                let (a, b) = (meaning(&d), meaning(&back));
                if only.is_some() {
                    println!(
                        "{}\n  antes: {:?}\n  después: {:?}",
                        p.display(),
                        a.iter().filter(|x| !b.contains(x)).collect::<Vec<_>>(),
                        b.iter().filter(|x| !a.contains(x)).collect::<Vec<_>>()
                    );
                }
                let first = a.iter().find(|x| !b.contains(x)).or(b.iter().find(|x| !a.contains(x))).cloned().unwrap_or_default();
                bump(&mut drift, format!("{}: {first}", p.file_name().unwrap().to_string_lossy()));
            }
            Err(err) => bump(&mut drift, format!("{}: no se relee: {err}", p.file_name().unwrap().to_string_lossy())),
        }
    }
    let n = all.len();
    println!("\n{n} archivos .bpmn");
    println!("  abren:                       {opened}");
    println!("  sin nada que se pierda:      {clean}");
    println!("  solo pierden extensiones:    {vendor_only}");
    println!("  sin errores:                 {valid}");
    println!("  sin errores ni advertencias: {spotless}");
    println!("  iguales tras guardar y leer: {stable}");
    top("No abren", &errors, 15);
    top("Lo que el modelo no guarda (archivos)", &dropped, 40);
    top("Errores de validación", &issues, 25);
    top("Cambian al guardar y leer", &drift, 25);
    top("Guardados con un prefijo sin declarar", &unbound, 25);
    println!("\nPor herramienta: archivos, sin pérdida");
    for (t, [a, b]) in by_tool {
        println!("  {a:4} {b:4}  {t}");
    }
    if std::env::var("BPMN_FLOOR").is_ok() {
        let got = [("abren", opened), ("sin nada que se pierda", clean), ("sin errores", valid), ("iguales tras guardar y leer", stable)];
        for ((name, floor), (_, n)) in FLOOR.iter().zip(got) {
            assert!(n >= *floor, "{name}: {n}, menos que el piso de {floor}");
        }
        assert!(unbound.is_empty(), "archivos guardados con prefijos sin declarar: {unbound:?}");
    }
}
