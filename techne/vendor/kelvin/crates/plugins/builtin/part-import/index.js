const part = params.part.trim();
if (params.datasheet) {
  if (part) throw new Error("give a part or a datasheet, not both");
  const reading = kelvin.parts.specFromDatasheet({ file: params.datasheet, package: params.package, mpn: params.mpn });
  const report = kelvin.parts.create({ spec: reading.spec, replace: params.replace });
  return {
    summary: summarize(report, reading.notes.concat(report.notes)),
    symbol: report.symbol_id,
    footprint: report.footprint_id,
    package: reading.package,
    pins: reading.spec.pins.map((pin) => `${pin.number} ${pin.name} ${pin.type}`),
    read_from: { pin_table_page: reading.pin_table_page, land_pattern_page: reading.land_pattern_page, body_page: reading.body_page },
    clean: checked(report.verification),
    notes: reading.notes.concat(report.notes),
  };
}
if (!part) throw new Error("paste an LCSC number such as C25804, its product page or a part number, or choose a datasheet PDF");
let number = part;
if (!/^c\d+$/i.test(part) && !part.includes("lcsc.com/")) {
  const found = kelvin.parts.search(part, 8);
  if (!found.exact) {
    const near = found.parts.map((row) => `${row.number} ${row.mpn} (${row.package}, stock ${row.stock})`);
    throw new Error(near.length === 0 ? `no part is called ${part}` : `no part is exactly ${part}; paste one of: ${near.join("; ")}`);
  }
  number = found.parts[0].number;
}
const report = kelvin.parts.import({ number, replace: params.replace });
return {
  summary: summarize(report, report.notes),
  number: report.number,
  mpn: report.mpn,
  symbol: report.symbol_id,
  footprint: report.footprint_id,
  model: report.model,
  already_present: report.already_present,
  clean: checked(report.verification),
  notes: report.notes,
};

function checked(verification) {
  const messages = verification.pins_without_pad.map((pin) => `pin ${pin} has no pad`)
    .concat(verification.pads_without_pin.map((pad) => `pad ${pad} has no pin`), verification.symbol_messages, verification.footprint_messages);
  return messages.length === 0 ? true : messages;
}

function summarize(report, notes) {
  const verdict = checked(report.verification) === true ? "Symbol and footprint pass the library checks" : `Check: ${checked(report.verification).join("; ")}`;
  return [`Symbol ${report.symbol_id}`, `Footprint ${report.footprint_id}`, verdict, ...notes];
}
