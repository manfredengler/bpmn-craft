//! Geometry and layout. Pools, lanes and expanded subprocesses have no stored bounds: they
//! are derived from what they contain, so the layout, BPMN DI, SVG and the editor always agree.

use crate::{Diagram, Flow, Kind, Node};
use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.right() && y >= self.y && y <= self.bottom()
    }
    fn union(self, o: Rect) -> Rect {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Rect { x, y, w: self.right().max(o.right()) - x, h: self.bottom().max(o.bottom()) - y }
    }
}

/// Space between a lane or pool edge and its content.
pub const PAD: f64 = 30.0;
/// Width of the vertical name strip on the left of a pool, and of each lane.
pub const HEADER: f64 = 30.0;
/// Height of a pool or lane with nothing in it.
pub const EMPTY_LANE: f64 = 120.0;
/// Space inside an expanded subprocess around its children; the top leaves room for its name.
pub const SUB_PAD: f64 = 20.0;
pub const SUB_HEADER: f64 = 28.0;
const GAP_X: f64 = 50.0;
const GAP_Y: f64 = 40.0;
const POOL_GAP: f64 = 40.0;

/// Derived bounds of every pool and lane.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Containers {
    pub pools: Vec<(String, Rect)>,
    pub lanes: Vec<(String, Rect)>,
}

impl Containers {
    pub fn get(&self, id: &str) -> Option<Rect> {
        self.pools.iter().chain(&self.lanes).find(|(i, _)| i == id).map(|(_, r)| *r)
    }
}

