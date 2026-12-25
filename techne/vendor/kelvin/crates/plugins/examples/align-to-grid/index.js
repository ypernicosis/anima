const grid = mm(params.grid_mm);
const snap = (value) => Math.round(value / grid) * grid;

const parts = kelvin.footprints(params.refs);
const offGrid = parts
  .map((part) => ({ part, dx: snap(part.x) - part.x, dy: snap(part.y) - part.y }))
  .filter(({ dx, dy }) => dx !== 0 || dy !== 0);

const routed = new Set(kelvin.pads(params.refs).filter((pad) => pad.tracks > 0).map((pad) => pad.reference));
const held = [];
let moves = offGrid.filter(({ part }) => {
  if (kelvin.properties(part.id).Locked === true) held.push({ reference: part.reference, because: "it is locked" });
  else if (routed.has(part.reference) && !params.move_routed) held.push({ reference: part.reference, because: "tracks end on its pads and would stay behind" });
  else return true;
  return false;
});

const problems = () => {
  const report = kelvin.drc();
  const broken = params.move_routed ? report.violations : [...report.violations, ...report.unconnected];
  return broken.filter((violation) => violation.severity === "error");
};
const keyed = (violation) => `${violation.rule} ${violation.items.map((item) => item.id).sort().join(" ")}`;
const referenceIn = (text) => /(?:\bof|^Footprint)\s+([^\s\[\]]+)/.exec(text)?.[1];

const refill = (command) => {
  if (params.refill) kelvin.apply(command);
};
const move = () => {
  if (moves.length === 0) return;
  kelvin.apply(moves.map(({ part, dx, dy }) => ({ command: "item.move", args: { ids: [part.id], dx: `${dx}nm`, dy: `${dy}nm` } })));
  refill("zone.fill_dirty");
};

if (params.keep_rules && moves.length) {
  refill("zone.fill");
  const known = new Set(problems().map(keyed));
  for (;;) {
    const blamed = new Map();
    const attempt = kelvin.attempt(() => {
      move();
      for (const violation of problems()) {
        if (known.has(keyed(violation))) continue;
        const moved = violation.items.map((item) => referenceIn(item.text)).filter((reference) => moves.some(({ part }) => part.reference === reference));
        if (moved.length === 0) throw new Error(`the move adds a problem that names no moved part, so nothing moved: ${violation.text}`);
        for (const reference of moved) blamed.set(reference, violation.text.replace(/^\w+: /, ""));
      }
      return blamed.size === 0;
    });
    if (attempt.ok) break;
    if (attempt.error) throw attempt.error;
    held.push(...[...blamed].map(([reference, because]) => ({ reference, because })));
    moves = moves.filter(({ part }) => !blamed.has(part.reference));
    if (moves.length === 0) break;
  }
} else {
  move();
}

return {
  grid_mm: params.grid_mm,
  moved: moves.map(({ part, dx, dy }) => ({ reference: part.reference, to_mm: [toMm(part.x + dx), toMm(part.y + dy)] })),
  already_on_grid: parts.length - offGrid.length,
  held_back: held,
};
