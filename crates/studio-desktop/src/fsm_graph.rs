//! Pure-Rust deterministic layered layout engine and 1:1 HiDPI linear-light
//! anti-aliased edge renderer for the Visual Music FSM Node Graph (M13.2).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use studio_core::operations::{GridDivision, MusicFsmView, MusicTransitionEdge, QuantizeType};

use crate::canvas::{LinearCanvas, srgb_rgb_to_linear};

pub(crate) const NODE_W: f64 = 192.0;
pub(crate) const NODE_H: f64 = 78.0;
pub(crate) const LAYER_GAP: f64 = 188.0;
pub(crate) const NODE_GAP: f64 = 46.0;
pub(crate) const MARGIN: f64 = 44.0;
pub(crate) const MIN_CANVAS_W: f64 = 560.0;
pub(crate) const MIN_CANVAS_H: f64 = 240.0;

pub(crate) const MIN_ZOOM: f64 = 0.40;
pub(crate) const MAX_ZOOM: f64 = 2.00;
pub(crate) const FIT_MIN_ZOOM: f64 = 0.50;
pub(crate) const FIT_MAX_ZOOM: f64 = 1.15;
pub(crate) const ZOOM_STEP: f64 = 1.15;
pub(crate) const DEFAULT_VIEWPORT_W: f64 = 720.0;
pub(crate) const DEFAULT_VIEWPORT_H: f64 = 340.0;
pub(crate) const MIN_VIEWPORT_W: f64 = 160.0;
pub(crate) const MAX_VIEWPORT_W: f64 = 4096.0;
pub(crate) const MIN_VIEWPORT_H: f64 = 160.0;
pub(crate) const MAX_VIEWPORT_H: f64 = 2048.0;
pub(crate) const EDGE_CANVAS_OVERSCAN_PX: f64 = 128.0;

const DOT_GRID_SPACING: f64 = 24.0;
const MIN_DPR: f64 = 1.0;
const MAX_DPR: f64 = 3.0;
const MAX_BUFFER_DIM: f64 = 3840.0;
const BEZIER_SAMPLE_SEGMENTS: usize = 64;
const BBOX_SAMPLE_SEGMENTS: usize = 24;
const PORT_INSET_Y: f64 = 18.0;
const PORT_TIP_OUTSET: f64 = 1.0;
const CROSSING_SWEEPS: usize = 4;
const CHIP_NODE_PAD: f64 = 8.0;
const CHIP_TIP_CLEARANCE: f64 = 24.0;
const CHIP_CHIP_PAD: f64 = 4.0;
const CHIP_MAX_WIDTH: f64 = 116.0;
const CHIP_HALF_H: f64 = 11.0;

// RGB palette aligned with centralized tokens in crates/studio-desktop/ui/theme.slint.
const COLOR_BG_INPUT: [u8; 3] = [14, 14, 13];
const COLOR_BG_BOARD: [u8; 3] = [11, 11, 10];
const COLOR_BORDER_DEFAULT: [u8; 3] = [42, 42, 39];
const COLOR_BORDER_WIRE: [u8; 3] = [82, 82, 77];
const COLOR_TEXT_SECONDARY: [u8; 3] = [171, 171, 165];
const COLOR_INFO: [u8; 3] = [63, 169, 245];
const COLOR_ACCENT: [u8; 3] = [255, 106, 26];
const COLOR_ACCENT_BORDER: [u8; 3] = [154, 62, 13];

/// Routing classification for a directed Music FSM state transition edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FsmEdgeKind {
    Forward,
    Bidirectional,
    BackEdge,
    SelfLoop,
}

impl FsmEdgeKind {
    pub(crate) const fn as_slint_int(self) -> i32 {
        match self {
            Self::Forward => 0,
            Self::Bidirectional => 1,
            Self::BackEdge => 2,
            Self::SelfLoop => 3,
        }
    }
}

/// Positioned node card inside the deterministic Music FSM layered graph.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FsmGraphNodeLayout {
    pub(crate) state_id: String,
    pub(crate) sound_id: String,
    pub(crate) sequencer_region: String,
    pub(crate) active_snapshot: String,
    pub(crate) outgoing_edge_count: usize,
    pub(crate) layer: usize,
    pub(crate) order_in_layer: usize,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) is_initial: bool,
    pub(crate) is_unreachable: bool,
    pub(crate) is_selected: bool,
    pub(crate) is_global_target: bool,
}

/// Routed cubic Bezier edge and clickable label chip anchor.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FsmGraphEdgeLayout {
    pub(crate) source_state_id: String,
    pub(crate) target_state_id: String,
    pub(crate) edge_index: usize,
    pub(crate) kind: FsmEdgeKind,
    pub(crate) has_transition_region: bool,
    pub(crate) has_stinger: bool,
    pub(crate) condition_count: usize,
    pub(crate) chip_label: String,
    pub(crate) p0: (f64, f64),
    pub(crate) p1: (f64, f64),
    pub(crate) p2: (f64, f64),
    pub(crate) p3: (f64, f64),
    pub(crate) label_x: f64,
    pub(crate) label_y: f64,
    pub(crate) is_selected: bool,
    pub(crate) is_connected_to_selected_state: bool,
}

/// Clickable chip view for a wildcard (`* → target`) global edge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FsmGraphGlobalEdgeView {
    pub(crate) index: usize,
    pub(crate) target_state: String,
    pub(crate) chip_label: String,
    pub(crate) has_transition_region: bool,
    pub(crate) selected: bool,
}

/// Full deterministic layout result for a Music FSM graph.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FsmGraphLayout {
    pub(crate) nodes: Vec<FsmGraphNodeLayout>,
    pub(crate) edges: Vec<FsmGraphEdgeLayout>,
    pub(crate) global_edges: Vec<FsmGraphGlobalEdgeView>,
    pub(crate) canvas_width: f64,
    pub(crate) canvas_height: f64,
    pub(crate) state_count: usize,
    pub(crate) state_edge_count: usize,
    pub(crate) global_edge_count: usize,
    pub(crate) unreachable_count: usize,
    pub(crate) has_back_edge: bool,
    pub(crate) has_bridge_edge: bool,
}

/// Physical-pixel RGBA8888 image buffer produced by [`render_fsm_graph_edges`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FsmGraphImageBuffer {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<u8>,
}

/// Viewport camera mapping world-space graph coordinates to logical screen pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FsmGraphCamera {
    pub(crate) zoom: f64,
    pub(crate) pan_x: f64,
    pub(crate) pan_y: f64,
    pub(crate) viewport_w: f64,
    pub(crate) viewport_h: f64,
}

impl FsmGraphCamera {
    pub(crate) fn world_to_screen(self, wx: f64, wy: f64) -> (f64, f64) {
        (wx * self.zoom + self.pan_x, wy * self.zoom + self.pan_y)
    }

    #[cfg(test)]
    pub(crate) fn slint_node_screen_rect(self, node: &FsmGraphNodeLayout) -> (f64, f64, f64, f64) {
        (
            (node.x * self.zoom).round() + self.pan_x,
            (node.y * self.zoom).round() + self.pan_y,
            (node.width * self.zoom).round(),
            (node.height * self.zoom).round(),
        )
    }

    #[cfg(test)]
    pub(crate) fn slint_chip_screen_center(self, edge: &FsmGraphEdgeLayout) -> (f64, f64) {
        (
            (edge.label_x * self.zoom).round() + self.pan_x,
            (edge.label_y * self.zoom).round() + self.pan_y,
        )
    }
}

/// Computes a centered camera that fits `(world_w, world_h)` inside `(viewport_w, viewport_h)`.
pub(crate) fn compute_fit_camera(
    world_w: f64,
    world_h: f64,
    viewport_w: f64,
    viewport_h: f64,
) -> FsmGraphCamera {
    let vw = viewport_w.clamp(MIN_VIEWPORT_W, MAX_VIEWPORT_W);
    let vh = viewport_h.clamp(MIN_VIEWPORT_H, MAX_VIEWPORT_H);
    let avail_w = (vw - 24.0).max(64.0);
    let avail_h = (vh - 24.0).max(64.0);
    let zoom = (avail_w / world_w.max(1.0))
        .min(avail_h / world_h.max(1.0))
        .clamp(FIT_MIN_ZOOM, FIT_MAX_ZOOM);
    let pan_x = ((vw - world_w * zoom) * 0.5).round();
    let pan_y = ((vh - world_h * zoom) * 0.5).round();
    FsmGraphCamera {
        zoom,
        pan_x,
        pan_y,
        viewport_w: vw,
        viewport_h: vh,
    }
}

/// Combined layout geometry, effective camera, overscanned transparent edges,
/// and GPU-tiled dot-grid texture for Slint.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FsmGraphProjectionView {
    pub(crate) layout: FsmGraphLayout,
    pub(crate) camera: FsmGraphCamera,
    pub(crate) image: FsmGraphImageBuffer,
    pub(crate) dot_grid_tile: FsmGraphImageBuffer,
    pub(crate) dot_grid_tile_size: f64,
    pub(crate) edge_overscan: f64,
}

/// Evaluates a cubic Bezier curve at parameter `t ∈ [0, 1]`.
pub(crate) fn eval_bezier(
    p0: (f64, f64),
    p1: (f64, f64),
    p2: (f64, f64),
    p3: (f64, f64),
    t: f64,
) -> (f64, f64) {
    let mt = 1.0 - t;
    let mt2 = mt * mt;
    let t2 = t * t;
    let b0 = mt2 * mt;
    let b1 = 3.0 * mt2 * t;
    let b2 = 3.0 * mt * t2;
    let b3 = t2 * t;
    (
        b0 * p0.0 + b1 * p1.0 + b2 * p2.0 + b3 * p3.0,
        b0 * p0.1 + b1 * p1.1 + b2 * p2.1 + b3 * p3.1,
    )
}

/// Evaluates the first derivative `B'(t)` of a cubic Bezier curve.
pub(crate) fn bezier_derivative(
    p0: (f64, f64),
    p1: (f64, f64),
    p2: (f64, f64),
    p3: (f64, f64),
    t: f64,
) -> (f64, f64) {
    let mt = 1.0 - t;
    let c0 = 3.0 * mt * mt;
    let c1 = 6.0 * mt * t;
    let c2 = 3.0 * t * t;
    (
        c0 * (p1.0 - p0.0) + c1 * (p2.0 - p1.0) + c2 * (p3.0 - p2.0),
        c0 * (p1.1 - p0.1) + c1 * (p2.1 - p1.1) + c2 * (p3.1 - p2.1),
    )
}