impl Diagram {
    pub fn children<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.nodes.iter().filter(move |n| n.parent.as_deref() == Some(id))
    }

    /// A subprocess drawn open, with its children inside.
    pub fn is_expanded(&self, id: &str) -> bool {
        self.children(id).next().is_some()
    }

    /// The top-level node `n` sits in (itself, unless it is inside a subprocess).
    pub fn root_of<'a>(&'a self, mut n: &'a Node) -> &'a Node {
        // Bounded walk: a parent cycle in a hand-edited file must not hang us.
        for _ in 0..self.nodes.len() {
            match n.parent.as_deref().and_then(|p| self.node(p)) {
                Some(p) => n = p,
                None => break,
            }
        }
        n
    }

    /// How many subprocesses `n` sits inside.
    /// Node indexes from back to front: groups behind, a subprocess before what it holds,
    /// boundary events over their activity, and otherwise the order of `nodes` (see `restack`).
    pub fn draw_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.nodes.len()).collect();
        order.sort_by_key(|&i| {
            let n = &self.nodes[i];
            (n.kind != Kind::Group, self.depth(n), n.kind == Kind::BoundaryEvent)
        });
        order
    }

    pub fn depth(&self, n: &Node) -> usize {
        let mut k = 0;
        let mut at = n.parent.as_deref().and_then(|p| self.node(p));
        while let Some(p) = at.filter(|_| k < 64) {
            k += 1;
            at = p.parent.as_deref().and_then(|q| self.node(q));
        }
        k
    }

    pub fn lane_of<'a>(&'a self, n: &'a Node) -> Option<&'a str> {
        self.root_of(n).lane.as_deref()
    }

    pub fn pool_of<'a>(&'a self, n: &'a Node) -> Option<&'a str> {
        let r = self.root_of(n);
        r.pool.as_deref().or_else(|| r.lane.as_deref().and_then(|l| self.lanes.iter().find(|x| x.id == l)).map(|l| l.pool.as_str()))
    }

    /// Where a node is drawn. An expanded subprocess wraps its children.
    pub fn rect(&self, n: &Node) -> Rect {
        self.rect_depth(n, 0)
    }

    fn rect_depth(&self, n: &Node, depth: usize) -> Rect {
        if depth < 32 && n.kind.is_subprocess() {
            let inner = self.children(&n.id).map(|c| self.rect_depth(c, depth + 1)).reduce(Rect::union);
            if let Some(b) = inner {
                return Rect { x: b.x - SUB_PAD, y: b.y - SUB_HEADER, w: b.w + 2.0 * SUB_PAD, h: b.h + SUB_HEADER + SUB_PAD };
            }
        }
        let (w, h) = n.kind.size();
        let (w, h) = if n.kind == Kind::Group { (n.w.unwrap_or(w), n.h.unwrap_or(h)) } else { (w, h) };
        Rect { x: n.x.unwrap_or(0.0), y: n.y.unwrap_or(0.0), w, h }
    }

    pub fn center(&self, n: &Node) -> (f64, f64) {
        self.rect(n).center()
    }

    pub fn containers(&self) -> Containers {
        let mut out = Containers::default();
        if self.pools.is_empty() {
            return out;
        }
        let roots: Vec<&Node> = self.nodes.iter().filter(|n| n.parent.is_none()).collect();
        let all = roots.iter().map(|n| self.rect(n)).reduce(Rect::union);
        // Every pool spans the same width, as modelers draw them.
        let (gx0, gx1) = all.map(|r| (r.x, r.right())).unwrap_or((100.0, 500.0));
        let bbox = |f: &dyn Fn(&Node) -> bool| roots.iter().filter(|n| f(n)).map(|n| self.rect(n)).reduce(Rect::union);
        let mut cursor = all.map(|r| r.y - PAD).unwrap_or(100.0);
        let mut placed: Vec<(String, Rect)> = Vec::new();
        let mut lanes_out = Vec::new();
        // Pools with content first, where their content is; empty ones stacked below.
        let mut order: Vec<&crate::Pool> = self.pools.iter().collect();
        order.sort_by_key(|p| bbox(&|n| self.pool_of(n) == Some(&p.id)).is_none());
        // One header column for the pool and one per level of lane nesting.
        let levels = self.pools.iter().flat_map(|p| self.lane_tree(&p.id)).map(|(_, d)| d).max().unwrap_or(0);
        for p in order {
            let tree = self.lane_tree(&p.id);
            let lanes = self.leaf_lanes(&p.id);
            let depth_of = |id: &str| tree.iter().find(|(l, _)| l.id == id).map_or(1, |(_, d)| *d) as f64;
            // Same left edge for every pool, lanes or not, so they line up.
            let px = gx0 - PAD - (1 + levels) as f64 * HEADER;
            let wide = self.pools.iter().filter_map(|p| p.w).fold(0.0, f64::max);
            let pw = (gx1 + PAD - px).max(wide);
            let content = bbox(&|n| self.pool_of(n) == Some(&p.id));
            let (top, bottom) = if lanes.is_empty() {
                let tall = p.h.unwrap_or(0.0).max(EMPTY_LANE);
                match content {
                    Some(c) => (c.y - PAD, (c.bottom() + PAD).max(c.y - PAD + tall)),
                    None => (cursor, cursor + tall),
                }
            } else {
                let boxes: Vec<Option<Rect>> = lanes.iter().map(|l| bbox(&|n| self.lane_of(n) == Some(&l.id))).collect();
                // Anchor on the first lane with content; empty lanes above it stack upwards.
                let k = boxes.iter().position(Option::is_some);
                let tall = |l: &crate::Lane| l.h.unwrap_or(0.0).max(EMPTY_LANE);
                let mut y = match k {
                    Some(k) => boxes[k].expect("is_some").y - PAD - lanes[..k].iter().map(|l| tall(l)).sum::<f64>(),
                    None => cursor,
                };
                let top = y;
                let mut leaves: Vec<(String, Rect)> = Vec::new();
                for (l, b) in lanes.iter().zip(&boxes) {
                    let bottom = match b {
                        Some(b) => (b.bottom() + PAD).max(y + tall(l)),
                        None => y + tall(l),
                    };
                    let lx = px + depth_of(&l.id) * HEADER;
                    leaves.push((l.id.clone(), Rect { x: lx, y, w: px + pw - lx, h: bottom - y }));
                    y = bottom;
                }
                // A lane with sublanes spans them, its own header strip to their left.
                for (l, d) in &tree {
                    let lx = px + *d as f64 * HEADER;
                    let span = leaves.iter().filter(|(id, _)| self.lane_within(id, &l.id)).map(|(_, r)| *r).reduce(Rect::union);
                    match (leaves.iter().find(|(id, _)| *id == l.id), span) {
                        (Some(leaf), _) => lanes_out.push(leaf.clone()),
                        (None, Some(r)) => lanes_out.push((l.id.clone(), Rect { x: lx, y: r.y, w: px + pw - lx, h: r.h })),
                        (None, None) => {}
                    }
                }
                (top, y)
            };
            cursor = cursor.max(bottom + POOL_GAP);
            placed.push((p.id.clone(), Rect { x: px, y: top, w: pw, h: bottom - top }));
        }
        // Report in declared order.
        for p in &self.pools {
            if let Some(r) = placed.iter().find(|(i, _)| *i == p.id) {
                out.pools.push(r.clone());
            }
        }
        out.lanes = lanes_out;
        out
    }

    /// Whether lane `id` is `outer` or nested somewhere inside it.
    pub fn lane_within(&self, id: &str, outer: &str) -> bool {
        let mut at = Some(id);
        for _ in 0..=self.lanes.len() {
            match at {
                Some(a) if a == outer => return true,
                Some(a) => at = self.lane(a).and_then(|l| l.parent.as_deref()),
                None => return false,
            }
        }
        false
    }

    fn endpoint(&self, id: &str, boxes: &Containers) -> Option<Rect> {
        self.node(id).map(|n| self.rect(n)).or_else(|| boxes.get(id))
    }

    /// Waypoints of a flow. Sequence flows leave right and enter left, with an elbow when rows
    /// differ; message flows run vertically between pools. Every renderer draws flows with this.
    pub fn route(&self, f: &Flow) -> Option<Vec<(f64, f64)>> {
        self.route_with(f, &self.containers())
    }

    /// `route` with containers computed once, for drawing many flows.
    pub fn route_with(&self, f: &Flow, boxes: &Containers) -> Option<Vec<(f64, f64)>> {
        let (s, t) = (self.endpoint(&f.source, boxes)?, self.endpoint(&f.target, boxes)?);
        if f.association {
            // A straight dotted line between the two borders, aimed centre to centre.
            let (a, b) = (s.center(), t.center());
            return Some(vec![border(s, b), border(t, a)]);
        }
        if f.message {
            // A pool end sits straight above or below the node at the other end.
            let sx = if self.node(&f.source).is_some() { s.center().0 } else { t.center().0.clamp(s.x, s.right()) };
            let tx = if self.node(&f.target).is_some() { t.center().0 } else { s.center().0.clamp(t.x, t.right()) };
            let (sy, ty) = if t.y >= s.bottom() { (s.bottom(), t.y) } else { (s.y, t.bottom()) };
            if (sx - tx).abs() < 1.0 {
                return Some(vec![(sx, sy), (tx, ty)]);
            }
            let mid = (sy + ty) / 2.0;
            return Some(vec![(sx, sy), (sx, mid), (tx, mid), (tx, ty)]);
        }
        let ((scx, sy), (_, ty)) = (s.center(), t.center());
        let (sx, tx) = (s.right(), t.x);
        if self.node(&f.source).is_some_and(|n| n.kind == Kind::BoundaryEvent) {
            // Out of the bottom of the boundary event, then across to the target.
            let b = s.bottom();
            if tx > scx && ty > b {
                return Some(vec![(scx, b), (scx, ty), (tx, ty)]);
            }
            let below = if tx > scx { b + 20.0 } else { b.max(t.bottom()) + 30.0 };
            return Some(vec![(scx, b), (scx, below), (tx - 20.0, below), (tx - 20.0, ty), (tx, ty)]);
        }
        if (sy - ty).abs() < 1.0 && tx > sx {
            return Some(vec![(sx, sy), (tx, ty)]);
        }
        if tx > sx + 20.0 {
            let mid = (sx + tx) / 2.0;
            return Some(vec![(sx, sy), (mid, sy), (mid, ty), (tx, ty)]);
        }
        // Backwards (a loop): go out right, around below both shapes, and in from the left.
        let below = s.bottom().max(t.bottom()) + 30.0;
        Some(vec![(sx, sy), (sx + 20.0, sy), (sx + 20.0, below), (tx - 20.0, below), (tx - 20.0, ty), (tx, ty)])
    }

    /// Places nodes that have no position. Placed nodes keep theirs.
    pub fn layout(&mut self) {
        if self.nodes.iter().any(|n| n.x.is_none() || n.y.is_none()) {
            let pos = self.arrangement();
            for n in self.nodes.iter_mut().filter(|n| n.x.is_none() || n.y.is_none()) {
                if let Some(&(x, y)) = pos.get(&n.id) {
                    (n.x, n.y) = (Some(x), Some(y));
                }
            }
        }
    }

    /// Re-places every node: left to right by flow order, one band per lane (or pool),
    /// expanded subprocesses sized to fit their children.
    pub fn relayout(&mut self) {
        let pos = self.arrangement();
        for n in &mut self.nodes {
            if let Some(&(x, y)) = pos.get(&n.id) {
                (n.x, n.y) = (Some(x), Some(y));
            }
        }
    }

    fn arrangement(&self) -> HashMap<String, (f64, f64)> {
        let (rel, _, _) = self.arrange_scope(None, 0);
        let x0 = if self.pools.is_empty() { 100.0 } else { 100.0 + PAD + 2.0 * HEADER };
        rel.into_iter().map(|(id, (x, y))| (id, (x0 + x, 100.0 + y))).collect()
    }

    /// Positions (relative to the scope's origin) of every node in a scope and below it.
    fn arrange_scope(&self, parent: Option<&str>, depth: usize) -> (HashMap<String, (f64, f64)>, f64, f64) {
        // Boundary events follow their activity and groups stay where they were drawn: both
        // are placed after the rest.
        let members: Vec<&Node> =
            self.nodes.iter().filter(|n| n.parent.as_deref() == parent && !matches!(n.kind, Kind::BoundaryEvent | Kind::Group)).collect();
        let mut out = HashMap::new();
        let mut inner: HashMap<&str, HashMap<String, (f64, f64)>> = HashMap::new();
        let sizes: Vec<(f64, f64)> = members
            .iter()
            .map(|n| {
                if depth < 32 && n.kind.is_subprocess() && self.is_expanded(&n.id) {
                    let (pos, w, h) = self.arrange_scope(Some(&n.id), depth + 1);
                    inner.insert(&n.id, pos);
                    (w + 2.0 * SUB_PAD, h + SUB_HEADER + SUB_PAD)
                } else {
                    n.kind.size()
                }
            })
            .collect();

        // Bands: top level gets one per lane (or lane-less pool), led by pool-less nodes.
        // Each band records the gap before it and a minimum height.
        let mut bands: Vec<(Option<&str>, Option<&str>, f64, f64)> = vec![(None, None, 0.0, 0.0)];
        if parent.is_none() {
            for p in &self.pools {
                let lanes = self.leaf_lanes(&p.id);
                let min = EMPTY_LANE - 2.0 * PAD;
                if lanes.is_empty() {
                    bands.push((Some(&p.id), None, 2.0 * PAD + POOL_GAP, min));
                }
                for (i, l) in lanes.iter().enumerate() {
                    bands.push((Some(&p.id), Some(&l.id), if i == 0 { 2.0 * PAD + POOL_GAP } else { 2.0 * PAD }, min));
                }
            }
        }
        let band_of = |n: &Node| -> usize {
            if parent.is_some() {
                return 0;
            }
            let (p, l) = (self.pool_of(n), self.lane_of(n));
            bands.iter().position(|b| b.0 == p && b.1 == l).or_else(|| bands.iter().position(|b| b.0 == p)).unwrap_or(0)
        };

        let layer = self.layers(&members);
        let nl = layer.iter().copied().max().map_or(0, |m| m + 1);
        // Rows inside each band: the k-th node of a layer goes in row k; a row is as tall as its tallest node.
        // Data and notes share one row under their column's flow nodes, side by side, so the
        // dotted links fan out instead of crossing each other.
        let mut row = vec![0usize; members.len()];
        let mut side = vec![0usize; members.len()];
        let mut counter: HashMap<(usize, usize), usize> = HashMap::new();
        for (i, n) in members.iter().enumerate().filter(|(_, n)| !n.kind.is_artifact()) {
            let c = counter.entry((band_of(n), layer[i])).or_default();
            row[i] = *c;
            *c += 1;
        }
        let mut beside: HashMap<(usize, usize), usize> = HashMap::new();
        for (i, n) in members.iter().enumerate().filter(|(_, n)| n.kind.is_artifact()) {
            let key = (band_of(n), layer[i]);
            row[i] = counter.get(&key).copied().unwrap_or(0);
            let k = beside.entry(key).or_default();
            side[i] = *k;
            *k += 1;
        }
        let mut colw = vec![0.0f64; nl];
        for (i, &(w, _)) in sizes.iter().enumerate() {
            // Room for artifacts set beside each other, to the right of the centre line.
            colw[layer[i]] = colw[layer[i]].max(w + 2.0 * side[i] as f64 * (w + GAP_X / 2.0));
        }
        let colx: Vec<f64> = colw
            .iter()
            .scan(0.0, |acc, w| {
                let x = *acc;
                *acc += w + GAP_X;
                Some(x)
            })
            .collect();

        let mut row_h: HashMap<(usize, usize), f64> = HashMap::new();
        for (i, n) in members.iter().enumerate() {
            let h = row_h.entry((band_of(n), row[i])).or_default();
            *h = h.max(sizes[i].1);
        }
        let mut y = 0.0;
        let mut band_y = vec![0.0; bands.len()];
        let mut first = true;
        for (b, band) in bands.iter().enumerate() {
            let rows: Vec<f64> = (0..).map_while(|r| row_h.get(&(b, r)).copied()).collect();
            let content = rows.iter().sum::<f64>() + rows.len().saturating_sub(1) as f64 * GAP_Y;
            if b == 0 && rows.is_empty() {
                continue; // no pool-less nodes: no band, no gap
            }
            if !first {
                y += band.2;
            }
            first = false;
            band_y[b] = y;
            y += content.max(band.3);
        }
        let mut w = 0.0f64;
        let mut placed: HashMap<&str, Rect> = HashMap::new();
        for (i, n) in members.iter().enumerate() {
            let b = band_of(n);
            let row_top: f64 = band_y[b] + (0..row[i]).map(|r| row_h[&(b, r)] + GAP_Y).sum::<f64>();
            let (nw, nh) = sizes[i];
            let x = colx[layer[i]] + (colw[layer[i]] - nw) / 2.0 + side[i] as f64 * (nw + GAP_X / 2.0);
            let ny = row_top + (row_h[&(b, row[i])] - nh) / 2.0;
            w = w.max(x + nw);
            placed.insert(n.id.as_str(), Rect { x, y: ny, w: nw, h: nh });
            match inner.remove(n.id.as_str()) {
                // An expanded subprocess's own position is its children's box corner.
                Some(kids) => {
                    let (ix, iy) = (x + SUB_PAD, ny + SUB_HEADER);
                    out.insert(n.id.clone(), (ix, iy));
                    for (id, (cx, cy)) in kids {
                        out.insert(id, (ix + cx, iy + cy));
                    }
                }
                None => {
                    out.insert(n.id.clone(), (x, ny));
                }
            }
        }
        self.place_extras(parent, &placed, y, &mut out);
        (out, w, y)
    }

    /// Boundary events along the bottom edge of their activity, from the right; groups without a
    /// position below everything else.
    fn place_extras(&self, parent: Option<&str>, placed: &HashMap<&str, Rect>, bottom: f64, out: &mut HashMap<String, (f64, f64)>) {
        let mut count: HashMap<&str, f64> = HashMap::new();
        for n in self.nodes.iter().filter(|n| n.parent.as_deref() == parent) {
            let (w, h) = n.kind.size();
            match (n.kind, n.attached.as_deref().and_then(|a| placed.get_key_value(a))) {
                (Kind::BoundaryEvent, Some((host, r))) => {
                    let k = count.entry(host).or_default();
                    out.insert(n.id.clone(), ((r.right() - w - 14.0 - *k * (w + 10.0)).max(r.x - w / 2.0), r.bottom() - h / 2.0));
                    *k += 1.0;
                }
                (Kind::Group, _) if n.x.is_none() || n.y.is_none() => {
                    out.insert(n.id.clone(), (0.0, bottom + GAP_Y));
                }
                _ => {}
            }
        }
    }

    /// Longest-path layer of each node over the sequence flows among `members`. Back edges
    /// (loops) are skipped by Kahn order; leftover cycle members go after a placed predecessor.
    fn layers(&self, members: &[&Node]) -> Vec<usize> {
        let idx: HashMap<&str, usize> = members.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
        let mut indeg = vec![0usize; members.len()];
        let mut out = vec![Vec::new(); members.len()];
        // A flow out of a boundary event leaves from its activity's column.
        let at =
            |id: &str| idx.get(id).copied().or_else(|| self.node(id).and_then(|n| n.attached.as_deref()).and_then(|h| idx.get(h).copied()));
        for f in self.flows.iter().filter(|f| f.is_sequence()) {
            if let (Some(s), Some(&t)) = (at(&f.source), idx.get(f.target.as_str())) {
                out[s].push(t);
                indeg[t] += 1;
            }
        }
        let mut layer = vec![0usize; members.len()];
        let mut q: VecDeque<usize> = (0..members.len()).filter(|&i| indeg[i] == 0).collect();
        let mut seen = vec![false; members.len()];
        let mut left = indeg;
        while let Some(i) = q.pop_front() {
            seen[i] = true;
            for &t in &out[i] {
                layer[t] = layer[t].max(layer[i] + 1);
                left[t] -= 1;
                if left[t] == 0 {
                    q.push_back(t);
                }
            }
        }
        for i in 0..members.len() {
            if !seen[i] {
                for (s, outs) in out.iter().enumerate() {
                    if seen[s] && outs.contains(&i) {
                        layer[i] = layer[i].max(layer[s] + 1);
                    }
                }
            }
        }
        // An artifact stands in the column of what it is linked to.
        for f in self.flows.iter().filter(|f| f.association) {
            if let (Some(&s), Some(&t)) = (idx.get(f.source.as_str()), idx.get(f.target.as_str())) {
                match (members[s].kind.is_artifact(), members[t].kind.is_artifact()) {
                    (true, false) => layer[s] = layer[t],
                    (false, true) => layer[t] = layer[s],
                    _ => {}
                }
            }
        }
        layer
    }
}

