//! SVG export: the same shapes the desktop editor draws, pools and lanes included.

use crate::{Diagram, Kind};

fn esc(s: &str) -> String {
    quick_xml::escape::escape(s).into_owned()
}

pub fn write(d: &Diagram) -> String {
    let (mut maxx, mut maxy) = (0.0f64, 0.0f64);
    let mut body = String::new();
    let boxes = d.containers();
    for (id, r) in boxes.pools.iter().chain(&boxes.lanes) {
        maxx = maxx.max(r.right() + 40.0);
        maxy = maxy.max(r.bottom() + 40.0);
        let name = d.lane(id).map(|l| l.name.as_str()).or_else(|| d.pool(id).map(|p| p.name.as_str())).unwrap_or_default();
        body += &format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#222\" stroke-width=\"1.5\"/>\n",
            r.x, r.y, r.w, r.h
        );
        let hx = r.x + crate::geom::HEADER;
        body += &format!("<path d=\"M{hx} {}V{}\" stroke=\"#222\" stroke-width=\"1.5\"/>\n", r.y, r.bottom());
        let (cx, cy) = (r.x + crate::geom::HEADER / 2.0 + 4.0, r.y + r.h / 2.0);
        body += &format!(
            "<text x=\"{cx}\" y=\"{cy}\" font-size=\"12\" text-anchor=\"middle\" transform=\"rotate(-90 {cx} {cy})\">{}</text>\n",
            esc(name)
        );
    }
    for f in &d.flows {
        let Some(pts) = d.route_with(f, &boxes) else { continue };
        let p: Vec<String> = pts.iter().map(|(x, y)| format!("{x},{y}")).collect();
        let style = if f.association {
            " stroke-dasharray=\"2 4\""
        } else if f.message {
            " stroke-dasharray=\"6 4\" marker-end=\"url(#arrow)\""
        } else {
            " marker-end=\"url(#arrow)\""
        };
        body += &format!("<polyline points=\"{}\" fill=\"none\" stroke=\"#222\" stroke-width=\"1.5\"{style}/>\n", p.join(" "));
        if !f.name.is_empty() {
            let m = pts.len() / 2;
            let ((ax, ay), (bx, by)) = (pts[m - 1], pts[m]);
            body += &format!(
                "<text x=\"{}\" y=\"{}\" font-size=\"11\" text-anchor=\"middle\">{}</text>\n",
                (ax + bx) / 2.0 + 4.0,
                (ay + by) / 2.0 - 6.0,
                esc(&f.name)
            );
        }
    }
    // Outer subprocesses first, so their children paint on top.
    let mut order: Vec<&crate::Node> = d.nodes.iter().collect();
    order.sort_by_key(|n| d.depth(n));
    for n in order {
        let r = d.rect(n);
        let (x, y, w, h) = (r.x, r.y, r.w, r.h);
        let (cx, cy) = r.center();
        let expanded = d.is_expanded(&n.id);
        maxx = maxx.max(x + w + 60.0);
        maxy = maxy.max(y + h + 40.0);
        let k = n.kind;
        body += &shape(n, r, expanded);
        if !n.name.is_empty() {
            if expanded {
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
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{maxx}\" height=\"{maxy}\" viewBox=\"0 0 {maxx} {maxy}\" font-family=\"system-ui, sans-serif\">\n\
<defs><marker id=\"arrow\" viewBox=\"0 0 10 10\" refX=\"10\" refY=\"5\" markerWidth=\"8\" markerHeight=\"8\" orient=\"auto\"><path d=\"M0,0L10,5L0,10z\" fill=\"#222\"/></marker></defs>\n\
<rect width=\"100%\" height=\"100%\" fill=\"#fff\"/>\n{body}</svg>\n"
    )
}

/// The outline and marker of one node, without its label.
fn shape(n: &crate::Node, r: crate::Rect, expanded: bool) -> String {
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
    } else if k.is_event() {
        let sw = if k == Kind::EndEvent { 4 } else { 2 };
        body += &format!("<circle cx=\"{cx}\" cy=\"{cy}\" r=\"18\" fill=\"#fff\" stroke=\"#222\" stroke-width=\"{sw}\"/>\n");
        if matches!(k, Kind::IntermediateThrowEvent | Kind::IntermediateCatchEvent) {
            body += &format!("<circle cx=\"{cx}\" cy=\"{cy}\" r=\"15\" fill=\"none\" stroke=\"#222\" stroke-width=\"1.5\"/>\n");
        }
        if n.event == Some(crate::Trigger::Terminate) {
            body += &format!("<circle cx=\"{cx}\" cy=\"{cy}\" r=\"11\" fill=\"#222\"/>\n");
        } else if let Some(t) = n.event {
            body += &format!(
                "<text x=\"{cx}\" y=\"{cy}\" font-size=\"15\" text-anchor=\"middle\" dominant-baseline=\"central\">{}</text>\n",
                t.marker()
            );
        }
    } else if k.is_gateway() {
        body += &format!(
            "<polygon points=\"{cx},{y} {},{cy} {cx},{} {x},{cy}\" fill=\"#fff\" stroke=\"#222\" stroke-width=\"2\"/>\n",
            x + w,
            y + h
        );
        body += &match k {
            Kind::ExclusiveGateway => format!(
                "<path d=\"M{} {}L{} {}M{} {}L{} {}\" stroke=\"#222\" stroke-width=\"3\"/>\n",
                cx - 8.0,
                cy - 8.0,
                cx + 8.0,
                cy + 8.0,
                cx + 8.0,
                cy - 8.0,
                cx - 8.0,
                cy + 8.0
            ),
            Kind::ParallelGateway => format!(
                "<path d=\"M{cx} {}V{}M{} {cy}H{}\" stroke=\"#222\" stroke-width=\"3\"/>\n",
                cy - 11.0,
                cy + 11.0,
                cx - 11.0,
                cx + 11.0
            ),
            Kind::InclusiveGateway => {
                format!("<circle cx=\"{cx}\" cy=\"{cy}\" r=\"10\" fill=\"none\" stroke=\"#222\" stroke-width=\"2.5\"/>\n")
            }
            _ => format!("<circle cx=\"{cx}\" cy=\"{cy}\" r=\"11\" fill=\"none\" stroke=\"#222\" stroke-width=\"1.5\"/>\n"),
        };
    } else {
        let sw = if k == Kind::CallActivity { 4 } else { 2 };
        body += &format!(
            "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"10\" fill=\"{}\" stroke=\"#222\" stroke-width=\"{sw}\"/>\n",
            if expanded { "none" } else { "#fff" }
        );
        if !k.marker().is_empty() {
            body += &format!("<text x=\"{}\" y=\"{}\" font-size=\"13\">{}</text>\n", x + 6.0, y + 17.0, k.marker());
        }
        if k == Kind::SubProcess && !expanded {
            body += &format!("<text x=\"{cx}\" y=\"{}\" font-size=\"13\" text-anchor=\"middle\">➕</text>\n", y + h - 6.0);
        }
    }
    body
}
