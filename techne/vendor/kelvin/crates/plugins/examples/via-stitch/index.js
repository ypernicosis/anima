const outline = kelvin.board.outline();
if (!outline.closed || outline.polygons.length === 0) throw new Error("the board has no closed outline on Edge.Cuts");

const spacing = mm(params.spacing_mm);
const inset = mm(params.inset_mm);
if ((params.diameter_mm > 0) !== (params.drill_mm > 0)) throw new Error("give both diameter_mm and drill_mm, or leave both at 0");
const size = params.diameter_mm > 0 ? { diameter: mm(params.diameter_mm), drill: mm(params.drill_mm) } : {};

const edges = (ring) => ring.map((from, i) => [from, ring[(i + 1) % ring.length]]);
const rings = outline.polygons.flatMap((polygon) => (params.cutouts ? [polygon.outline, ...polygon.holes] : [polygon.outline]));
const allEdges = outline.polygons.flatMap((polygon) => [polygon.outline, ...polygon.holes]).flatMap(edges);

const inside = ([x, y], ring) =>
  edges(ring).reduce((odd, [[x1, y1], [x2, y2]]) => (y1 > y !== y2 > y && x < x1 + ((y - y1) / (y2 - y1)) * (x2 - x1) ? !odd : odd), false);
const onBoard = (point) =>
  outline.polygons.some((polygon) => inside(point, polygon.outline) && !polygon.holes.some((hole) => inside(point, hole)));

const edgeDistance = ([x, y]) =>
  allEdges.reduce((best, [[x1, y1], [x2, y2]]) => {
    const [dx, dy] = [x2 - x1, y2 - y1];
    const t = Math.max(0, Math.min(1, ((x - x1) * dx + (y - y1) * dy) / (dx * dx + dy * dy || 1)));
    return Math.min(best, Math.hypot(x - x1 - t * dx, y - y1 - t * dy));
  }, Infinity);

const along = (ring) => {
  const sides = edges(ring).map(([a, b]) => ({ a, b, length: Math.hypot(b[0] - a[0], b[1] - a[1]) }));
  const total = sides.reduce((sum, side) => sum + side.length, 0);
  const count = Math.floor(total / spacing);
  if (count === 0) return [];
  const step = total / count;
  const points = [];
  let walked = 0;
  let next = step / 2;
  for (const { a, b, length } of sides) {
    for (; next <= walked + length; next += step) {
      const t = (next - walked) / length;
      const [ux, uy] = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
      const [x, y] = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
      for (const side of [1, -1]) {
        const point = [Math.round(x - uy * inset * side), Math.round(y + ux * inset * side)];
        if (onBoard(point)) {
          points.push(point);
          break;
        }
      }
    }
    walked += length;
  }
  return points;
};

const chosen = [];
for (const point of rings.flatMap(along)) {
  if (edgeDistance(point) < inset * 0.98) continue;
  if (chosen.some(([x, y]) => Math.hypot(x - point[0], y - point[1]) < spacing * 0.6)) continue;
  chosen.push(point);
}

const layersOfNet = (covering) => new Set(covering.filter((zone) => zone.net === params.net).map((zone) => zone.layer)).size;
const coverage = kelvin.board.zonesAt(chosen);
const covered = chosen
  .map((at, i) => ({ at, nets: new Set(coverage[i].map((zone) => zone.net)), layers: layersOfNet(coverage[i]) }))
  .filter((spot) => spot.layers >= params.min_layers);
if (covered.length === 0) {
  throw new Error(`no position along the edge has filled copper of ${params.net} on ${params.min_layers} layers: fill the zones, or set min_layers to 1`);
}

const calls = covered.map(({ at, nets }) => ({
  command: "board.add_via",
  args: { at, ...size, allow_drc_violations: true, ...(nets.size > 1 ? { net: params.net } : {}) },
}));
const addAll = () => {
  for (;;) {
    try {
      return kelvin.apply(calls);
    } catch (error) {
      const index = Number(/calls\[(\d+)\]/.exec(error.target ?? "")?.[1] ?? NaN);
      if (!Number.isInteger(index) || !calls[index].args.net) throw error;
      delete calls[index].args.net;
    }
  }
};

const added = addAll().diff.added.filter((change) => change.kind === "via").map((change) => change.id);
const wrong = added.filter((id) => {
  const via = kelvin.properties(id);
  return via.NetName !== params.net || via["Automatically Update Net"] !== false;
});
if (wrong.length) kelvin.apply("item.delete", { ids: wrong });
const kept = new Set(added.filter((id) => !wrong.includes(id)));

if (params.refill) kelvin.apply("zone.fill", {});

const offending = [];
const report = kelvin.drc();
for (const violation of report.violations) {
  if (violation.severity !== "error") continue;
  const ours = violation.items.map((item) => item.id).filter((id) => kept.has(id));
  if (ours.length === 0) continue;
  kept.delete(ours[ours.length - 1]);
  offending.push(ours[ours.length - 1]);
}
if (offending.length) {
  kelvin.apply("item.delete", { ids: offending });
  if (params.refill) kelvin.apply("zone.fill", {});
}

if (kept.size === 0) {
  throw new Error(`no position took a via of net ${params.net}: ${covered.length} tried, ${offending.length} broke the design rules, ${wrong.length} sit on other copper`);
}
return {
  placed: kept.size,
  tried: covered.length,
  skipped: { no_zone: chosen.length - covered.length, other_copper: wrong.length, drc: offending.length },
};
