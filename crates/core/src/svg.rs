//! SVG export: the same shapes the desktop editor draws, pools and lanes included.

use crate::{Diagram, Kind};

/// Flows in their own colour, apart from the outlines of boxes, pools and lanes.
const FLOW: &str = "#0e7490";
/// Outlines: soft graphite, never pure black. Pools and lanes lighter still, with a tinted header.
const LINE: [u8; 3] = [63, 63, 70];
const RULE: &str = "#cfcfcb";
const HEADER: &str = "#f1f1ef";

/// The colour family of each kind, as many modelers use them (and the desktop editor too): start
/// green, end red, intermediate amber, tasks blue, subprocesses violet, gateways yellow, data teal.
pub fn kind_color(k: Kind) -> [u8; 3] {
    match k {
        Kind::StartEvent => [22, 163, 74],
        Kind::EndEvent => [220, 38, 38],
        Kind::IntermediateThrowEvent | Kind::IntermediateCatchEvent | Kind::BoundaryEvent => [217, 119, 6],
        k if k.is_subprocess() || k == Kind::CallActivity => [124, 58, 237],
        Kind::DataObject | Kind::DataStore => [13, 148, 136],
        Kind::TextAnnotation | Kind::Group => [120, 113, 108],
        k if k.is_gateway() => [202, 138, 4],
        _ => [37, 99, 235],
    }
}

fn mix(a: [u8; 3], b: [u8; 3], t: f64) -> String {
    let c = |i: usize| (f64::from(a[i]) + (f64::from(b[i]) - f64::from(a[i])) * t).round() as u8;
    format!("#{:02x}{:02x}{:02x}", c(0), c(1), c(2))
}

fn esc(s: &str) -> String {
    quick_xml::escape::escape(s).into_owned()
}

pub fn write(d: &Diagram) -> String {
    write_with(d, None)
}

