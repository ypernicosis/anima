const report = kelvin.export.fab({
  house: params.house,
  folder: params.folder,
  smd_only: params.smd_only,
  drc: params.drc,
  refill: params.refill,
  view3d: params.view3d,
});
if (report.passed !== undefined) {
  const warned = report.problems.filter((row) => row.level === "warn").length;
  const failed = report.problems.filter((row) => row.level === "fail");
  report.summary = [`${report.house}: ${report.passed} checks pass, ${warned} warn, ${report.failed} fail`, ...failed.map((row) => `${row.check}: ${row.detail}`)];
}
return report;