fn short_sync_label(rule: QuantizeType) -> String {
    match rule {
        QuantizeType::Immediate => "Imm".to_string(),
        QuantizeType::NextBeat => "Beat".to_string(),
        QuantizeType::NextBar => "Bar".to_string(),
        QuantizeType::NextGridDivision { division } => match division {
            GridDivision::Quarter => "1/4".to_string(),
            GridDivision::Eighth => "1/8".to_string(),
            GridDivision::Sixteenth => "1/16".to_string(),
            GridDivision::ThirtySecond => "1/32".to_string(),
        },
        QuantizeType::ExactPulse { pulse_offset } => {
            if pulse_offset.is_finite() && pulse_offset.fract() == 0.0 {
                format!("P{pulse_offset:.0}")
            } else {
                format!("P{pulse_offset}")
            }
        }
    }
}

fn format_graph_edge_chip(edge: &MusicTransitionEdge) -> String {
    let mut parts = vec![short_sync_label(edge.sync_rule)];
    if edge
        .transition_region_name
        .as_deref()
        .is_some_and(|s| !s.is_empty())
    {
        parts.push("TRN".to_string());
    } else if edge.stinger_id.as_deref().is_some_and(|s| !s.is_empty()) {
        parts.push("STG".to_string());
    }
    let cond_count = edge.conditions.len();
    if cond_count > 0 {
        parts.push(format!("{cond_count}c"));
    }
    parts.join(" · ")
}

/// Conservative half-width / half-height for a rendered Slint edge chip (in logical px).
pub(crate) fn estimate_chip_half_size(chip_label: &str) -> (f64, f64) {
    let char_count = chip_label.chars().count() as f64;
    let width = (char_count * 6.8 + 16.0).clamp(48.0, CHIP_MAX_WIDTH);
    (width * 0.5, CHIP_HALF_H)
}

fn format_global_edge_chip(edge: &MusicTransitionEdge) -> String {
    let mut parts = vec![
        format!("* → {}", edge.target_state),
        short_sync_label(edge.sync_rule),
    ];
    if let Some(ref tr) = edge.transition_region_name
        && !tr.is_empty()
    {
        parts.push(format!("via {tr}"));
    }
    let cond_count = edge.conditions.len();
    if cond_count > 0 {
        parts.push(format!("{cond_count} cond"));
    }
    parts.join(" · ")
}

fn assign_layers(fsm: &MusicFsmView) -> (BTreeMap<String, usize>, BTreeSet<String>) {
    let mut layer_of: BTreeMap<String, usize> = BTreeMap::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    let initial = fsm.initial_state.trim();

    if !initial.is_empty() && fsm.states.contains_key(initial) {
        layer_of.insert(initial.to_string(), 0);
        queue.push_back(initial.to_string());
    }

    while let Some(curr_id) = queue.pop_front() {
        let Some(&curr_layer) = layer_of.get(&curr_id) else {
            continue;
        };
        let Some(node) = fsm.states.get(&curr_id) else {
            continue;
        };
        for edge in &node.edges {
            let target = edge.target_state.trim();
            if fsm.states.contains_key(target) && !layer_of.contains_key(target) {
                layer_of.insert(target.to_string(), curr_layer + 1);
                queue.push_back(target.to_string());
            }
        }
    }

    let max_reachable = layer_of.values().copied().max();
    let trailing_layer = max_reachable.map_or(0, |m| m + 1);
    let mut unreachable = BTreeSet::new();
    for state_id in fsm.states.keys() {
        if !layer_of.contains_key(state_id) {
            layer_of.insert(state_id.clone(), trailing_layer);
            unreachable.insert(state_id.clone());
        }
    }

    (layer_of, unreachable)
}

fn minimize_crossings(fsm: &MusicFsmView, layer_of: &BTreeMap<String, usize>) -> Vec<Vec<String>> {
    let num_layers = layer_of.values().copied().max().map_or(0, |m| m + 1);
    let mut layers: Vec<Vec<String>> = vec![Vec::new(); num_layers];
    for (state_id, &layer) in layer_of {
        if let Some(bucket) = layers.get_mut(layer) {
            bucket.push(state_id.clone());
        }
    }
    for bucket in &mut layers {
        bucket.sort();
    }

    let mut in_neighbors: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut out_neighbors: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (src_id, node) in &fsm.states {
        for edge in &node.edges {
            let dst_id = edge.target_state.trim();
            if dst_id == src_id || !fsm.states.contains_key(dst_id) {
                continue;
            }
            out_neighbors
                .entry(src_id.clone())
                .or_default()
                .push(dst_id.to_string());
            in_neighbors
                .entry(dst_id.to_string())
                .or_default()
                .push(src_id.clone());
        }
    }

    if num_layers <= 1 {
        return layers;
    }

    let build_positions = |ls: &[Vec<String>]| -> BTreeMap<String, usize> {
        let mut pos = BTreeMap::new();
        for bucket in ls {
            for (idx, id) in bucket.iter().enumerate() {
                pos.insert(id.clone(), idx);
            }
        }
        pos
    };

    for sweep in 0..CROSSING_SWEEPS {
        let forward = sweep % 2 == 0;
        let order: Vec<usize> = if forward {
            (1..num_layers).collect()
        } else {
            (0..num_layers.saturating_sub(1)).rev().collect()
        };

        for layer_idx in order {
            let pos = build_positions(&layers);
            let mut scored: Vec<(f64, String)> = layers[layer_idx]
                .iter()
                .enumerate()
                .map(|(cur_idx, state_id)| {
                    let neighbors = if forward {
                        in_neighbors.get(state_id)
                    } else {
                        out_neighbors.get(state_id)
                    };
                    let (mut adj_sum, mut adj_cnt) = (0.0, 0usize);
                    let (mut any_sum, mut any_cnt) = (0.0, 0usize);
                    if let Some(list) = neighbors {
                        for n_id in list {
                            let Some(&n_layer) = layer_of.get(n_id) else {
                                continue;
                            };
                            let Some(&n_pos) = pos.get(n_id) else {
                                continue;
                            };
                            let is_adjacent = if forward {
                                n_layer + 1 == layer_idx
                            } else {
                                n_layer == layer_idx + 1
                            };
                            let is_side = if forward {
                                n_layer < layer_idx
                            } else {
                                n_layer > layer_idx
                            };
                            if is_adjacent {
                                adj_sum += n_pos as f64;
                                adj_cnt += 1;
                            }
                            if is_side {
                                any_sum += n_pos as f64;
                                any_cnt += 1;
                            }
                        }
                    }
                    let score = if adj_cnt > 0 {
                        adj_sum / adj_cnt as f64
                    } else if any_cnt > 0 {
                        any_sum / any_cnt as f64
                    } else {
                        cur_idx as f64
                    };
                    (score, state_id.clone())
                })
                .collect();

            scored.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            layers[layer_idx] = scored.into_iter().map(|(_, id)| id).collect();
        }
    }

    layers
}

fn distributed_port_y(node_y: f64, node_h: f64, slot_idx: usize, total_slots: usize) -> f64 {
    if total_slots <= 1 {
        return node_y + node_h * 0.5;
    }
    let min_y = node_y + PORT_INSET_Y;
    let max_y = node_y + node_h - PORT_INSET_Y;
    let frac = slot_idx as f64 / (total_slots - 1) as f64;
    min_y + frac * (max_y - min_y)
}

fn segment_crosses_intermediate_node(
    src_layer: usize,
    dst_layer: usize,
    y0: f64,
    y1: f64,
    nodes: &[FsmGraphNodeLayout],
) -> bool {
    if dst_layer <= src_layer + 1 {
        return false;
    }
    let span = (dst_layer - src_layer) as f64;
    nodes.iter().any(|n| {
        if n.layer <= src_layer || n.layer >= dst_layer {
            return false;
        }
        let t = (n.layer - src_layer) as f64 / span;
        let y_at_layer = y0 + t * (y1 - y0);
        y_at_layer >= n.y - 12.0 && y_at_layer <= n.y + n.height + 12.0
    })
}

fn aabbs_overlap(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
    a.0 < b.2 && a.2 > b.0 && a.1 < b.3 && a.3 > b.1
}

fn point_to_aabb_distance(px: f64, py: f64, x0: f64, y0: f64, x1: f64, y1: f64) -> f64 {
    let cx = px.clamp(x0, x1);
    let cy = py.clamp(y0, y1);
    (px - cx).hypot(py - cy)
}

fn chip_placement_is_clear(
    cx: f64,
    cy: f64,
    hw: f64,
    hh: f64,
    nodes: &[FsmGraphNodeLayout],
    tips: &[(f64, f64)],
    placed: &[(f64, f64, f64, f64)],
) -> bool {
    let chip = (cx - hw, cy - hh, cx + hw, cy + hh);

    if nodes.iter().any(|n| {
        aabbs_overlap(
            chip,
            (
                n.x - CHIP_NODE_PAD,
                n.y - CHIP_NODE_PAD,
                n.x + n.width + CHIP_NODE_PAD,
                n.y + n.height + CHIP_NODE_PAD,
            ),
        )
    }) {
        return false;
    }

    if tips.iter().any(|&(tx, ty)| {
        point_to_aabb_distance(tx, ty, chip.0, chip.1, chip.2, chip.3) < CHIP_TIP_CLEARANCE
    }) {
        return false;
    }

    !placed.iter().any(|&(px0, py0, px1, py1)| {
        aabbs_overlap(
            chip,
            (
                px0 - CHIP_CHIP_PAD,
                py0 - CHIP_CHIP_PAD,
                px1 + CHIP_CHIP_PAD,
                py1 + CHIP_CHIP_PAD,
            ),
        )
    })
}