/// With `font` first in the `font-family` list (the editor's chosen font), else the system's.
pub fn write_with(d: &Diagram, font: Option<&str>) -> String {
    let family = match font {
        Some(f) => format!("'{}', system-ui, sans-serif", esc(&f.replace('\'', ""))),
        None => "system-ui, sans-serif".into(),
    };
    let (mut maxx, mut maxy) = (0.0f64, 0.0f64);
    let mut body = String::new();
    let boxes = d.containers();
    for (id, r) in boxes.pools.iter().chain(&boxes.lanes) {
        maxx = maxx.max(r.right() + 40.0);
        maxy = maxy.max(r.bottom() + 40.0);
        let name = d.lane(id).map(|l| l.name.as_str()).or_else(|| d.pool(id).map(|p| p.name.as_str())).unwrap_or_default();
        body += &format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"{RULE}\"/>\n<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{HEADER}\" stroke=\"{RULE}\"/>\n",
            r.x,
            r.y,
            r.w,
            r.h,
            r.x,
            r.y,
            crate::geom::HEADER,
            r.h
        );
        let (cx, cy) = (r.x + crate::geom::HEADER / 2.0 + 4.0, r.y + r.h / 2.0);
        body += &format!(
            "<text x=\"{cx}\" y=\"{cy}\" font-size=\"12\" text-anchor=\"middle\" transform=\"rotate(-90 {cx} {cy})\">{}</text>\n",
            esc(name)
        );
    }
    let routed: Vec<(&crate::Flow, Vec<(f64, f64)>)> = d.flows.iter().filter_map(|f| Some((f, d.route_with(f, &boxes)?))).collect();
    let hopped = crate::geom::hops(&routed.iter().map(|(_, r)| r.clone()).collect::<Vec<_>>(), 5.0);
    for ((f, _), pts) in routed.iter().zip(hopped) {
        let p: Vec<String> = pts.iter().map(|(x, y)| format!("{x},{y}")).collect();
        let style = if f.association {
            match f.direction {
                Some(crate::Direction::One) => " stroke-dasharray=\"2 4\" marker-end=\"url(#open)\"",
                Some(crate::Direction::Both) => " stroke-dasharray=\"2 4\" marker-start=\"url(#open)\" marker-end=\"url(#open)\"",
                None => " stroke-dasharray=\"2 4\"",
            }
        } else if f.message {
            " stroke-dasharray=\"6 4\" marker-end=\"url(#arrow)\""
        } else {
            " marker-end=\"url(#arrow)\""
        };
        body += &format!("<polyline points=\"{}\" fill=\"none\" stroke=\"{FLOW}\" stroke-width=\"1.3\"{style}/>\n", p.join(" "));
        if f.default && pts.len() > 1 {
            // A short slash across the start of the flow.
            let ((ax, ay), (bx, by)) = (pts[0], pts[1]);
            let len = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt().max(1.0);
            let (ux, uy) = ((bx - ax) / len, (by - ay) / len);
            let (mx, my) = (ax + ux * 10.0, ay + uy * 10.0);
            body += &format!(
                "<path d=\"M{} {}L{} {}\" stroke=\"{FLOW}\" stroke-width=\"1.5\"/>\n",
                mx - uy * 6.0 - ux * 4.0,
                my + ux * 6.0 - uy * 4.0,
                mx + uy * 6.0 + ux * 4.0,
                my - ux * 6.0 + uy * 4.0
            );
        }
        if !f.name.is_empty() {
            let m = pts.len() / 2;
            let ((ax, ay), (bx, by)) = (pts[m - 1], pts[m]);
            // On a plate of the background, so the line never runs through the words.
            body += &format!(
                "<text x=\"{}\" y=\"{}\" font-size=\"11\" text-anchor=\"middle\" stroke=\"#fff\" stroke-width=\"4\" paint-order=\"stroke\">{}</text>\n",
                (ax + bx) / 2.0 + 4.0,
                (ay + by) / 2.0 - 6.0,
                esc(&f.name)
            );
        }
    }
    // Groups behind, outer subprocesses before their children, boundary events over their activity.
    for n in d.draw_order().into_iter().map(|i| &d.nodes[i]) {
        let r = d.rect(n);
        let (x, y, w, h) = (r.x, r.y, r.w, r.h);
        let (cx, cy) = r.center();
        let expanded = d.is_expanded(&n.id);
        maxx = maxx.max(x + w + 60.0);
        maxy = maxy.max(y + h + 40.0);
        let k = n.kind;
        body += &shape(n, r, expanded);
        if !n.name.is_empty() {
            if expanded || k == Kind::Group {
                body += &format!("<text x=\"{}\" y=\"{}\" font-size=\"12\">{}</text>\n", x + 8.0, y + 18.0, esc(&n.name));
            } else {
                let below = k.is_event() || k.is_gateway() || matches!(k, Kind::DataObject | Kind::DataStore);
                let (lx, ly, anchor) = match k {
                    Kind::TextAnnotation => (x + 6.0, cy + 4.0, "start"),
                    _ if below => (cx, y + h + 14.0, "middle"),
                    _ => (cx, cy + 4.0, "middle"),
                };
                body += &format!("<text x=\"{lx}\" y=\"{ly}\" font-size=\"12\" text-anchor=\"{anchor}\">{}</text>\n", esc(&n.name));
            }
        }
        if !n.state.is_empty() {
            let ly = y + h + if n.name.is_empty() { 14.0 } else { 28.0 };
            body += &format!("<text x=\"{cx}\" y=\"{ly}\" font-size=\"11\" text-anchor=\"middle\">[{}]</text>\n", esc(&n.state));
        }
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{maxx}\" height=\"{maxy}\" viewBox=\"0 0 {maxx} {maxy}\" font-family=\"{family}\">\n\
<style>text{{fill:#27272a}}</style>\n\
<defs><filter id=\"lift\" x=\"-20%\" y=\"-20%\" width=\"140%\" height=\"150%\"><feDropShadow dx=\"0\" dy=\"2\" stdDeviation=\"3\" flood-color=\"#000\" flood-opacity=\"0.1\"/></filter><marker id=\"arrow\" viewBox=\"0 0 10 10\" refX=\"10\" refY=\"5\" markerWidth=\"8\" markerHeight=\"8\" orient=\"auto\"><path d=\"M0,0L10,5L0,10z\" fill=\"#0e7490\"/></marker>\
<marker id=\"open\" viewBox=\"0 0 10 10\" refX=\"10\" refY=\"5\" markerWidth=\"8\" markerHeight=\"8\" orient=\"auto-start-reverse\"><path d=\"M0,0L10,5L0,10\" fill=\"none\" stroke=\"#0e7490\" stroke-width=\"1.5\"/></marker></defs>\n\
<rect width=\"100%\" height=\"100%\" fill=\"#fff\"/>\n{body}</svg>\n"
    )
}