/// Where the line from `r`'s centre towards `to` leaves `r`.
fn border(r: Rect, to: (f64, f64)) -> (f64, f64) {
    let (cx, cy) = r.center();
    let (dx, dy) = (to.0 - cx, to.1 - cy);
    if dx == 0.0 && dy == 0.0 {
        return (cx, cy);
    }
    let k = (r.w / 2.0 / dx.abs().max(1e-9)).min(r.h / 2.0 / dy.abs().max(1e-9));
    (cx + dx * k, cy + dy * k)
}

/// Line jumps: where a horizontal segment of one route crosses a vertical segment of another,
/// the horizontal one hops over it in a small half circle of radius `r`, so crossing flows are
/// not mistaken for joining ones. Routes are polylines; the result has the arcs as points.
pub fn hops(routes: &[Vec<(f64, f64)>], r: f64) -> Vec<Vec<(f64, f64)>> {
    let flat = |a: (f64, f64), b: (f64, f64)| (a.1 - b.1).abs() < 0.5 && (a.0 - b.0).abs() > 0.5;
    let upright = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 0.5 && (a.1 - b.1).abs() > 0.5;
    // Every vertical segment, with the route it belongs to.
    let verticals: Vec<(usize, f64, f64, f64)> = routes
        .iter()
        .enumerate()
        .flat_map(|(i, pts)| {
            pts.windows(2).filter(|w| upright(w[0], w[1])).map(move |w| (i, w[0].0, w[0].1.min(w[1].1), w[0].1.max(w[1].1)))
        })
        .collect();
    routes
        .iter()
        .enumerate()
        .map(|(i, pts)| {
            let mut out = Vec::with_capacity(pts.len());
            for w in pts.windows(2) {
                let (a, b) = (w[0], w[1]);
                out.push(a);
                if !flat(a, b) {
                    continue;
                }
                let (lo, hi, y) = (a.0.min(b.0), a.0.max(b.0), a.1);
                let mut xs: Vec<f64> = verticals
                    .iter()
                    .filter(|v| v.0 != i && v.1 > lo + 2.0 * r && v.1 < hi - 2.0 * r && v.2 < y - r && v.3 > y + r)
                    .map(|v| v.1)
                    .collect();
                xs.sort_by(f64::total_cmp);
                xs.dedup_by(|p, q| (*p - *q).abs() < 2.0 * r);
                if b.0 < a.0 {
                    xs.reverse();
                }
                let dir = (b.0 - a.0).signum();
                for x in xs {
                    // Half circle over the crossing, from the near side to the far side.
                    for k in 0..=8 {
                        let t = std::f64::consts::PI * f64::from(k) / 8.0;
                        out.push((x - dir * r * t.cos(), y - r * t.sin()));
                    }
                }
            }
            out.extend(pts.last());
            out
        })
        .collect()
}

#[cfg(test)]
mod hop_tests {
    use super::hops;

    #[test]
    fn horizontal_routes_hop_over_vertical_ones_only_where_they_cross() {
        let across = vec![(0.0, 50.0), (100.0, 50.0)];
        let down = vec![(40.0, 0.0), (40.0, 100.0)];
        let elsewhere = vec![(200.0, 0.0), (200.0, 100.0)];
        let out = hops(&[across.clone(), down.clone(), elsewhere], 5.0);
        assert_eq!(out[1], down, "vertical routes stay straight");
        assert_eq!(out[0].len(), 2 + 9, "one hop of nine points");
        assert!(out[0].iter().any(|p| (p.0 - 40.0).abs() < 1e-9 && (p.1 - 45.0).abs() < 1e-9), "top of the hop: {:?}", out[0]);
        assert_eq!((out[0][1].0, out[0][1].1), (35.0, 50.0), "starts on the near side");
        // A route touching the other's end does not hop.
        let touching = hops(&[vec![(0.0, 50.0), (40.0, 50.0)], down], 5.0);
        assert_eq!(touching[0].len(), 2);
    }
}