fn place_edge_labels_without_overlap(
    nodes: &[FsmGraphNodeLayout],
    node_idx: &BTreeMap<String, usize>,
    edges: &mut [FsmGraphEdgeLayout],
) {
    let tips: Vec<(f64, f64)> = edges.iter().map(|e| e.p3).collect();
    let mut placed: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(edges.len());

    let mut order: Vec<usize> = (0..edges.len()).collect();
    order.sort_by(|&a, &b| {
        edges[a]
            .label_y
            .total_cmp(&edges[b].label_y)
            .then_with(|| edges[a].label_x.total_cmp(&edges[b].label_x))
            .then_with(|| edges[a].source_state_id.cmp(&edges[b].source_state_id))
            .then_with(|| edges[a].edge_index.cmp(&edges[b].edge_index))
    });

    const T_CANDIDATES: [f64; 5] = [0.50, 0.42, 0.58, 0.36, 0.64];
    const NORMAL_OFFSETS: [f64; 7] = [18.0, 28.0, 38.0, -18.0, -28.0, 48.0, -38.0];

    for idx in order {
        let edge = &edges[idx];
        let (hw, hh) = estimate_chip_half_size(&edge.chip_label);
        let src_layer = node_idx
            .get(&edge.source_state_id)
            .and_then(|&i| nodes.get(i))
            .map_or(0, |n| n.layer);
        let dst_layer = node_idx
            .get(&edge.target_state_id)
            .and_then(|&i| nodes.get(i))
            .map_or(0, |n| n.layer);

        let outward_normal = |t: f64| -> (f64, f64) {
            let (tx, ty) = bezier_derivative(edge.p0, edge.p1, edge.p2, edge.p3, t);
            let len = tx.hypot(ty);
            let (mut nx, mut ny) = if len > 1e-6 {
                (-ty / len, tx / len)
            } else {
                (0.0, -1.0)
            };
            let should_flip = match edge.kind {
                FsmEdgeKind::Forward | FsmEdgeKind::SelfLoop => ny > 0.0,
                FsmEdgeKind::Bidirectional => {
                    (dst_layer > src_layer && ny > 0.0)
                        || (dst_layer < src_layer && ny < 0.0)
                        || (dst_layer == src_layer && nx < 0.0)
                }
                FsmEdgeKind::BackEdge => {
                    (dst_layer < src_layer && ny < 0.0) || (dst_layer == src_layer && nx < 0.0)
                }
            };
            if should_flip {
                nx = -nx;
                ny = -ny;
            }
            (nx, ny)
        };

        let mut chosen = None;
        'search: for &t in &T_CANDIDATES {
            let (mx, my) = eval_bezier(edge.p0, edge.p1, edge.p2, edge.p3, t);
            let (nx, ny) = outward_normal(t);
            for &off in &NORMAL_OFFSETS {
                let cx = mx + nx * off;
                let cy = my + ny * off;
                if chip_placement_is_clear(cx, cy, hw, hh, nodes, &tips, &placed) {
                    chosen = Some((cx, cy));
                    break 'search;
                }
            }
        }

        let (cx, cy) = chosen.unwrap_or_else(|| {
            let (mx, my) = eval_bezier(edge.p0, edge.p1, edge.p2, edge.p3, 0.5);
            let (nx, ny) = outward_normal(0.5);
            let base_x = mx + nx * 18.0;
            let base_y = my + ny * 18.0;
            let preferred_dir = if ny >= 0.0 { 1.0 } else { -1.0 };
            for ring in 1..=16 {
                let step = ring as f64 * 16.0;
                for (dx, dy) in [
                    (0.0, preferred_dir * step),
                    (0.0, -preferred_dir * step),
                    (step, preferred_dir * step * 0.5),
                    (-step, preferred_dir * step * 0.5),
                    (step, 0.0),
                    (-step, 0.0),
                ] {
                    let cand_x = base_x + dx;
                    let cand_y = base_y + dy;
                    if chip_placement_is_clear(cand_x, cand_y, hw, hh, nodes, &tips, &placed) {
                        return (cand_x, cand_y);
                    }
                }
            }
            (base_x, base_y)
        });

        edges[idx].label_x = cx;
        edges[idx].label_y = cy;
        placed.push((cx - hw, cy - hh, cx + hw, cy + hh));
    }
}

struct EdgeRouteContext<'a> {
    nodes: &'a [FsmGraphNodeLayout],
    node_idx: &'a BTreeMap<String, usize>,
    directed_pairs: &'a BTreeSet<(String, String)>,
    out_slot_map: &'a BTreeMap<(String, usize), (usize, usize)>,
    in_slot_map: &'a BTreeMap<(String, usize), (usize, usize)>,
    band_center_y: f64,
    band_bottom_y: f64,
}

struct EdgeDraft {
    src_id: String,
    dst_id: String,
    edge_index: usize,
    edge: MusicTransitionEdge,
    kind: FsmEdgeKind,
    parallel_idx: usize,
    parallel_count: usize,
}

fn route_single_edge(
    ctx: &EdgeRouteContext<'_>,
    draft: &EdgeDraft,
    back_lane_idx: usize,
    selected_state_id: Option<&str>,
    selected_edge_key: Option<(&str, usize)>,
) -> Option<FsmGraphEdgeLayout> {
    let src = ctx.nodes.get(*ctx.node_idx.get(&draft.src_id)?)?;
    let dst = ctx.nodes.get(*ctx.node_idx.get(&draft.dst_id)?)?;
    let has_reverse = ctx
        .directed_pairs
        .contains(&(draft.dst_id.clone(), draft.src_id.clone()));

    let (p0, p1, p2, p3, label_nudge_y) = match draft.kind {
        FsmEdgeKind::SelfLoop => {
            let loop_h = 56.0 + 26.0 * draft.parallel_idx as f64;
            let p0 = (src.x + src.width - 34.0, src.y);
            let p3 = (src.x + 34.0, src.y - PORT_TIP_OUTSET);
            let p1 = (src.x + src.width + 4.0, src.y - loop_h);
            let p2 = (src.x - 4.0, src.y - loop_h);
            (p0, p1, p2, p3, -18.0)
        }
        FsmEdgeKind::Bidirectional => {
            let spread = 30.0 + 20.0 * draft.parallel_idx as f64;
            if dst.layer > src.layer {
                let p0 = (src.x + src.width, src.y + src.height * 0.30);
                let p3 = (dst.x - PORT_TIP_OUTSET, dst.y + dst.height * 0.30);
                let dx = (p3.0 - p0.0).abs().max(64.0) * 0.42;
                (
                    p0,
                    (p0.0 + dx, p0.1 - spread),
                    (p3.0 - dx, p3.1 - spread),
                    p3,
                    -18.0,
                )
            } else if dst.layer < src.layer {
                let p0 = (src.x, src.y + src.height * 0.72);
                let p3 = (
                    dst.x + dst.width + PORT_TIP_OUTSET,
                    dst.y + dst.height * 0.72,
                );
                let dx = (p0.0 - p3.0).abs().max(64.0) * 0.42;
                (
                    p0,
                    (p0.0 - dx, p0.1 + spread),
                    (p3.0 + dx, p3.1 + spread),
                    p3,
                    18.0,
                )
            } else {
                let going_down = dst.y >= src.y;
                let side_bow = 64.0 + 24.0 * draft.parallel_idx as f64;
                if going_down {
                    let p0 = (src.x + src.width, src.y + src.height * 0.56);
                    let p3 = (
                        dst.x + dst.width + PORT_TIP_OUTSET,
                        dst.y + dst.height * 0.44,
                    );
                    (
                        p0,
                        (p0.0 + side_bow, p0.1),
                        (p3.0 + side_bow, p3.1),
                        p3,
                        0.0,
                    )
                } else {
                    let p0 = (src.x, src.y + src.height * 0.44);
                    let p3 = (dst.x - PORT_TIP_OUTSET, dst.y + dst.height * 0.56);
                    (
                        p0,
                        (p0.0 - side_bow, p0.1),
                        (p3.0 - side_bow, p3.1),
                        p3,
                        0.0,
                    )
                }
            }
        }
        FsmEdgeKind::Forward => {
            let (out_slot, out_total) = ctx
                .out_slot_map
                .get(&(draft.src_id.clone(), draft.edge_index))
                .copied()
                .unwrap_or((0, 1));
            let (in_slot, in_total) = ctx
                .in_slot_map
                .get(&(draft.src_id.clone(), draft.edge_index))
                .copied()
                .unwrap_or((0, 1));
            let p0 = (
                src.x + src.width,
                distributed_port_y(src.y, src.height, out_slot, out_total),
            );
            let p3 = (
                dst.x - PORT_TIP_OUTSET,
                distributed_port_y(dst.y, dst.height, in_slot, in_total),
            );
            let dx = ((p3.0 - p0.0) * 0.45).max(52.0);
            let mut bow = if draft.parallel_count > 1 {
                let centered = draft.parallel_idx as f64 - (draft.parallel_count - 1) as f64 * 0.5;
                centered * 32.0
            } else {
                0.0
            };
            if !has_reverse
                && segment_crosses_intermediate_node(src.layer, dst.layer, p0.1, p3.1, ctx.nodes)
            {
                let avg_y = (p0.1 + p3.1) * 0.5;
                let dir = if avg_y <= ctx.band_center_y {
                    -1.0
                } else {
                    1.0
                };
                bow += dir * (NODE_H * 0.90 + 36.0);
            }
            (
                p0,
                (p0.0 + dx, p0.1 + bow),
                (p3.0 - dx, p3.1 + bow),
                p3,
                -18.0,
            )
        }
        FsmEdgeKind::BackEdge => {
            if dst.layer < src.layer {
                let lane_y = ctx.band_bottom_y + 52.0 + back_lane_idx as f64 * 36.0;
                let p0 = (src.x + src.width * 0.66, src.y + src.height);
                let p3 = (
                    dst.x + dst.width * 0.34,
                    dst.y + dst.height + PORT_TIP_OUTSET,
                );
                let ctrl_y = lane_y + 20.0;
                (p0, (p0.0, ctrl_y), (p3.0, ctrl_y), p3, 18.0)
            } else {
                let bow = 66.0 + 24.0 * draft.parallel_idx as f64;
                let p0 = (src.x + src.width, src.y + src.height * 0.56);
                let p3 = (
                    dst.x + dst.width + PORT_TIP_OUTSET,
                    dst.y + dst.height * 0.44,
                );
                (p0, (p0.0 + bow, p0.1), (p3.0 + bow, p3.1), p3, 0.0)
            }
        }
    };

    let (mid_x, mid_y) = eval_bezier(p0, p1, p2, p3, 0.5);
    let is_selected =
        selected_edge_key.is_some_and(|(s, i)| s == draft.src_id && i == draft.edge_index);
    let is_connected_to_selected_state =
        selected_state_id.is_some_and(|s| s == draft.src_id || s == draft.dst_id);
    let has_transition_region = draft
        .edge
        .transition_region_name
        .as_deref()
        .is_some_and(|s| !s.is_empty());
    let has_stinger = draft
        .edge
        .stinger_id
        .as_deref()
        .is_some_and(|s| !s.is_empty());

    Some(FsmGraphEdgeLayout {
        source_state_id: draft.src_id.clone(),
        target_state_id: draft.dst_id.clone(),
        edge_index: draft.edge_index,
        kind: draft.kind,
        has_transition_region,
        has_stinger,
        condition_count: draft.edge.conditions.len(),
        chip_label: format_graph_edge_chip(&draft.edge),
        p0,
        p1,
        p2,
        p3,
        label_x: mid_x,
        label_y: mid_y + label_nudge_y,
        is_selected,
        is_connected_to_selected_state,
    })
}