/// The outline and marker of one node, without its label, in its kind's colours.
fn shape(n: &crate::Node, r: crate::Rect, expanded: bool) -> String {
    let k = n.kind;
    let plain = matches!(k, Kind::TextAnnotation | Kind::Group);
    let (line, fill) =
        if plain { (mix(LINE, LINE, 0.0), "#fff".into()) } else { (mix(LINE, kind_color(k), 0.5), mix([255; 3], kind_color(k), 0.1)) };
    // Drawn with placeholder colours (#222 outline, #fff fill), coloured here in one place.
    let lift = if !expanded && (k.is_event() || k.is_activity()) { " filter=\"url(#lift)\"" } else { "" };
    outline(n, r, expanded).replacen("/>", &format!("{lift}/>"), 1).replace("#222", &line).replace("#fff", &fill)
}

fn outline(n: &crate::Node, r: crate::Rect, expanded: bool) -> String {
    let mut body = String::new();
    let (x, y, w, h) = (r.x, r.y, r.w, r.h);
    let (cx, cy) = r.center();
    let k = n.kind;
    if k == Kind::DataObject {
        body += &format!(
            "<path d=\"M{x} {y}H{}L{} {}V{}H{x}Z M{} {y}V{}H{}\" fill=\"#fff\" stroke=\"#222\" stroke-width=\"1.5\"/>\n",
            x + w - 10.0,
            x + w,
            y + 10.0,
            y + h,
            x + w - 10.0,
            y + 10.0,
            x + w
        );
        if let Some(io) = n.io {
            // A process input: a hollow arrow; an output: a filled one.
            let fill = if io == crate::Io::Input { "#fff" } else { "#222" };
            let (ax, ay) = (x + 5.0, y + 5.0);
            body +=
                &format!("<path d=\"M{ax} {}h6v-3l6 6l-6 6v-3h-6Z\" fill=\"{fill}\" stroke=\"#222\" stroke-width=\"1.2\"/>\n", ay + 3.0);
        }
        if n.collection {
            let (bx, by) = (cx - 6.0, y + h - 14.0);
            body += &format!("<path d=\"M{bx} {by}v10M{} {by}v10M{} {by}v10\" stroke=\"#222\" stroke-width=\"2\"/>\n", bx + 6.0, bx + 12.0);
        }
    } else if k == Kind::DataStore {
        let (rx, ry) = (w / 2.0, 7.0);
        body += &format!(
            "<path d=\"M{x} {}V{}A{rx} {ry} 0 0 0 {} {}V{}A{rx} {ry} 0 0 0 {x} {}Z\" fill=\"#fff\" stroke=\"#222\" stroke-width=\"1.5\"/>\n",
            y + ry,
            y + h - ry,
            x + w,
            y + h - ry,
            y + ry,
            y + ry
        );
        body += &format!(
            "<path d=\"M{x} {}A{rx} {ry} 0 0 0 {} {}\" fill=\"none\" stroke=\"#222\" stroke-width=\"1.5\"/>\n",
            y + ry,
            x + w,
            y + ry
        );
    } else if k == Kind::TextAnnotation {
        body += &format!("<path d=\"M{} {y}H{x}V{}H{}\" fill=\"none\" stroke=\"#222\" stroke-width=\"1.5\"/>\n", x + 12.0, y + h, x + 12.0);
    } else if k == Kind::Group {
        body += &format!(
            "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"10\" fill=\"none\" stroke=\"#222\" stroke-width=\"1.5\" stroke-dasharray=\"8 4 2 4\"/>\n"
        );
    } else if k.is_event() {
        let sw = if k == Kind::EndEvent { 3.5 } else { 1.5 };
        let dash = if n.interrupting { "" } else { " stroke-dasharray=\"5 3\"" };
        body += &format!("<circle cx=\"{cx}\" cy=\"{cy}\" r=\"18\" fill=\"#fff\" stroke=\"#222\" stroke-width=\"{sw}\"{dash}/>\n");
        if matches!(k, Kind::IntermediateThrowEvent | Kind::IntermediateCatchEvent | Kind::BoundaryEvent) {
            body += &format!("<circle cx=\"{cx}\" cy=\"{cy}\" r=\"15\" fill=\"none\" stroke=\"#222\" stroke-width=\"1.5\"{dash}/>\n");
        }
        if n.event == Some(crate::Trigger::Terminate) {
            body += &format!("<circle cx=\"{cx}\" cy=\"{cy}\" r=\"11\" fill=\"#222\"/>\n");
        } else if let Some(t) = n.event {
            let throws = matches!(k, Kind::IntermediateThrowEvent | Kind::EndEvent);
            body += &icon(t.marker(), throws, cx, cy, 18.0);
        }
    } else if k.is_gateway() {
        body += &format!(
            "<polygon points=\"{cx},{y} {},{cy} {cx},{} {x},{cy}\" fill=\"#fff\" stroke=\"#222\" stroke-width=\"1.5\"/>\n",
            x + w,
            y + h
        );
        let (x_mark, plus) = (
            format!("M{} {}L{} {}M{} {}L{} {}", cx - 8.0, cy - 8.0, cx + 8.0, cy + 8.0, cx + 8.0, cy - 8.0, cx - 8.0, cy + 8.0),
            format!("M{cx} {}V{}M{} {cy}H{}", cy - 11.0, cy + 11.0, cx - 11.0, cx + 11.0),
        );
        body += &match k {
            Kind::ExclusiveGateway => format!("<path d=\"{x_mark}\" stroke=\"#222\" stroke-width=\"3\"/>\n"),
            Kind::ParallelGateway => format!("<path d=\"{plus}\" stroke=\"#222\" stroke-width=\"3\"/>\n"),
            Kind::ComplexGateway => format!("<path d=\"{x_mark}{plus}\" stroke=\"#222\" stroke-width=\"3\"/>\n"),
            Kind::InclusiveGateway => {
                format!("<circle cx=\"{cx}\" cy=\"{cy}\" r=\"10\" fill=\"none\" stroke=\"#222\" stroke-width=\"2.5\"/>\n")
            }
            // Event-based: double ring and pentagon; starting the process, one ring; waiting for all, a plus.
            _ => {
                let ring =
                    |r: f64| format!("<circle cx=\"{cx}\" cy=\"{cy}\" r=\"{r}\" fill=\"none\" stroke=\"#222\" stroke-width=\"1.5\"/>\n");
                let pentagon: Vec<String> = (0..5)
                    .map(|i| {
                        let a = (-90.0 + 72.0 * f64::from(i)).to_radians();
                        format!("{},{}", cx + 6.5 * a.cos(), cy + 6.5 * a.sin())
                    })
                    .collect();
                let inner = if n.parallel {
                    format!(
                        "<path d=\"M{cx} {}V{}M{} {cy}H{}\" stroke=\"#222\" stroke-width=\"1.5\"/>\n",
                        cy - 7.0,
                        cy + 7.0,
                        cx - 7.0,
                        cx + 7.0
                    )
                } else {
                    format!("<polygon points=\"{}\" fill=\"none\" stroke=\"#222\" stroke-width=\"1.5\"/>\n", pentagon.join(" "))
                };
                let second = if n.instantiate { String::new() } else { ring(9.0) };
                ring(12.0) + &second + &inner
            }
        };
    } else {
        body += &activity(n, r, expanded);
    }
    body
}

