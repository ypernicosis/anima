const report = kelvin.export.ibom({ file: params.file, tracks: params.tracks });
if (report.parts !== undefined) report.summary = [`${report.parts} parts in ${report.bom_lines} BOM lines`];
return report;