type PortSlotMap = BTreeMap<(String, usize), (usize, usize)>;

struct EdgeStrokeStyle {
    half_thickness: f64,
    color_lin: [f32; 3],
    opacity: f32,
    draw_glow: bool,
}

fn build_port_slot_maps(
    drafts: &[EdgeDraft],
    nodes: &[FsmGraphNodeLayout],
    node_idx: &BTreeMap<String, usize>,
) -> (PortSlotMap, PortSlotMap) {
    let mut out_groups: BTreeMap<String, Vec<(f64, usize)>> = BTreeMap::new();
    let mut in_groups: BTreeMap<String, Vec<(f64, String, usize)>> = BTreeMap::new();

    for draft in drafts {
        if draft.kind != FsmEdgeKind::Forward {
            continue;
        }
        let Some(&si) = node_idx.get(&draft.src_id) else {
            continue;
        };
        let Some(&di) = node_idx.get(&draft.dst_id) else {
            continue;
        };
        out_groups
            .entry(draft.src_id.clone())
            .or_default()
            .push((nodes[di].y, draft.edge_index));
        in_groups.entry(draft.dst_id.clone()).or_default().push((
            nodes[si].y,
            draft.src_id.clone(),
            draft.edge_index,
        ));
    }

    let mut out_slots = BTreeMap::new();
    for (src_id, mut list) in out_groups {
        list.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let total = list.len();
        for (slot, (_, edge_idx)) in list.into_iter().enumerate() {
            out_slots.insert((src_id.clone(), edge_idx), (slot, total));
        }
    }

    let mut in_slots = BTreeMap::new();
    for mut list in in_groups.into_values() {
        list.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        let total = list.len();
        for (slot, (_, src_id, edge_idx)) in list.into_iter().enumerate() {
            in_slots.insert((src_id, edge_idx), (slot, total));
        }
    }

    (out_slots, in_slots)
}

fn normalize_layout_bounds(
    nodes: &mut [FsmGraphNodeLayout],
    edges: &mut [FsmGraphEdgeLayout],
) -> (f64, f64) {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for n in nodes.iter() {
        min_x = min_x.min(n.x);
        min_y = min_y.min(n.y);
        max_x = max_x.max(n.x + n.width);
        max_y = max_y.max(n.y + n.height);
    }

    for e in edges.iter() {
        for i in 0..=BBOX_SAMPLE_SEGMENTS {
            let t = i as f64 / BBOX_SAMPLE_SEGMENTS as f64;
            let (bx, by) = eval_bezier(e.p0, e.p1, e.p2, e.p3, t);
            min_x = min_x.min(bx);
            min_y = min_y.min(by);
            max_x = max_x.max(bx);
            max_y = max_y.max(by);
        }
        let (hw, hh) = estimate_chip_half_size(&e.chip_label);
        min_x = min_x.min(e.label_x - hw);
        max_x = max_x.max(e.label_x + hw);
        min_y = min_y.min(e.label_y - hh);
        max_y = max_y.max(e.label_y + hh);
    }

    if !min_x.is_finite() || !min_y.is_finite() {
        return (MIN_CANVAS_W, MIN_CANVAS_H);
    }

    let dx = if min_x < MARGIN { MARGIN - min_x } else { 0.0 };
    let dy = if min_y < MARGIN { MARGIN - min_y } else { 0.0 };
    if dx > 0.0 || dy > 0.0 {
        for n in nodes.iter_mut() {
            n.x += dx;
            n.y += dy;
        }
        for e in edges.iter_mut() {
            e.p0.0 += dx;
            e.p0.1 += dy;
            e.p1.0 += dx;
            e.p1.1 += dy;
            e.p2.0 += dx;
            e.p2.1 += dy;
            e.p3.0 += dx;
            e.p3.1 += dy;
            e.label_x += dx;
            e.label_y += dy;
        }
    }

    let canvas_w = (max_x + dx + MARGIN).max(MIN_CANVAS_W).ceil();
    let canvas_h = (max_y + dy + MARGIN).max(MIN_CANVAS_H).ceil();
    (canvas_w, canvas_h)
}

/// Computes deterministic Sugiyama-inspired layered node positions and routed Bezier edges.
pub(crate) fn compute_fsm_graph_layout(
    fsm: &MusicFsmView,
    selected_state_id: Option<&str>,
    selected_edge_key: Option<(&str, usize)>,
    selected_global_edge_index: Option<usize>,
) -> FsmGraphLayout {
    let global_edges: Vec<FsmGraphGlobalEdgeView> = fsm
        .global_edges
        .iter()
        .enumerate()
        .map(|(index, edge)| FsmGraphGlobalEdgeView {
            index,
            target_state: edge.target_state.clone(),
            chip_label: format_global_edge_chip(edge),
            has_transition_region: edge
                .transition_region_name
                .as_deref()
                .is_some_and(|s| !s.is_empty()),
            selected: selected_global_edge_index == Some(index),
        })
        .collect();
    let selected_global_target = selected_global_edge_index
        .and_then(|idx| fsm.global_edges.get(idx))
        .map(|edge| edge.target_state.trim());

    let state_count = fsm.states.len();
    let state_edge_count: usize = fsm.states.values().map(|n| n.edges.len()).sum();
    let global_edge_count = fsm.global_edges.len();

    if state_count == 0 {
        return FsmGraphLayout {
            nodes: Vec::new(),
            edges: Vec::new(),
            global_edges,
            canvas_width: MIN_CANVAS_W,
            canvas_height: MIN_CANVAS_H,
            state_count,
            state_edge_count,
            global_edge_count,
            unreachable_count: 0,
            has_back_edge: false,
            has_bridge_edge: false,
        };
    }

    let (layer_of, unreachable) = assign_layers(fsm);
    let layers = minimize_crossings(fsm, &layer_of);

    let max_nodes_in_layer = layers.iter().map(Vec::len).max().unwrap_or(0);
    let band_h =
        max_nodes_in_layer as f64 * NODE_H + max_nodes_in_layer.saturating_sub(1) as f64 * NODE_GAP;
    let has_any_self_loop = fsm.states.iter().any(|(id, node)| {
        node.edges
            .iter()
            .any(|e| e.target_state.trim() == id.as_str())
    });
    let top_headroom = if has_any_self_loop { 34.0 } else { 0.0 };
    let band_top_y = MARGIN + top_headroom;
    let band_center_y = band_top_y + band_h * 0.5;
    let band_bottom_y = band_top_y + band_h;

    let mut nodes = Vec::with_capacity(state_count);
    let mut node_idx = BTreeMap::new();
    for (layer_idx, bucket) in layers.iter().enumerate() {
        let layer_h =
            bucket.len() as f64 * NODE_H + bucket.len().saturating_sub(1) as f64 * NODE_GAP;
        let y_offset = (band_h - layer_h) * 0.5;
        for (order_idx, state_id) in bucket.iter().enumerate() {
            let Some(node) = fsm.states.get(state_id) else {
                continue;
            };
            let idx = nodes.len();
            node_idx.insert(state_id.clone(), idx);
            nodes.push(FsmGraphNodeLayout {
                state_id: state_id.clone(),
                sound_id: node.sound_id.clone(),
                sequencer_region: node.sequencer_region.clone(),
                active_snapshot: node.active_snapshot.clone().unwrap_or_default(),
                outgoing_edge_count: node.edges.len(),
                layer: layer_idx,
                order_in_layer: order_idx,
                x: MARGIN + layer_idx as f64 * (NODE_W + LAYER_GAP),
                y: band_top_y + y_offset + order_idx as f64 * (NODE_H + NODE_GAP),
                width: NODE_W,
                height: NODE_H,
                is_initial: fsm.initial_state.trim() == state_id.as_str(),
                is_unreachable: unreachable.contains(state_id),
                is_selected: selected_state_id == Some(state_id.as_str()),
                is_global_target: selected_global_target == Some(state_id.as_str()),
            });
        }
    }

    let mut directed_pairs = BTreeSet::new();
    let mut pair_totals: BTreeMap<(String, String), usize> = BTreeMap::new();
    for (src_id, node) in &fsm.states {
        for edge in &node.edges {
            let dst_id = edge.target_state.trim();
            if fsm.states.contains_key(dst_id) {
                let key = (src_id.clone(), dst_id.to_string());
                directed_pairs.insert(key.clone());
                *pair_totals.entry(key).or_insert(0) += 1;
            }
        }
    }

    let mut pair_seen: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut drafts = Vec::new();
    for (src_id, node) in &fsm.states {
        let Some(&src_layer) = layer_of.get(src_id) else {
            continue;
        };
        for (edge_index, edge) in node.edges.iter().enumerate() {
            let dst_id = edge.target_state.trim();
            let Some(&dst_layer) = layer_of.get(dst_id) else {
                continue;
            };
            let key = (src_id.clone(), dst_id.to_string());
            let parallel_idx = pair_seen.get(&key).copied().unwrap_or(0);
            pair_seen.insert(key.clone(), parallel_idx + 1);
            let parallel_count = pair_totals.get(&key).copied().unwrap_or(1);

            let kind = if src_id == dst_id {
                FsmEdgeKind::SelfLoop
            } else if directed_pairs.contains(&(dst_id.to_string(), src_id.clone())) {
                FsmEdgeKind::Bidirectional
            } else if dst_layer > src_layer {
                FsmEdgeKind::Forward
            } else {
                FsmEdgeKind::BackEdge
            };

            drafts.push(EdgeDraft {
                src_id: src_id.clone(),
                dst_id: dst_id.to_string(),
                edge_index,
                edge: edge.clone(),
                kind,
                parallel_idx,
                parallel_count,
            });
        }
    }

    let (out_slot_map, in_slot_map) = build_port_slot_maps(&drafts, &nodes, &node_idx);
    let route_ctx = EdgeRouteContext {
        nodes: &nodes,
        node_idx: &node_idx,
        directed_pairs: &directed_pairs,
        out_slot_map: &out_slot_map,
        in_slot_map: &in_slot_map,
        band_center_y,
        band_bottom_y,
    };

    let mut edges = Vec::with_capacity(drafts.len());
    let mut back_lane_idx = 0usize;
    let mut has_back_edge = false;
    let mut has_bridge_edge = false;
    for draft in &drafts {
        let uses_bottom_lane = draft.kind == FsmEdgeKind::BackEdge
            && layer_of.get(&draft.dst_id) < layer_of.get(&draft.src_id);
        let lane = if uses_bottom_lane {
            let l = back_lane_idx;
            back_lane_idx += 1;
            l
        } else {
            0
        };
        if let Some(routed) = route_single_edge(
            &route_ctx,
            draft,
            lane,
            selected_state_id,
            selected_edge_key,
        ) {
            if matches!(routed.kind, FsmEdgeKind::BackEdge | FsmEdgeKind::SelfLoop) {
                has_back_edge = true;
            }
            if routed.has_transition_region {
                has_bridge_edge = true;
            }
            edges.push(routed);
        }
    }

    place_edge_labels_without_overlap(&nodes, &node_idx, &mut edges);
    let (canvas_width, canvas_height) = normalize_layout_bounds(&mut nodes, &mut edges);

    FsmGraphLayout {
        nodes,
        edges,
        global_edges,
        canvas_width,
        canvas_height,
        state_count,
        state_edge_count,
        global_edge_count,
        unreachable_count: unreachable.len(),
        has_back_edge,
        has_bridge_edge,
    }
}