/// A task or subprocess box with its markers: type in the corner, and along the bottom the
/// collapsed `+`, ad hoc `~`, loop or multi-instance, and compensation markers.
fn activity(n: &crate::Node, r: crate::Rect, expanded: bool) -> String {
    let (x, y, w, h) = (r.x, r.y, r.w, r.h);
    let cx = x + w / 2.0;
    let k = n.kind;
    let sw = if k == Kind::CallActivity { 3.0 } else { 1.5 };
    let dash = if k == Kind::EventSubProcess { " stroke-dasharray=\"2 3\"" } else { "" };
    let fill = if expanded { "none" } else { "#fff" };
    let mut body = format!(
        "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"10\" fill=\"{fill}\" stroke=\"#222\" stroke-width=\"{sw}\"{dash}/>\n"
    );
    if k == Kind::Transaction {
        body += &format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"8\" fill=\"none\" stroke=\"#222\" stroke-width=\"1.5\"/>\n",
            x + 4.0,
            y + 4.0,
            w - 8.0,
            h - 8.0
        );
    }
    body += &icon(k.marker(), k == Kind::SendTask, x + 12.5, y + 12.5, 14.0);
    if n.instantiate {
        // A receive task that starts the process: its envelope inside a start event's ring.
        body += &format!("<circle cx=\"{}\" cy=\"{}\" r=\"9\" fill=\"none\" stroke=\"#222\" stroke-width=\"1\"/>\n", x + 12.5, y + 12.5);
    }
    // Along the bottom edge, centred, as the editor draws them.
    let mut marks: Vec<u8> = Vec::new();
    marks.extend(n.repeat.map(|r| match r {
        crate::Repeat::Loop => b'l',
        crate::Repeat::Parallel => b'p',
        crate::Repeat::Sequential => b's',
    }));
    if k.is_subprocess() && !expanded {
        marks.push(b'+');
    }
    if k == Kind::AdHocSubProcess {
        marks.push(b'~');
    }
    if n.compensation {
        marks.push(b'c');
    }
    let my = y + h - 10.0;
    let x0 = cx - marks.len() as f64 * 7.0 + 7.0;
    for (i, m) in marks.into_iter().enumerate() {
        let mx = x0 + i as f64 * 14.0;
        let line = "fill=\"none\" stroke=\"#222\" stroke-width=\"1.5\"";
        body += &match m {
            b'l' => icon("arrow-clockwise", false, mx, my, 12.0),
            b'p' => format!("<path d=\"M{} {}v10M{mx} {}v10M{} {}v10\" {line}/>\n", mx - 3.5, my - 5.0, my - 5.0, mx + 3.5, my - 5.0),
            b's' => format!("<path d=\"M{} {}h10M{} {my}h10M{} {}h10\" {line}/>\n", mx - 5.0, my - 3.5, mx - 5.0, mx - 5.0, my + 3.5),
            b'+' => format!(
                "<rect x=\"{}\" y=\"{}\" width=\"10\" height=\"10\" fill=\"none\" stroke=\"#222\"/><path d=\"M{} {my}h6M{mx} {}v6\" {line}/>\n",
                mx - 5.0,
                my - 5.0,
                mx - 3.0,
                my - 3.0
            ),
            b'~' => format!("<path d=\"M{} {my}q2.5 -4 5 0t5 0\" {line}/>\n", mx - 5.0),
            _ => icon("rewind", false, mx, my, 12.0),
        };
    }
    body
}

/// A Phosphor icon of `size` centred on (`cx`, `cy`), in the outline colour; nothing for an empty name.
fn icon(name: &str, filled: bool, cx: f64, cy: f64, size: f64) -> String {
    crate::icons::path(name, filled).map_or_else(String::new, |d| {
        let s = size / 256.0;
        format!("<path transform=\"translate({} {}) scale({s})\" d=\"{d}\" fill=\"#222\"/>\n", cx - size / 2.0, cy - size / 2.0)
    })
}
