const rails = { "Top/bottom": "top-bottom", "Left/right": "left-right", "All four": "frame", None: "none" };
const plan = kelvin.panel.plan({
  rows: params.rows,
  columns: params.columns,
  separation: params.separation === "V-score" ? "v-score" : "tabs",
  rails: rails[params.rails],
  rail: mm(params.rail_mm),
  gap: mm(params.gap_mm),
  tabs: params.tabs,
  tabWidth: mm(params.tab_mm),
  quarters: parseInt(params.turn, 10) / 90,
  alternate: params.alternate,
  fiducials: params.fiducials,
  tooling: mm(params.tooling_mm),
  house: params.house,
  also: params.also,
  alsoCopies: params.also_copies,
});
const box = ([x1, y1, x2, y2]) => [[x1, y1], [x2, y1], [x2, y2], [x1, y2]];
const shapes = plan.material.map((points) => ({ kind: "path", points, closed: true, tone: "cut" }));
for (const found of plan.tabs) {
  shapes.push({ kind: "path", points: box(found.box), closed: true, fill: true, tone: "tab" });
  for (const at of found.bites) shapes.push({ kind: "circle", at, radius: Math.round(plan.biteDrill / 2), tone: "drill", fill: true });
}
plan.boards.forEach((board, index) => {
  for (const points of board.rings) shapes.push({ kind: "path", points, closed: true, tone: "outline" });
  const [x1, y1, x2, y2] = board.box;
  shapes.push({ kind: "label", at: [Math.round((x1 + x2) / 2), Math.round((y1 + y2) / 2)], text: `B${index + 1}`, tone: "outline" });
});
for (const points of plan.scores) shapes.push({ kind: "path", points, tone: "mark" });
for (const at of plan.fiducials) {
  shapes.push({ kind: "circle", at, radius: mm(1), tone: "halo" });
  shapes.push({ kind: "circle", at, radius: mm(0.5), tone: "mark", fill: true });
}
for (const at of plan.tooling) shapes.push({ kind: "circle", at, radius: Math.round(plan.toolingDrill / 2), tone: "drill" });
for (const problem of plan.problems) {
  if (!problem.at) continue;
  const failed = problem.level === "error";
  shapes.push({ kind: "circle", at: problem.at, radius: mm(failed ? 1.5 : 0.8), tone: failed ? "blocked" : "tab" });
}
const count = (number, noun) => `${number} ${noun}${number === 1 ? "" : "s"}`;
const size = plan.size.map((side) => Number(toMm(side).toFixed(2)));
const separation = plan.scores.length > 0 ? count(plan.scores.length, "V-score line") : `${count(plan.tabs.length, "tab")}, ${count(plan.tabs.reduce((sum, tab) => sum + tab.bites.length, 0), "mouse-bite hole")}`;
return {
  shapes,
  facts: [`Panel of ${size[0]} x ${size[1]} mm with ${count(plan.boards.length, "board")}`, separation, `${count(plan.fiducials.length, "fiducial")}, ${count(plan.tooling.length, "tooling hole")}`],
  problems: plan.problems.map(({ level, text, at }) => (at ? { level, text, at } : { level, text })),
};