fn point_back_along_polyline(
    pts: &[(f64, f64)],
    dist_from_end: f64,
) -> Option<(usize, (f64, f64))> {
    if pts.len() < 2 {
        return None;
    }
    let mut acc = 0.0;
    for i in (1..pts.len()).rev() {
        let a = pts[i - 1];
        let b = pts[i];
        let seg_len = (b.0 - a.0).hypot(b.1 - a.1);
        if seg_len <= 1e-9 {
            continue;
        }
        if acc + seg_len >= dist_from_end {
            let remain = dist_from_end - acc;
            let frac = (remain / seg_len).clamp(0.0, 1.0);
            return Some((i - 1, (b.0 + (a.0 - b.0) * frac, b.1 + (a.1 - b.1) * frac)));
        }
        acc += seg_len;
    }
    Some((0, pts[0]))
}

#[derive(Clone, Copy)]
struct EdgeRenderScale {
    visual_scale: f64,
    scale_x: f64,
    scale_y: f64,
}

fn draw_edge_stroke_and_arrow(
    canvas: &mut LinearCanvas,
    edge: &FsmGraphEdgeLayout,
    camera: FsmGraphCamera,
    render_scale: EdgeRenderScale,
    style: EdgeStrokeStyle,
    scratch: &mut Vec<f32>,
) {
    let to_px = |(wx, wy): (f64, f64)| -> (f64, f64) {
        let (sx, sy) = camera.world_to_screen(wx, wy);
        (sx * render_scale.scale_x, sy * render_scale.scale_y)
    };
    let p0 = to_px(edge.p0);
    let p1 = to_px(edge.p1);
    let p2 = to_px(edge.p2);
    let p3 = to_px(edge.p3);

    let visual_scale = render_scale.visual_scale * camera.zoom.clamp(0.55, 1.45);
    let arrow_len = (if edge.is_selected { 11.5 } else { 9.5 }) * visual_scale;
    let arrow_half_w = (if edge.is_selected { 5.4 } else { 4.4 }) * visual_scale;
    let stop_dist = arrow_len * 0.80;

    let mut full_pts = Vec::with_capacity(BEZIER_SAMPLE_SEGMENTS + 1);
    for i in 0..=BEZIER_SAMPLE_SEGMENTS {
        let t = i as f64 / BEZIER_SAMPLE_SEGMENTS as f64;
        full_pts.push(eval_bezier(p0, p1, p2, p3, t));
    }

    let tip = p3;
    let base_pt = point_back_along_polyline(&full_pts, arrow_len).map_or(full_pts[0], |(_, pt)| pt);
    let raw_dx = tip.0 - base_pt.0;
    let raw_dy = tip.1 - base_pt.1;
    let raw_len = raw_dx.hypot(raw_dy);
    let (dx, dy) = if raw_len > 1e-6 {
        (raw_dx / raw_len, raw_dy / raw_len)
    } else {
        let deriv = bezier_derivative(p0, p1, p2, p3, 1.0);
        let d_len = deriv.0.hypot(deriv.1);
        if d_len > 1e-6 {
            (deriv.0 / d_len, deriv.1 / d_len)
        } else {
            let fb = (p3.0 - p1.0, p3.1 - p1.1);
            let f_len = fb.0.hypot(fb.1);
            if f_len > 1e-6 {
                (fb.0 / f_len, fb.1 / f_len)
            } else {
                let fb2 = (p3.0 - p0.0, p3.1 - p0.1);
                let f2_len = fb2.0.hypot(fb2.1);
                if f2_len > 1e-6 {
                    (fb2.0 / f2_len, fb2.1 / f2_len)
                } else {
                    (1.0, 0.0)
                }
            }
        }
    };
    let perp = (-dy, dx);

    let trimmed_polyline =
        if let Some((cut_idx, stop_pt)) = point_back_along_polyline(&full_pts, stop_dist) {
            let mut pts = Vec::with_capacity(cut_idx + 2);
            pts.extend_from_slice(&full_pts[..=cut_idx]);
            pts.push(stop_pt);
            pts
        } else {
            full_pts
        };

    if style.draw_glow {
        let glow_lin = srgb_rgb_to_linear(COLOR_ACCENT_BORDER);
        canvas.draw_aa_polyline_sdf_with_opacity(
            &trimmed_polyline,
            style.half_thickness + 1.5 * visual_scale,
            glow_lin,
            0.35,
            scratch,
        );
    }

    canvas.draw_aa_polyline_sdf_with_opacity(
        &trimmed_polyline,
        style.half_thickness,
        style.color_lin,
        style.opacity,
        scratch,
    );

    let base_cx = tip.0 - dx * arrow_len;
    let base_cy = tip.1 - dy * arrow_len;
    let v1 = (
        base_cx + perp.0 * arrow_half_w,
        base_cy + perp.1 * arrow_half_w,
    );
    let v2 = (
        base_cx - perp.0 * arrow_half_w,
        base_cy - perp.1 * arrow_half_w,
    );
    canvas.draw_aa_filled_triangle(tip, v1, v2, style.color_lin, style.opacity);

    let bg_board_lin = srgb_rgb_to_linear(COLOR_BG_BOARD);
    canvas.draw_aa_disc(p0.0, p0.1, 3.0 * visual_scale, bg_board_lin, 1.0);
    canvas.draw_aa_disc(
        p0.0,
        p0.1,
        2.0 * visual_scale,
        style.color_lin,
        style.opacity,
    );
}

/// Renders a tiny opaque single tile for Slint GPU-tiled `horizontal-tiling: repeat` /
/// `vertical-tiling: repeat`. Under Slint 1.19 tiling, 1 source pixel maps to 1 logical px.
pub(crate) fn render_fsm_dot_grid_tile(zoom: f64) -> FsmGraphImageBuffer {
    let clamped_zoom = if zoom.is_finite() {
        zoom.clamp(MIN_ZOOM, MAX_ZOOM)
    } else {
        1.0
    };
    let tile_px = (DOT_GRID_SPACING * clamped_zoom).round().clamp(8.0, 96.0) as u32;
    let mut canvas = LinearCanvas::new(tile_px, tile_px, COLOR_BG_INPUT);
    let dot_lin = srgb_rgb_to_linear(COLOR_BORDER_DEFAULT);
    let dot_r = (1.0 * clamped_zoom.clamp(0.75, 1.35)).max(0.8);
    let center = f64::from(tile_px) * 0.5;
    canvas.draw_aa_disc(center, center, dot_r, dot_lin, 0.72);
    FsmGraphImageBuffer {
        width: tile_px,
        height: tile_px,
        rgba: canvas.into_rgba_bytes(),
    }
}

