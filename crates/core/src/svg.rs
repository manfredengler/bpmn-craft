//! SVG export: the same shapes the desktop editor draws.

use crate::{Diagram, Kind};

fn esc(s: &str) -> String {
    quick_xml::escape::escape(s).into_owned()
}

pub fn write(d: &Diagram) -> String {
    let (mut maxx, mut maxy) = (0.0f64, 0.0f64);
    let mut body = String::new();
    for f in &d.flows {
        let Some(pts) = d.route(f) else { continue };
        let p: Vec<String> = pts.iter().map(|(x, y)| format!("{x},{y}")).collect();
        body += &format!("<polyline points=\"{}\" fill=\"none\" stroke=\"#222\" stroke-width=\"1.5\" marker-end=\"url(#arrow)\"/>\n", p.join(" "));
        if !f.name.is_empty() {
            let m = pts.len() / 2;
            let ((ax, ay), (bx, by)) = (pts[m - 1], pts[m]);
            body += &format!("<text x=\"{}\" y=\"{}\" font-size=\"11\" text-anchor=\"middle\">{}</text>\n", (ax + bx) / 2.0 + 4.0, (ay + by) / 2.0 - 6.0, esc(&f.name));
        }
    }
    for n in &d.nodes {
        let (x, y) = (n.x.unwrap_or(0.0), n.y.unwrap_or(0.0));
        let (w, h) = n.kind.size();
        let (cx, cy) = n.center();
        maxx = maxx.max(x + w + 60.0);
        maxy = maxy.max(y + h + 40.0);
        let k = n.kind;
        if k.is_event() {
            let sw = if k == Kind::EndEvent { 4 } else { 2 };
            body += &format!("<circle cx=\"{cx}\" cy=\"{cy}\" r=\"18\" fill=\"#fff\" stroke=\"#222\" stroke-width=\"{sw}\"/>\n");
            if matches!(k, Kind::IntermediateThrowEvent | Kind::IntermediateCatchEvent) {
                body += &format!("<circle cx=\"{cx}\" cy=\"{cy}\" r=\"15\" fill=\"none\" stroke=\"#222\" stroke-width=\"1.5\"/>\n");
            }
        } else if k.is_gateway() {
            body += &format!("<polygon points=\"{cx},{y} {},{cy} {cx},{} {x},{cy}\" fill=\"#fff\" stroke=\"#222\" stroke-width=\"2\"/>\n", x + w, y + h);
            body += &match k {
                Kind::ExclusiveGateway => format!("<path d=\"M{} {}L{} {}M{} {}L{} {}\" stroke=\"#222\" stroke-width=\"3\"/>\n", cx - 8.0, cy - 8.0, cx + 8.0, cy + 8.0, cx + 8.0, cy - 8.0, cx - 8.0, cy + 8.0),
                Kind::ParallelGateway => format!("<path d=\"M{cx} {}V{}M{} {cy}H{}\" stroke=\"#222\" stroke-width=\"3\"/>\n", cy - 11.0, cy + 11.0, cx - 11.0, cx + 11.0),
                Kind::InclusiveGateway => format!("<circle cx=\"{cx}\" cy=\"{cy}\" r=\"10\" fill=\"none\" stroke=\"#222\" stroke-width=\"2.5\"/>\n"),
                _ => format!("<circle cx=\"{cx}\" cy=\"{cy}\" r=\"11\" fill=\"none\" stroke=\"#222\" stroke-width=\"1.5\"/>\n"),
            };
        } else {
            let sw = if k == Kind::CallActivity { 4 } else { 2 };
            body += &format!("<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"10\" fill=\"#fff\" stroke=\"#222\" stroke-width=\"{sw}\"/>\n");
            if !k.marker().is_empty() {
                body += &format!("<text x=\"{}\" y=\"{}\" font-size=\"13\">{}</text>\n", x + 6.0, y + 17.0, k.marker());
            }
            if k == Kind::SubProcess {
                body += &format!("<text x=\"{cx}\" y=\"{}\" font-size=\"13\" text-anchor=\"middle\">➕</text>\n", y + h - 6.0);
            }
        }
        if !n.name.is_empty() {
            let ly = if k.is_event() || k.is_gateway() { y + h + 14.0 } else { cy + 4.0 };
            body += &format!("<text x=\"{cx}\" y=\"{ly}\" font-size=\"12\" text-anchor=\"middle\">{}</text>\n", esc(&n.name));
        }
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{maxx}\" height=\"{maxy}\" viewBox=\"0 0 {maxx} {maxy}\" font-family=\"system-ui, sans-serif\">\n\
<defs><marker id=\"arrow\" viewBox=\"0 0 10 10\" refX=\"10\" refY=\"5\" markerWidth=\"8\" markerHeight=\"8\" orient=\"auto\"><path d=\"M0,0L10,5L0,10z\" fill=\"#222\"/></marker></defs>\n\
<rect width=\"100%\" height=\"100%\" fill=\"#fff\"/>\n{body}</svg>\n"
    )
}
