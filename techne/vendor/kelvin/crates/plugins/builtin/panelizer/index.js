const rails = { "Top/bottom": "top-bottom", "Left/right": "left-right", "All four": "frame", None: "none" };
const options = {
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
  drc: params.drc,
  output: params.output,
};
const report = kelvin.panel.write(options);
const failed = report.problems.filter((problem) => problem.level === "error");
const listed = (rows) => rows.map((row) => `${row.count} × ${row.title}`).join(", ");
const cut = ["Board edge clearance violation", "Silkscreen clipped by board edge"];
const missing = report.drc ? report.drc.missing.filter((row) => !(params.separation === "V-score" && cut.includes(row.title))) : [];
const checks = !report.drc ? ["DRC was not run"] : [
  report.drc.new === 0 ? "DRC: nothing new over the boards it is made of" : `DRC: ${report.drc.new} new: ${listed(report.drc.added)}`,
  ...(report.drc.lost ? [`DRC: ${report.drc.lost} violations of the source boards are not found on the panel: ${listed(report.drc.missing)}`] : []),
];
const size = report.size.map((side) => Number(toMm(side).toFixed(2)));
return {
  summary: [
    `Panel of ${size[0]} x ${size[1]} mm${failed.length === 0 ? "" : `, ${failed.length} ${failed.length === 1 ? "error" : "errors"}: ${failed[0].text}`}`,
    ...checks,
    ...failed.slice(1).map((problem) => problem.text),
    ...report.notes,
  ],
  board: report.board,
  files: report.files,
  size_mm: report.size.map((side) => Number(toMm(side).toFixed(3))),
  drc: report.drc,
  problems: report.problems.map(({ level, text }) => `${level}: ${text}`),
  notes: report.notes,
  dropped: report.dropped,
  clean: failed.length === 0 && (!report.drc || (report.drc.new === 0 && missing.length === 0)),
};