/// Renders layered anti-aliased Bezier edges onto an overscanned transparent canvas
/// (with the dot-grid tiled separately on the GPU for zero-lag drag panning).
pub(crate) fn render_fsm_graph_edges(
    layout: &FsmGraphLayout,
    camera: FsmGraphCamera,
    dpr: f64,
) -> FsmGraphImageBuffer {
    let clamped_dpr = if dpr.is_finite() {
        dpr.clamp(MIN_DPR, MAX_DPR)
    } else {
        1.0
    };
    let vw = camera.viewport_w.clamp(MIN_VIEWPORT_W, MAX_VIEWPORT_W);
    let vh = camera.viewport_h.clamp(MIN_VIEWPORT_H, MAX_VIEWPORT_H);
    let render_w = vw + 2.0 * EDGE_CANVAS_OVERSCAN_PX;
    let render_h = vh + 2.0 * EDGE_CANVAS_OVERSCAN_PX;
    let raw_max = (render_w * clamped_dpr).max(render_h * clamped_dpr);
    let uniform_cap = if raw_max > MAX_BUFFER_DIM {
        MAX_BUFFER_DIM / raw_max
    } else {
        1.0
    };
    let scale = clamped_dpr * uniform_cap;
    let buf_w = (render_w * scale).round().max(1.0) as u32;
    let buf_h = (render_h * scale).round().max(1.0) as u32;
    let render_scale = EdgeRenderScale {
        visual_scale: scale,
        scale_x: f64::from(buf_w) / render_w,
        scale_y: f64::from(buf_h) / render_h,
    };

    let render_cam = FsmGraphCamera {
        zoom: camera.zoom,
        pan_x: camera.pan_x + EDGE_CANVAS_OVERSCAN_PX,
        pan_y: camera.pan_y + EDGE_CANVAS_OVERSCAN_PX,
        viewport_w: render_w,
        viewport_h: render_h,
    };

    let mut canvas = LinearCanvas::new_transparent(buf_w, buf_h);
    let wire_lin = srgb_rgb_to_linear(COLOR_BORDER_WIRE);
    let secondary_lin = srgb_rgb_to_linear(COLOR_TEXT_SECONDARY);
    let info_lin = srgb_rgb_to_linear(COLOR_INFO);
    let accent_lin = srgb_rgb_to_linear(COLOR_ACCENT);

    let mut scratch = Vec::new();
    let visual_scale = scale * camera.zoom.clamp(0.55, 1.45);
    let is_special = |e: &FsmGraphEdgeLayout| -> bool {
        matches!(e.kind, FsmEdgeKind::BackEdge | FsmEdgeKind::SelfLoop) || e.has_transition_region
    };

    // Layer 1: unselected, unrelated edges.
    for edge in &layout.edges {
        if edge.is_selected || edge.is_connected_to_selected_state {
            continue;
        }
        let (color, opacity) = if is_special(edge) {
            (info_lin, 0.62)
        } else {
            (wire_lin, 0.85)
        };
        draw_edge_stroke_and_arrow(
            &mut canvas,
            edge,
            render_cam,
            render_scale,
            EdgeStrokeStyle {
                half_thickness: 0.95 * visual_scale,
                color_lin: color,
                opacity,
                draw_glow: false,
            },
            &mut scratch,
        );
    }

    // Layer 2: edges connected to the currently selected state.
    for edge in &layout.edges {
        if edge.is_selected || !edge.is_connected_to_selected_state {
            continue;
        }
        let color = if is_special(edge) {
            info_lin
        } else {
            secondary_lin
        };
        draw_edge_stroke_and_arrow(
            &mut canvas,
            edge,
            render_cam,
            render_scale,
            EdgeStrokeStyle {
                half_thickness: 1.25 * visual_scale,
                color_lin: color,
                opacity: 0.94,
                draw_glow: false,
            },
            &mut scratch,
        );
    }

    // Layer 3: selected edge rendered on top with subtle glow + vivid accent stroke.
    for edge in &layout.edges {
        if !edge.is_selected {
            continue;
        }
        draw_edge_stroke_and_arrow(
            &mut canvas,
            edge,
            render_cam,
            render_scale,
            EdgeStrokeStyle {
                half_thickness: 1.65 * visual_scale,
                color_lin: accent_lin,
                opacity: 1.0,
                draw_glow: true,
            },
            &mut scratch,
        );
    }

    FsmGraphImageBuffer {
        width: buf_w,
        height: buf_h,
        rgba: canvas.into_rgba_bytes(),
    }
}

/// Renders an already-computed world-space `FsmGraphLayout` with the given camera/viewport.
pub(crate) fn build_fsm_graph_projection_from_layout(
    layout: FsmGraphLayout,
    camera_override: Option<FsmGraphCamera>,
    viewport_size: (f64, f64),
    dpr: f64,
) -> FsmGraphProjectionView {
    let camera = camera_override.unwrap_or_else(|| {
        compute_fit_camera(
            layout.canvas_width,
            layout.canvas_height,
            viewport_size.0,
            viewport_size.1,
        )
    });
    let image = render_fsm_graph_edges(&layout, camera, dpr);
    let dot_grid_tile = render_fsm_dot_grid_tile(camera.zoom);
    let dot_grid_tile_size = f64::from(dot_grid_tile.width);
    FsmGraphProjectionView {
        layout,
        camera,
        image,
        dot_grid_tile,
        dot_grid_tile_size,
        edge_overscan: EDGE_CANVAS_OVERSCAN_PX,
    }
}

/// Computes layout and renders the HiDPI overscanned transparent edges + dot-grid tile.
#[cfg(test)]
pub(crate) fn build_fsm_graph_projection(
    fsm: Option<&MusicFsmView>,
    selected_state_id: Option<&str>,
    selected_edge_key: Option<(&str, usize)>,
    selected_global_edge_index: Option<usize>,
    camera_override: Option<FsmGraphCamera>,
    viewport_size: (f64, f64),
    dpr: f64,
) -> FsmGraphProjectionView {
    let empty_fsm = MusicFsmView::default();
    let target = fsm.unwrap_or(&empty_fsm);
    let layout = compute_fsm_graph_layout(
        target,
        selected_state_id,
        selected_edge_key,
        selected_global_edge_index,
    );
    build_fsm_graph_projection_from_layout(layout, camera_override, viewport_size, dpr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_core::operations::MusicStateNode;

    fn node(id: &str, edges: Vec<MusicTransitionEdge>) -> MusicStateNode {
        MusicStateNode {
            id: id.to_string(),
            sound_id: "score".to_string(),
            sequencer_region: id.to_string(),
            active_snapshot: None,
            edges,
        }
    }

    fn edge(target: &str, sync_rule: QuantizeType) -> MusicTransitionEdge {
        MusicTransitionEdge {
            target_state: target.to_string(),
            conditions: Vec::new(),
            sync_rule,
            interruptable: true,
            crossfade_duration: None,
            transition_region_name: None,
            stinger_id: None,
        }
    }

    fn assert_no_node_overlaps(layout: &FsmGraphLayout) {
        for i in 0..layout.nodes.len() {
            for j in (i + 1)..layout.nodes.len() {
                let a = &layout.nodes[i];
                let b = &layout.nodes[j];
                let sep_x = a.x + a.width <= b.x || b.x + b.width <= a.x;
                let sep_y = a.y + a.height <= b.y || b.y + b.height <= a.y;
                assert!(
                    sep_x || sep_y,
                    "nodes '{}' and '{}' overlap: ({}, {}, {}, {}) vs ({}, {}, {}, {})",
                    a.state_id,
                    b.state_id,
                    a.x,
                    a.y,
                    a.width,
                    a.height,
                    b.x,
                    b.y,
                    b.width,
                    b.height
                );
            }
        }
    }

    fn count_layer_crossings(layout: &FsmGraphLayout, left_layer: usize) -> usize {
        let pos: BTreeMap<&str, usize> = layout
            .nodes
            .iter()
            .map(|n| (n.state_id.as_str(), n.order_in_layer))
            .collect();
        let layer_of: BTreeMap<&str, usize> = layout
            .nodes
            .iter()
            .map(|n| (n.state_id.as_str(), n.layer))
            .collect();
        let segs: Vec<(usize, usize)> = layout
            .edges
            .iter()
            .filter(|e| {
                layer_of.get(e.source_state_id.as_str()) == Some(&left_layer)
                    && layer_of.get(e.target_state_id.as_str()) == Some(&(left_layer + 1))
            })
            .filter_map(|e| {
                Some((
                    *pos.get(e.source_state_id.as_str())?,
                    *pos.get(e.target_state_id.as_str())?,
                ))
            })
            .collect();
        let mut crossings = 0usize;
        for i in 0..segs.len() {
            for j in (i + 1)..segs.len() {
                let (u1, v1) = segs[i];
                let (u2, v2) = segs[j];
                if (u1 < u2 && v1 > v2) || (u1 > u2 && v1 < v2) {
                    crossings += 1;
                }
            }
        }
        crossings
    }

    #[test]
    fn linear_chain_assigns_sequential_layers_and_forward_arrows() {
        let fsm = MusicFsmView {
            initial_state: "a".to_string(),
            global_edges: Vec::new(),
            states: BTreeMap::from([
                (
                    "a".to_string(),
                    node("a", vec![edge("b", QuantizeType::NextBar)]),
                ),
                (
                    "b".to_string(),
                    node("b", vec![edge("c", QuantizeType::NextBeat)]),
                ),
                ("c".to_string(), node("c", Vec::new())),
            ]),
        };

        let layout = compute_fsm_graph_layout(&fsm, Some("b"), Some(("a", 0)), None);
        assert_no_node_overlaps(&layout);

        let a = layout.nodes.iter().find(|n| n.state_id == "a").unwrap();
        let b = layout.nodes.iter().find(|n| n.state_id == "b").unwrap();
        let c = layout.nodes.iter().find(|n| n.state_id == "c").unwrap();
        assert_eq!((a.layer, b.layer, c.layer), (0, 1, 2));
        assert!(a.x < b.x && b.x < c.x);
        assert!(a.is_initial && !b.is_initial);
        assert!(b.is_selected);

        assert_eq!(layout.edges.len(), 2);
        for e in &layout.edges {
            assert_eq!(e.kind, FsmEdgeKind::Forward);
            let (tx, _) = bezier_derivative(e.p0, e.p1, e.p2, e.p3, 1.0);
            assert!(
                tx > 0.0,
                "expected forward arrival tangent for {} -> {}",
                e.source_state_id,
                e.target_state_id
            );
            assert!(e.label_x >= 0.0 && e.label_x <= layout.canvas_width);
            assert!(e.label_y >= 0.0 && e.label_y <= layout.canvas_height);
        }
        assert!(
            layout
                .edges
                .iter()
                .any(|e| e.source_state_id == "a" && e.is_selected)
        );
    }

    #[test]
    fn diamond_and_crossing_graph_reduces_crossings_deterministically() {
        let fsm = MusicFsmView {
            initial_state: "start".to_string(),
            global_edges: Vec::new(),
            states: BTreeMap::from([
                (
                    "start".to_string(),
                    node(
                        "start",
                        vec![
                            edge("a", QuantizeType::NextBar),
                            edge("b", QuantizeType::NextBar),
                        ],
                    ),
                ),
                (
                    "a".to_string(),
                    node("a", vec![edge("z_top", QuantizeType::NextBar)]),
                ),
                (
                    "b".to_string(),
                    node("b", vec![edge("m_bot", QuantizeType::NextBar)]),
                ),
                ("m_bot".to_string(), node("m_bot", Vec::new())),
                ("z_top".to_string(), node("z_top", Vec::new())),
            ]),
        };

        let first = compute_fsm_graph_layout(&fsm, None, None, None);
        let second = compute_fsm_graph_layout(&fsm, None, None, None);
        assert_eq!(first, second);
        assert_no_node_overlaps(&first);
        assert_eq!(count_layer_crossings(&first, 1), 0);
    }

    #[test]
    fn cycles_bidirectional_self_loop_and_unreachable_are_separated_and_bounded() {
        let fsm = MusicFsmView {
            initial_state: "explore".to_string(),
            global_edges: vec![edge("combat", QuantizeType::Immediate)],
            states: BTreeMap::from([
                (
                    "explore".to_string(),
                    node(
                        "explore",
                        vec![
                            edge("combat", QuantizeType::NextBar),
                            edge("explore", QuantizeType::NextBeat),
                        ],
                    ),
                ),
                (
                    "combat".to_string(),
                    node(
                        "combat",
                        vec![
                            edge("explore", QuantizeType::NextBar),
                            edge("boss", QuantizeType::Immediate),
                        ],
                    ),
                ),
                (
                    "boss".to_string(),
                    node("boss", vec![edge("explore", QuantizeType::NextBar)]),
                ),
                ("orphan".to_string(), node("orphan", Vec::new())),
            ]),
        };

        let layout = compute_fsm_graph_layout(&fsm, None, None, Some(0));
        assert_no_node_overlaps(&layout);
        assert!(layout.has_back_edge);
        assert_eq!(layout.unreachable_count, 1);

        let orphan = layout
            .nodes
            .iter()
            .find(|n| n.state_id == "orphan")
            .unwrap();
        assert!(orphan.is_unreachable);

        let combat = layout
            .nodes
            .iter()
            .find(|n| n.state_id == "combat")
            .unwrap();
        assert!(combat.is_global_target);

        let ab = layout
            .edges
            .iter()
            .find(|e| e.source_state_id == "explore" && e.target_state_id == "combat")
            .unwrap();
        let ba = layout
            .edges
            .iter()
            .find(|e| e.source_state_id == "combat" && e.target_state_id == "explore")
            .unwrap();
        assert_eq!(ab.kind, FsmEdgeKind::Bidirectional);
        assert_eq!(ba.kind, FsmEdgeKind::Bidirectional);
        assert!(
            (ab.label_y - ba.label_y).abs() >= 20.0,
            "bidirectional labels too close: {} vs {}",
            ab.label_y,
            ba.label_y
        );

        let self_loop = layout
            .edges
            .iter()
            .find(|e| e.source_state_id == "explore" && e.target_state_id == "explore")
            .unwrap();
        assert_eq!(self_loop.kind, FsmEdgeKind::SelfLoop);
        assert!(self_loop.label_y >= 0.0);

        let back = layout
            .edges
            .iter()
            .find(|e| e.source_state_id == "boss" && e.target_state_id == "explore")
            .unwrap();
        assert_eq!(back.kind, FsmEdgeKind::BackEdge);
        assert!(back.label_y <= layout.canvas_height);

        for n in &layout.nodes {
            assert!(n.x >= 0.0 && n.x + n.width <= layout.canvas_width);
            assert!(n.y >= 0.0 && n.y + n.height <= layout.canvas_height);
        }
    }

    fn assert_chips_clear_of_nodes_tips_and_other_chips(layout: &FsmGraphLayout) {
        let mut boxes = Vec::with_capacity(layout.edges.len());
        for e in &layout.edges {
            let (hw, hh) = estimate_chip_half_size(&e.chip_label);
            let x0 = e.label_x - hw;
            let y0 = e.label_y - hh;
            let x1 = e.label_x + hw;
            let y1 = e.label_y + hh;

            for n in &layout.nodes {
                assert!(
                    !aabbs_overlap((x0, y0, x1, y1), (n.x, n.y, n.x + n.width, n.y + n.height)),
                    "chip '{}' ({x0:.1},{y0:.1})-({x1:.1},{y1:.1}) overlaps node '{}' ({:.1},{:.1})-({:.1},{:.1})",
                    e.chip_label,
                    n.state_id,
                    n.x,
                    n.y,
                    n.x + n.width,
                    n.y + n.height
                );
            }

            for tip in layout.edges.iter().map(|other| other.p3) {
                let d = point_to_aabb_distance(tip.0, tip.1, x0, y0, x1, y1);
                assert!(
                    d >= CHIP_TIP_CLEARANCE - 1e-6,
                    "chip '{}' too close to arrowhead tip ({:.1},{:.1}): dist={d:.2}",
                    e.chip_label,
                    tip.0,
                    tip.1
                );
            }

            boxes.push((e.chip_label.as_str(), x0, y0, x1, y1));
        }

        for i in 0..boxes.len() {
            for j in (i + 1)..boxes.len() {
                let (la, ax0, ay0, ax1, ay1) = boxes[i];
                let (lb, bx0, by0, bx1, by1) = boxes[j];
                assert!(
                    !aabbs_overlap((ax0, ay0, ax1, ay1), (bx0, by0, bx1, by1)),
                    "chips '{la}' and '{lb}' overlap"
                );
            }
        }
    }

    #[test]
    fn hidpi_renderer_produces_exact_dimensions_and_aa_accent_pixels() {
        let mut tr_edge = edge(
            "combat",
            QuantizeType::NextGridDivision {
                division: GridDivision::Eighth,
            },
        );
        tr_edge.transition_region_name = Some("bridge".to_string());
        let fsm = MusicFsmView {
            initial_state: "explore".to_string(),
            global_edges: Vec::new(),
            states: BTreeMap::from([
                ("explore".to_string(), node("explore", vec![tr_edge])),
                ("combat".to_string(), node("combat", Vec::new())),
            ]),
        };

        let layout = compute_fsm_graph_layout(&fsm, Some("explore"), Some(("explore", 0)), None);
        assert!(layout.has_bridge_edge);
        assert_eq!(layout.edges[0].chip_label, "1/8 · TRN");
        assert_chips_clear_of_nodes_tips_and_other_chips(&layout);

        for (vw, vh, dpr) in [
            (600.0, 320.0, 1.0),
            (960.0, 380.0, 1.5),
            (1200.0, 420.0, 2.0),
        ] {
            let cam = compute_fit_camera(layout.canvas_width, layout.canvas_height, vw, vh);
            let img = render_fsm_graph_edges(&layout, cam, dpr);
            let expected_w = ((vw + 2.0 * EDGE_CANVAS_OVERSCAN_PX) * dpr).round() as u32;
            let expected_h = ((vh + 2.0 * EDGE_CANVAS_OVERSCAN_PX) * dpr).round() as u32;
            assert_eq!(img.width, expected_w);
            assert_eq!(img.height, expected_h);
            assert_eq!(img.rgba.len(), img.width as usize * img.height as usize * 4);

            // Corners of the overscanned edge canvas must be completely transparent.
            assert_eq!(img.rgba[3], 0);
            let last_a = img.rgba.len() - 1;
            assert_eq!(img.rgba[last_a], 0);

            let mut accent_pixels = 0usize;
            for px in img.rgba.as_chunks::<4>().0 {
                if px[3] > 180 && px[0] > 180 && px[1] > 60 && px[2] < 80 {
                    accent_pixels += 1;
                }
            }
            assert!(
                accent_pixels > 20,
                "expected visible accent edge/arrowhead pixels at dpr={dpr}, got {accent_pixels}"
            );
        }

        // Single-tile dot-grid helper across zoom bounds.
        for zoom in [0.40, 1.0, 1.5, 2.0] {
            let tile = render_fsm_dot_grid_tile(zoom);
            let expected = (DOT_GRID_SPACING * zoom).round().clamp(8.0, 96.0) as u32;
            assert_eq!((tile.width, tile.height), (expected, expected));
            assert_eq!(tile.rgba.len(), expected as usize * expected as usize * 4);
            // Corner pixel is background color; center pixel contains the AA dot.
            assert_eq!(
                &tile.rgba[0..4],
                &[COLOR_BG_INPUT[0], COLOR_BG_INPUT[1], COLOR_BG_INPUT[2], 255]
            );
            let c = (expected as usize / 2) * expected as usize + (expected as usize / 2);
            let ci = c * 4;
            assert!(
                tile.rgba[ci] > COLOR_BG_INPUT[0],
                "expected center dot pixel at zoom={zoom}"
            );
        }

        // Empty and single-node FSMs plus dangling edge targets must never panic.
        let empty = build_fsm_graph_projection(None, None, None, None, None, (720.0, 340.0), 1.5);
        assert!(empty.image.width > 0 && empty.image.height > 0);

        let dangling = MusicFsmView {
            initial_state: "solo".to_string(),
            global_edges: Vec::new(),
            states: BTreeMap::from([(
                "solo".to_string(),
                node(
                    "solo",
                    vec![edge("missing_target", QuantizeType::Immediate)],
                ),
            )]),
        };
        let proj = build_fsm_graph_projection(
            Some(&dangling),
            Some("solo"),
            None,
            None,
            None,
            (720.0, 340.0),
            1.0,
        );
        assert_eq!(proj.layout.nodes.len(), 1);
        assert!(proj.layout.edges.is_empty());
        assert!(proj.image.width > 0 && proj.image.height > 0);
    }

    #[test]
    fn arrowhead_symmetry_and_alignment_for_horizontal_and_diagonal_edges() {
        let test_cases = [
            // Horizontal forward edge
            (
                (100.0, 120.0),
                (160.0, 120.0),
                (220.0, 120.0),
                (280.0, 120.0),
            ),
            // Diagonal downward edge
            ((100.0, 80.0), (180.0, 80.0), (200.0, 200.0), (280.0, 200.0)),
        ];

        for (p0, p1, p2, p3) in test_cases {
            let layout = FsmGraphLayout {
                nodes: Vec::new(),
                edges: vec![FsmGraphEdgeLayout {
                    source_state_id: "a".to_string(),
                    target_state_id: "b".to_string(),
                    edge_index: 0,
                    kind: FsmEdgeKind::Forward,
                    has_transition_region: false,
                    has_stinger: false,
                    condition_count: 0,
                    chip_label: "Bar".to_string(),
                    p0,
                    p1,
                    p2,
                    p3,
                    label_x: 190.0,
                    label_y: 80.0,
                    is_selected: true,
                    is_connected_to_selected_state: true,
                }],
                global_edges: Vec::new(),
                canvas_width: 400.0,
                canvas_height: 300.0,
                state_count: 0,
                state_edge_count: 1,
                global_edge_count: 0,
                unreachable_count: 0,
                has_back_edge: false,
                has_bridge_edge: false,
            };
            let cam = FsmGraphCamera {
                zoom: 1.0,
                pan_x: 0.0,
                pan_y: 0.0,
                viewport_w: 400.0,
                viewport_h: 300.0,
            };
            // Render on clean canvas directly via draw_edge_stroke_and_arrow (no dot-grid noise).
            let mut canvas = LinearCanvas::new(400, 300, COLOR_BG_INPUT);
            let mut scratch = Vec::new();
            draw_edge_stroke_and_arrow(
                &mut canvas,
                &layout.edges[0],
                cam,
                EdgeRenderScale {
                    visual_scale: 1.0,
                    scale_x: 1.0,
                    scale_y: 1.0,
                },
                EdgeStrokeStyle {
                    half_thickness: 1.5,
                    color_lin: srgb_rgb_to_linear(COLOR_ACCENT),
                    opacity: 1.0,
                    draw_glow: false,
                },
                &mut scratch,
            );
            let rgba = canvas.into_rgba_bytes();

            // Compute arrival axis from Bezier tangent at t=1.
            let mut full_pts = Vec::with_capacity(BEZIER_SAMPLE_SEGMENTS + 1);
            for i in 0..=BEZIER_SAMPLE_SEGMENTS {
                full_pts.push(eval_bezier(
                    p0,
                    p1,
                    p2,
                    p3,
                    i as f64 / BEZIER_SAMPLE_SEGMENTS as f64,
                ));
            }
            let base_pt = point_back_along_polyline(&full_pts, 11.5).unwrap().1;
            let len = (p3.0 - base_pt.0).hypot(p3.1 - base_pt.1);
            let dir = ((p3.0 - base_pt.0) / len, (p3.1 - base_pt.1) / len);
            let perp = (-dir.1, dir.0);

            let mut perp_weighted = 0.0_f64;
            let mut weight_sum = 0.0_f64;
            let mut pos_w = 0.0_f64;
            let mut neg_w = 0.0_f64;
            for y in 0..300usize {
                let py = y as f64 + 0.5;
                for x in 0..400usize {
                    let px = x as f64 + 0.5;
                    let rel_x = px - p3.0;
                    let rel_y = py - p3.1;
                    let along = -(rel_x * dir.0 + rel_y * dir.1);
                    let across = rel_x * perp.0 + rel_y * perp.1;
                    if (0.0..=11.0).contains(&along) && across.abs() <= 8.0 {
                        let i = (y * 400 + x) * 4;
                        let w = f64::from(rgba[i].saturating_sub(COLOR_BG_INPUT[0]));
                        if w > 0.0 {
                            perp_weighted += across * w;
                            weight_sum += w;
                            if across > 0.0 {
                                pos_w += w;
                            } else if across < 0.0 {
                                neg_w += w;
                            }
                        }
                    }
                }
            }
            assert!(weight_sum > 0.0);
            let centroid_perp = perp_weighted / weight_sum;
            assert!(
                centroid_perp.abs() <= 0.5,
                "arrowhead centroid off centerline by {centroid_perp:.3}px"
            );
            let ratio = pos_w.min(neg_w) / pos_w.max(neg_w).max(1.0);
            assert!(
                ratio >= 0.85,
                "arrowhead side coverage imbalanced: pos={pos_w:.1}, neg={neg_w:.1}"
            );
        }
    }

    #[test]
    fn all_topologies_maintain_zero_chip_node_and_arrowhead_overlap() {
        let fsm = MusicFsmView {
            initial_state: "explore".to_string(),
            global_edges: vec![edge("combat", QuantizeType::Immediate)],
            states: BTreeMap::from([
                (
                    "explore".to_string(),
                    node(
                        "explore",
                        vec![
                            edge("tense", QuantizeType::NextBar),
                            edge("explore", QuantizeType::NextBeat),
                        ],
                    ),
                ),
                (
                    "tense".to_string(),
                    node(
                        "tense",
                        vec![
                            edge("explore", QuantizeType::Immediate),
                            edge("combat", QuantizeType::NextBar),
                        ],
                    ),
                ),
                (
                    "combat".to_string(),
                    node("combat", vec![edge("explore", QuantizeType::NextBar)]),
                ),
                ("orphan".to_string(), node("orphan", Vec::new())),
            ]),
        };

        let layout = compute_fsm_graph_layout(&fsm, None, None, None);
        assert_no_node_overlaps(&layout);
        assert_chips_clear_of_nodes_tips_and_other_chips(&layout);
    }

    #[test]
    fn release_continuity_zero_pixel_drift_on_integer_pan() {
        let fsm = MusicFsmView {
            initial_state: "explore".to_string(),
            global_edges: vec![edge("combat", QuantizeType::Immediate)],
            states: BTreeMap::from([
                (
                    "explore".to_string(),
                    node("explore", vec![edge("combat", QuantizeType::NextBar)]),
                ),
                (
                    "combat".to_string(),
                    node("combat", vec![edge("explore", QuantizeType::NextBeat)]),
                ),
            ]),
        };

        let layout = compute_fsm_graph_layout(&fsm, Some("explore"), None, None);
        let vw = 821.0;
        let vh = 377.0;
        let dx = 37.0;
        let dy = -23.0;

        for &dpr in &[1.0_f64, 1.5, 2.0] {
            let before = compute_fit_camera(layout.canvas_width, layout.canvas_height, vw, vh);
            assert_eq!(before.pan_x.fract(), 0.0, "fit pan_x must be integer");
            assert_eq!(before.pan_y.fract(), 0.0, "fit pan_y must be integer");

            let after = FsmGraphCamera {
                pan_x: before.pan_x + dx,
                pan_y: before.pan_y + dy,
                ..before
            };

            // Node and edge-chip Slint screen coordinates shift by exact (dx, dy) with 0.0 error.
            for n in &layout.nodes {
                let b = before.slint_node_screen_rect(n);
                let a = after.slint_node_screen_rect(n);
                assert_eq!(a.0 - b.0, dx, "node x drift at dpr={dpr}");
                assert_eq!(a.1 - b.1, dy, "node y drift at dpr={dpr}");
                assert_eq!(a.2, b.2);
                assert_eq!(a.3, b.3);
            }
            for e in &layout.edges {
                let b = before.slint_chip_screen_center(e);
                let a = after.slint_chip_screen_center(e);
                assert_eq!(a.0 - b.0, dx, "chip x drift at dpr={dpr}");
                assert_eq!(a.1 - b.1, dy, "chip y drift at dpr={dpr}");
            }

            // Fill-matched physical pixel shift satisfies new_edge_px == old_edge_px + dx * scale_x.
            let render_w = vw + 2.0 * EDGE_CANVAS_OVERSCAN_PX;
            let render_h = vh + 2.0 * EDGE_CANVAS_OVERSCAN_PX;
            let buf_w = (render_w * dpr).round().max(1.0) as u32;
            let buf_h = (render_h * dpr).round().max(1.0) as u32;
            let scale_x = f64::from(buf_w) / render_w;
            let scale_y = f64::from(buf_h) / render_h;

            for e in &layout.edges {
                let old_px = (
                    (e.p3.0 * before.zoom + before.pan_x + EDGE_CANVAS_OVERSCAN_PX) * scale_x,
                    (e.p3.1 * before.zoom + before.pan_y + EDGE_CANVAS_OVERSCAN_PX) * scale_y,
                );
                let new_px = (
                    (e.p3.0 * after.zoom + after.pan_x + EDGE_CANVAS_OVERSCAN_PX) * scale_x,
                    (e.p3.1 * after.zoom + after.pan_y + EDGE_CANVAS_OVERSCAN_PX) * scale_y,
                );
                assert!(
                    ((new_px.0 - old_px.0) - dx * scale_x).abs() < 1e-9,
                    "edge physical x drift at dpr={dpr}"
                );
                assert!(
                    ((new_px.1 - old_px.1) - dy * scale_y).abs() < 1e-9,
                    "edge physical y drift at dpr={dpr}"
                );
            }

            // For integer DPRs (1.0, 2.0), the rasterized RGBA buffer shifts bit-identically.
            if dpr.fract() == 0.0 {
                let img_before = render_fsm_graph_edges(&layout, before, dpr);
                let img_after = render_fsm_graph_edges(&layout, after, dpr);
                assert_eq!(img_before.width, img_after.width);
                assert_eq!(img_before.height, img_after.height);
                let sdx = (dx * dpr).round() as i32;
                let sdy = (dy * dpr).round() as i32;
                let w = img_before.width as i32;
                let h = img_before.height as i32;
                let mut compared_nonzero = 0usize;
                for y in 0..h {
                    let ny = y + sdy;
                    if !(0..h).contains(&ny) {
                        continue;
                    }
                    for x in 0..w {
                        let nx = x + sdx;
                        if !(0..w).contains(&nx) {
                            continue;
                        }
                        let bi = ((y * w + x) * 4) as usize;
                        let ai = ((ny * w + nx) * 4) as usize;
                        assert_eq!(
                            &img_before.rgba[bi..bi + 4],
                            &img_after.rgba[ai..ai + 4],
                            "pixel mismatch at ({x},{y}) -> ({nx},{ny}) for dpr={dpr}"
                        );
                        if img_before.rgba[bi + 3] > 0 {
                            compared_nonzero += 1;
                        }
                    }
                }
                assert!(
                    compared_nonzero > 0,
                    "expected rendered edge pixels at dpr={dpr}"
                );
            }
        }
    }
}
