"use strict";
(() => {
  const $ = (selector, root = document) => root.querySelector(selector);
  const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
  const element = (tag, properties = {}, ...children) => {
    const node = Object.assign(document.createElement(tag), properties);
    node.append(...children);
    return node;
  };
  const query = new URLSearchParams(location.hash.slice(1));
  const natural = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

  function fail(message) {
    const box = $("#failure");
    box.textContent = message;
    box.hidden = false;
  }

  async function unpack(text) {
    if (!("DecompressionStream" in window)) throw new Error("This browser cannot unpack the board data. Open the file in a current Chrome, Firefox, Edge or Safari.");
    const bytes = Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
    const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip"));
    return new Response(stream).json();
  }

  unpack($("#data").textContent.trim()).then(run).catch((error) => fail(error.message));

  function run(data) {
    const storageKey = "kelvin-ibom:" + data.file;
    const store = {
      read() {
        try { return JSON.parse(localStorage.getItem(storageKey)) || {}; } catch { return {}; }
      },
      write(value) {
        try { localStorage.setItem(storageKey, JSON.stringify(value)); } catch {}
      },
    };
    const saved = store.read();
    const [x0, y0, x1, y1] = data.bounds;
    const hasBack = data.parts.some((part) => part.back);
    const options = Object.assign({ silk: true, fab: false, pins: false, tracks: Boolean(data.tracks), dnp: false, dark: false, rotation: 0, side: hasBack ? "FB" : "F", split: null }, saved.options);
    if (query.has("side")) options.side = query.get("side");
    if (query.has("theme")) options.dark = query.get("theme") === "dark";
    if (query.has("rotate")) options.rotation = Number(query.get("rotate")) || 0;
    for (const name of ["silk", "fab", "pins", "tracks", "dnp"]) if (query.has(name)) options[name] = query.get(name) === "1";
    const checks = { sourced: new Set(saved.sourced), placed: new Set(saved.placed) };
    const state = { sort: { key: "refs", direction: 1 }, search: "", selected: null, focus: null, hover: null, net: 0, rows: [] };

    const groups = data.groups.map((group, index) => {
      const parts = [...group.refs].sort((a, b) => natural.compare(data.parts[a].ref, data.parts[b].ref));
      return Object.assign(group, {
        index,
        parts,
        key: [group.value, group.footprint, group.mpn, group.maker, group.lcsc, group.dnp ? "dnp" : ""].join("␟"),
        part: [group.lcsc, group.mpn].filter(Boolean).join(" "),
        haystack: [group.value, group.footprint, group.mpn, group.maker, group.lcsc, group.description, ...parts.map((at) => data.parts[at].ref)].join(" ").toLowerCase(),
      });
    });
    const refIndex = new Map(data.parts.map((part, at) => [part.ref.toLowerCase(), at]));
    const netIndex = new Map();
    data.nets.forEach((name, at) => {
      if (!name) return;
      netIndex.set(name.toLowerCase(), at);
      netIndex.set(name.toLowerCase().replace(/^\//, ""), at);
    });
    const searchedNet = () => (refIndex.has(state.search.toLowerCase()) ? 0 : netIndex.get(state.search.toLowerCase()) || 0);

    const persist = () => store.write({ options, sourced: [...checks.sourced], placed: [...checks.placed] });
    const onSide = (part) => options.side === "FB" || (options.side === "B") === part.back;

    $("#meta").textContent = [data.company, data.revision && "rev " + data.revision, data.date, `${((x1 - x0) / 1000).toFixed(1)} × ${((y1 - y0) / 1000).toFixed(1)} mm`].filter(Boolean).join(" · ");
    if (!data.tracks) $("#tracks-option").hidden = true;

    function visibleRows() {
      const words = state.search.toLowerCase().split(/\s+/).filter(Boolean);
      const net = searchedNet();
      const rows = [];
      for (const group of groups) {
        if (group.dnp && !options.dnp) continue;
        let here = group.parts.filter((at) => onSide(data.parts[at]));
        if (net) here = here.filter((at) => data.parts[at].pads.some((pad) => pad.n === net));
        else if (!words.every((word) => group.haystack.includes(word))) continue;
        if (!here.length) continue;
        rows.push({ group, here });
      }
      const { key, direction } = state.sort;
      const value = (row) => (key === "refs" ? data.parts[row.here[0]].ref : key === "count" ? row.here.length : row.group[key]);
      rows.sort((a, b) => direction * (key === "count" ? value(a) - value(b) : natural.compare(value(a), value(b))) || a.group.index - b.group.index);
      return rows;
    }

    function checkbox(kind, group) {
      const input = element("input", { type: "checkbox", checked: checks[kind].has(group.key) });
      input.dataset.kind = kind;
      input.setAttribute("aria-label", `${kind === "sourced" ? "Sourced" : "Placed"}: ${group.value} ${group.footprint}`);
      return element("td", { className: "check" }, element("label", {}, input));
    }

    function renderTable() {
      state.rows = visibleRows();
      const body = $("#rows");
      body.replaceChildren(
        ...state.rows.map(({ group, here }) => {
          const list = element("div", { className: "reference-list" });
          for (const at of here) {
            const ref = element("span", { className: "ref" + (state.focus === at ? " focus" : ""), textContent: data.parts[at].ref });
            ref.dataset.part = at;
            list.append(ref, " ");
          }
          const value = element("td", { className: "value", textContent: group.value });
          if (group.part) value.append(element("span", { className: "part-number", textContent: group.part, title: group.maker }));
          const row = element(
            "tr",
            { tabIndex: -1 },
            checkbox("sourced", group),
            checkbox("placed", group),
            element("td", { className: "refs" }, list),
            value,
            element("td", { className: "footprint", textContent: group.footprint, title: [group.footprint, group.description].filter(Boolean).join("\n") }),
            element("td", { className: "number", textContent: here.length }),
          );
          row.dataset.group = group.index;
          row.classList.toggle("placed", checks.placed.has(group.key));
          row.classList.toggle("dnp", group.dnp);
          row.setAttribute("aria-selected", state.selected === group.index);
          if (state.selected === group.index) row.tabIndex = 0;
          return row;
        }),
      );
      const empty = $("#empty");
      empty.hidden = state.rows.length > 0;
      empty.textContent = state.search ? `No part on this side matches “${state.search}”.` : "No parts on this side.";
      $$("thead th").forEach((cell) => {
        const button = $("button", cell);
        if (button && button.dataset.sort === state.sort.key) cell.setAttribute("aria-sort", state.sort.direction > 0 ? "ascending" : "descending");
        else cell.removeAttribute("aria-sort");
      });
      renderProgress();
    }

    function renderProgress() {
      const all = groups.filter((group) => !group.dnp);
      const total = all.reduce((sum, group) => sum + group.parts.length, 0);
      for (const meter of $$(".meter")) {
        const kind = meter.dataset.kind;
        const done = all.filter((group) => checks[kind].has(group.key)).reduce((sum, group) => sum + group.parts.length, 0);
        $(".count", meter).textContent = `${done} / ${total}`;
        $(".fill", meter).style.transform = `scaleX(${total ? done / total : 0})`;
      }
    }

    function markSelection() {
      for (const row of $$("#rows tr")) {
        const selected = Number(row.dataset.group) === state.selected;
        row.setAttribute("aria-selected", selected);
        row.tabIndex = selected ? 0 : -1;
        for (const ref of $$(".ref", row)) ref.classList.toggle("focus", Number(ref.dataset.part) === state.focus);
      }
    }

    function select(group, focus = null, reveal = false) {
      state.selected = group;
      state.focus = focus;
      markSelection();
      if (reveal) $(`#rows tr[data-group="${group}"]`)?.scrollIntoView({ block: "nearest" });
      overlay();
    }

    function toggle(kind, groupIndex, on) {
      const group = groups[groupIndex];
      const next = on ?? !checks[kind].has(group.key);
      checks[kind][next ? "add" : "delete"](group.key);
      const row = $(`#rows tr[data-group="${groupIndex}"]`);
      if (row) {
        $(`input[data-kind="${kind}"]`, row).checked = next;
        row.classList.toggle("placed", checks.placed.has(group.key));
      }
      persist();
      renderProgress();
      overlay();
    }

    const colors = {};
    function readColors() {
      const style = getComputedStyle(document.documentElement);
      for (const name of ["substrate", "outline", "silk", "fab", "pad", "hole", "copper", "lit", "lit-wash", "placed-wash", "net", "pin", "muted", "ink", "ground"]) colors[name] = style.getPropertyValue("--" + name).trim();
    }

    function polygon(path, points) {
      path.moveTo(points[0], points[1]);
      for (let i = 2; i < points.length; i += 2) path.lineTo(points[i], points[i + 1]);
      path.closePath();
    }

    function shapePaths(shapes) {
      const strokes = new Map();
      const stroke = (width) => strokes.get(width) || strokes.set(width, new Path2D()).get(width);
      for (const [width, points] of shapes.l) {
        const path = stroke(width);
        for (let i = 0; i < points.length; i += 4) {
          path.moveTo(points[i], points[i + 1]);
          path.lineTo(points[i + 2], points[i + 3]);
        }
      }
      for (const [x, y, radius, width, start, sweep] of shapes.a) {
        const path = stroke(width);
        const from = (start / 1800) * Math.PI;
        path.moveTo(x + radius * Math.cos(from), y + radius * Math.sin(from));
        path.arc(x, y, radius, from, from + (sweep / 1800) * Math.PI);
      }
      const fills = new Path2D();
      for (const points of shapes.p) polygon(fills, points);
      for (const [x, y, radius] of shapes.c) {
        fills.moveTo(x + radius, y);
        fills.arc(x, y, radius, 0, 2 * Math.PI);
      }
      return { strokes, fills };
    }

    function running(points) {
      for (let i = 2; i < points.length; i++) points[i] += points[i - 2];
    }

    function decoded(layer) {
      for (const shapes of [layer.dark, layer.clear]) {
        for (const [, points] of shapes.l) running(points);
        for (const points of shapes.p) running(points);
      }
      return layer;
    }

    const layerPaths = (layer) => ({ dark: shapePaths(layer.dark), clear: shapePaths(layer.clear) });

    function outlineLoops(edges) {
      const pieces = [];
      for (const [, points] of edges.dark.l) for (let i = 0; i < points.length; i += 4) pieces.push([[points[i], points[i + 1]], [points[i + 2], points[i + 3]]]);
      for (const [x, y, radius, , start, sweep] of edges.dark.a) {
        const steps = Math.max(2, Math.ceil(Math.abs(sweep) / 60));
        pieces.push(Array.from({ length: steps + 1 }, (_, i) => {
          const a = ((start + (sweep * i) / steps) / 1800) * Math.PI;
          return [x + radius * Math.cos(a), y + radius * Math.sin(a)];
        }));
      }
      const cell = (point) => `${Math.round(point[0] / 20)},${Math.round(point[1] / 20)}`;
      const ends = new Map();
      pieces.forEach((piece, i) => [piece[0], piece[piece.length - 1]].forEach((point) => {
        const key = cell(point);
        if (!ends.has(key)) ends.set(key, []);
        ends.get(key).push(i);
      }));
      const near = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]) < 30;
      const nextFrom = (point, used) => {
        for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) {
          const key = `${Math.round(point[0] / 20) + dx},${Math.round(point[1] / 20) + dy}`;
          for (const i of ends.get(key) || []) {
            if (used.has(i)) continue;
            if (near(pieces[i][0], point)) return [i, pieces[i]];
            if (near(pieces[i][pieces[i].length - 1], point)) return [i, [...pieces[i]].reverse()];
          }
        }
        return null;
      };
      const used = new Set();
      const path = new Path2D();
      let closed = 0;
      pieces.forEach((piece, i) => {
        if (used.has(i)) return;
        used.add(i);
        const loop = [...piece];
        for (let found; (found = nextFrom(loop[loop.length - 1], used)); ) {
          used.add(found[0]);
          loop.push(...found[1].slice(1));
        }
        if (loop.length > 2 && near(loop[0], loop[loop.length - 1])) {
          polygon(path, loop.flat());
          closed++;
        }
      });
      for (const points of edges.dark.p) {
        polygon(path, points);
        closed++;
      }
      for (const [x, y, radius, , , sweep] of edges.dark.a) if (Math.abs(sweep) >= 3600) {
        path.moveTo(x + radius, y);
        path.arc(x, y, radius, 0, 2 * Math.PI);
        closed++;
      }
      if (!closed) path.rect(x0, y0, x1 - x0, y1 - y0);
      return path;
    }

    function padPath(path, geometry) {
      const [kind] = geometry;
      if (kind === 0) {
        const [, x, y, radius] = geometry;
        path.moveTo(x + radius, y);
        path.arc(x, y, radius, 0, 2 * Math.PI);
      } else if (kind === 1) {
        const [, x, y, width, height, angle, radius] = geometry;
        const local = new Path2D();
        if (radius > 0 && local.roundRect) local.roundRect(-width / 2, -height / 2, width, height, radius);
        else local.rect(-width / 2, -height / 2, width, height);
        path.addPath(local, new DOMMatrix().translate(x, y).rotate(-angle));
      } else {
        for (const outline of geometry[1]) polygon(path, outline);
      }
    }

    function holePath(path, [x, y, width, height, angle]) {
      const local = new Path2D();
      const radius = Math.min(width, height) / 2;
      if (local.roundRect) local.roundRect(-width / 2, -height / 2, width, height, radius);
      else local.ellipse(0, 0, width / 2, height / 2, 0, 0, 2 * Math.PI);
      path.addPath(local, new DOMMatrix().translate(x, y).rotate(-angle));
    }

    const partPaths = data.parts.map((part) => {
      const box = new Path2D();
      polygon(box, part.box);
      const pads = [new Path2D(), new Path2D()];
      for (const pad of part.pads) for (const side of [0, 1]) if (pad.s & (1 << side)) padPath(pads[side], pad.g);
      return { box, pads };
    });

    const edges = decoded(data.edges);
    const outline = outlineLoops(edges);
    const edgePaths = layerPaths(edges);
    const boardPaths = [0, 1].map((side) => {
      const pads = new Path2D();
      const holes = new Path2D();
      const pins = new Path2D();
      data.parts.forEach((part) => {
        for (const pad of part.pads) {
          if (!(pad.s & (1 << side))) continue;
          padPath(pads, pad.g);
          if (pad.one) padPath(pins, pad.g);
          if (pad.h) holePath(holes, pad.h);
        }
      });
      const tracks = new Map();
      const vias = new Path2D();
      if (data.tracks) {
        for (const [layer, , width, ax, ay, bx, by] of data.tracks.segments) {
          if (layer !== side) continue;
          const path = tracks.get(width) || tracks.set(width, new Path2D()).get(width);
          path.moveTo(ax, ay);
          path.lineTo(bx, by);
        }
        for (const [x, y, diameter, drill] of data.tracks.vias) {
          vias.moveTo(x + diameter / 2, y);
          vias.arc(x, y, diameter / 2, 0, 2 * Math.PI);
          holes.moveTo(x + drill / 2, y);
          holes.arc(x, y, drill / 2, 0, 2 * Math.PI);
        }
      }
      let drawing = null;
      return { pads, holes, pins, tracks, vias, silk: layerPaths(decoded(data.silk[side])), fab: () => (drawing ??= layerPaths(decoded(data.fab[side]))) };
    });

    function drawShapes(context, paths, color, minimum) {
      context.strokeStyle = color;
      context.fillStyle = color;
      context.lineCap = "round";
      context.lineJoin = "round";
      for (const [width, path] of paths.strokes) {
        context.lineWidth = Math.max(width, minimum);
        context.stroke(path);
      }
      context.fill(paths.fills);
    }

    const panes = [];
    function buildPanes() {
      const board = $("#board");
      panes.splice(0).forEach((pane) => pane.observer.disconnect());
      board.replaceChildren();
      const sides = options.side === "FB" ? [0, 1] : [options.side === "B" ? 1 : 0];
      const size = board.getBoundingClientRect();
      const turned = options.rotation % 180 !== 0;
      const aspect = turned ? (y1 - y0) / (x1 - x0) : (x1 - x0) / (y1 - y0);
      const scaleFor = (width, height) => Math.min(width / aspect, height);
      board.classList.toggle("stacked", sides.length === 2 && scaleFor(size.width, size.height / 2) > scaleFor(size.width / 2, size.height));
      for (const side of sides) {
        const base = element("canvas");
        const top = element("canvas");
        top.setAttribute("aria-hidden", "true");
        base.setAttribute("role", "img");
        base.setAttribute("aria-label", side ? "Back of the board, seen from below" : "Front of the board");
        const node = element("div", { className: "pane" }, base, top, element("span", { className: "side", textContent: side ? "Back, seen from below" : "Front" }));
        board.append(node);
        const pane = { side, node, base, top, zoom: 1, panX: 0, panY: 0, width: 0, height: 0 };
        pane.observer = new ResizeObserver(() => {
          const rect = node.getBoundingClientRect();
          if (!rect.width || !rect.height) return;
          pane.width = rect.width;
          pane.height = rect.height;
          for (const canvas of [base, top]) {
            canvas.width = Math.round(rect.width * devicePixelRatio);
            canvas.height = Math.round(rect.height * devicePixelRatio);
          }
          draw(pane);
        });
        pane.observer.observe(node);
        interact(pane);
        panes.push(pane);
      }
    }

    function fitScale(pane) {
      const turned = options.rotation % 180 !== 0;
      const width = turned ? y1 - y0 : x1 - x0;
      const height = turned ? x1 - x0 : y1 - y0;
      return Math.min((pane.width - 32) / width, (pane.height - 56) / height);
    }

    function matrix(pane) {
      const scale = fitScale(pane) * pane.zoom;
      return new DOMMatrix()
        .scale(devicePixelRatio)
        .translate(pane.width / 2 + pane.panX, pane.height / 2 + 10 + pane.panY)
        .scale(pane.side ? -scale : scale, scale)
        .rotate(options.rotation)
        .translate(-(x0 + x1) / 2, -(y0 + y1) / 2);
    }

    function prepare(canvas, pane) {
      const context = canvas.getContext("2d");
      context.setTransform(1, 0, 0, 1, 0, 0);
      context.clearRect(0, 0, canvas.width, canvas.height);
      context.setTransform(matrix(pane));
      return context;
    }

    function draw(pane) {
      if (!pane.width) return;
      const context = prepare(pane.base, pane);
      const pixel = 1 / (fitScale(pane) * pane.zoom);
      const paths = boardPaths[pane.side];
      context.fillStyle = colors.substrate;
      context.fill(outline, "evenodd");
      if (options.tracks && data.tracks) {
        context.strokeStyle = colors.copper;
        context.lineCap = "round";
        for (const [width, path] of paths.tracks) {
          context.lineWidth = width;
          context.stroke(path);
        }
        context.fillStyle = colors.copper;
        context.fill(paths.vias);
      }
      context.fillStyle = colors.pad;
      context.fill(paths.pads);
      if (options.fab) {
        drawShapes(context, paths.fab().dark, colors.fab, 0.7 * pixel);
        drawShapes(context, paths.fab().clear, colors.substrate, 0.7 * pixel);
      }
      if (options.silk) {
        drawShapes(context, paths.silk.dark, colors.silk, 0.7 * pixel);
        drawShapes(context, paths.silk.clear, colors.substrate, 0.7 * pixel);
      }
      context.fillStyle = colors.hole;
      context.fill(paths.holes);
      if (options.pins) {
        context.strokeStyle = colors.pin;
        context.lineWidth = 1.5 * pixel;
        context.stroke(paths.pins);
      }
      drawShapes(context, edgePaths.dark, colors.outline, 1.2 * pixel);
      drawOverlay(pane);
    }

    function litParts() {
      const lit = new Map();
      const add = (group, strength) => {
        if (group === null) return;
        for (const at of groups[group].parts) lit.set(at, Math.max(strength, lit.get(at) || 0));
      };
      add(state.hover, 1);
      add(state.selected, 2);
      if (state.focus !== null) lit.set(state.focus, 3);
      return lit;
    }

    function drawOverlay(pane) {
      if (!pane.width) return;
      const context = prepare(pane.top, pane);
      const pixel = 1 / (fitScale(pane) * pane.zoom);
      context.fillStyle = colors["placed-wash"];
      for (const group of groups) {
        if (!checks.placed.has(group.key)) continue;
        for (const at of group.parts) if (Number(data.parts[at].back) === pane.side) context.fill(partPaths[at].box);
      }
      if (state.net) {
        const path = new Path2D();
        for (const part of data.parts) for (const pad of part.pads) if (pad.n === state.net && pad.s & (1 << pane.side)) padPath(path, pad.g);
        if (options.tracks && data.tracks) {
          context.strokeStyle = colors.net;
          context.lineCap = "round";
          for (const [layer, net, width, ax, ay, bx, by] of data.tracks.segments) {
            if (layer !== pane.side || net !== state.net) continue;
            context.lineWidth = width;
            context.beginPath();
            context.moveTo(ax, ay);
            context.lineTo(bx, by);
            context.stroke();
          }
        }
        context.fillStyle = colors.net;
        context.fill(path);
      }
      const lit = litParts();
      for (const [at, strength] of lit) {
        const part = data.parts[at];
        if (Number(part.back) !== pane.side) continue;
        context.fillStyle = colors["lit-wash"];
        context.fill(partPaths[at].box);
        context.fillStyle = colors.lit;
        context.fill(partPaths[at].pads[pane.side]);
        context.strokeStyle = colors.lit;
        context.lineWidth = (strength === 3 ? 3 : strength === 2 ? 2 : 1.25) * pixel;
        context.stroke(partPaths[at].box);
        const first = new Path2D();
        for (const pad of part.pads) if (pad.one && pad.s & (1 << pane.side)) padPath(first, pad.g);
        context.fillStyle = colors.pin;
        context.fill(first);
      }
      const labelled = [...lit].filter(([at, strength]) => Number(data.parts[at].back) === pane.side && (strength === 3 || (strength === 2 && lit.size <= 12)));
      const transform = context.getTransform();
      context.setTransform(devicePixelRatio, 0, 0, devicePixelRatio, 0, 0);
      context.font = "600 12px Inter, system-ui, sans-serif";
      context.textAlign = "center";
      context.textBaseline = "middle";
      for (const [at] of labelled) {
        const box = data.parts[at].box;
        const corners = [0, 2, 4, 6].map((i) => transform.transformPoint({ x: box[i], y: box[i + 1] }));
        const x = corners.reduce((sum, p) => sum + p.x, 0) / 4 / devicePixelRatio;
        const y = Math.min(...corners.map((p) => p.y)) / devicePixelRatio - 11;
        const width = context.measureText(data.parts[at].ref).width + 12;
        context.fillStyle = colors.lit;
        context.beginPath();
        context.roundRect(x - width / 2, y - 9, width, 18, 6);
        context.fill();
        context.fillStyle = colors.ground;
        context.fillText(data.parts[at].ref, x, y + 0.5);
      }
    }

    let queued = false;
    function overlay() {
      if (queued) return;
      queued = true;
      requestAnimationFrame(() => {
        queued = false;
        panes.forEach(drawOverlay);
      });
    }

    const redraw = () => panes.forEach(draw);

    const padPaths = new Map();
    function singlePad(pad) {
      let path = padPaths.get(pad);
      if (!path) {
        path = new Path2D();
        padPath(path, pad.g);
        padPaths.set(pad, path);
      }
      return path;
    }

    function hit(pane, event) {
      const rect = pane.node.getBoundingClientRect();
      const point = matrix(pane).inverse().transformPoint({ x: (event.clientX - rect.left) * devicePixelRatio, y: (event.clientY - rect.top) * devicePixelRatio });
      const context = pane.top.getContext("2d");
      context.save();
      context.setTransform(1, 0, 0, 1, 0, 0);
      let best = null;
      data.parts.forEach((part, at) => {
        if (Number(part.back) !== pane.side || (part.dnp && !options.dnp)) return;
        if (!context.isPointInPath(partPaths[at].box, point.x, point.y)) return;
        const [ax, ay, bx, by, cx, cy] = part.box;
        const area = Math.hypot(bx - ax, by - ay) * Math.hypot(cx - bx, cy - by);
        const pad = part.pads.find((candidate) => candidate.s & (1 << pane.side) && context.isPointInPath(singlePad(candidate), point.x, point.y));
        if (!best || Boolean(pad) > Boolean(best.pad) || (Boolean(pad) === Boolean(best.pad) && area < best.area)) best = { at, area, pad };
      });
      context.restore();
      return { part: best ? best.at : null, pad: best?.pad ?? null };
    }

    function tip(event, found) {
      const node = $("#tip");
      if (!found || found.part === null) {
        node.hidden = true;
        return;
      }
      const part = data.parts[found.part];
      node.replaceChildren(`${part.ref} · ${part.value}${part.dnp ? " · not populated" : ""}`);
      const net = found.pad && data.nets[found.pad.n];
      if (net) node.append(element("span", { textContent: "pad net " + net }));
      node.hidden = false;
      const width = node.offsetWidth;
      node.style.left = Math.min(event.clientX + 14, innerWidth - width - 8) + "px";
      node.style.top = Math.min(event.clientY + 16, innerHeight - node.offsetHeight - 8) + "px";
    }

    function interact(pane) {
      const pointers = new Map();
      let moved = 0;
      const zoomAt = (clientX, clientY, factor) => {
        const rect = pane.node.getBoundingClientRect();
        const zoom = Math.min(60, Math.max(0.5, pane.zoom * factor));
        const ratio = zoom / pane.zoom;
        const x = clientX - rect.left - pane.width / 2;
        const y = clientY - rect.top - pane.height / 2 - 10;
        pane.panX = x - (x - pane.panX) * ratio;
        pane.panY = y - (y - pane.panY) * ratio;
        pane.zoom = zoom;
        draw(pane);
      };
      pane.node.addEventListener("wheel", (event) => {
        event.preventDefault();
        zoomAt(event.clientX, event.clientY, Math.exp(-event.deltaY * (event.ctrlKey ? 0.01 : 0.0016)));
      }, { passive: false });
      pane.node.addEventListener("pointerdown", (event) => {
        pane.node.setPointerCapture(event.pointerId);
        pointers.set(event.pointerId, [event.clientX, event.clientY]);
        if (pointers.size === 1) moved = 0;
      });
      pane.node.addEventListener("pointermove", (event) => {
        const last = pointers.get(event.pointerId);
        if (!last) {
          const found = hit(pane, event);
          pane.node.classList.toggle("over", found.part !== null);
          tip(event, found);
          const group = found.part === null ? null : data.parts[found.part].group;
          if (group !== state.hover) {
            state.hover = group;
            overlay();
          }
          return;
        }
        const dx = event.clientX - last[0];
        const dy = event.clientY - last[1];
        moved += Math.abs(dx) + Math.abs(dy);
        if (pointers.size === 2) {
          const other = [...pointers].find(([id]) => id !== event.pointerId)[1];
          const before = Math.hypot(last[0] - other[0], last[1] - other[1]);
          const after = Math.hypot(event.clientX - other[0], event.clientY - other[1]);
          if (before) zoomAt((event.clientX + other[0]) / 2, (event.clientY + other[1]) / 2, after / before);
        } else if (moved > 4) {
          pane.node.classList.add("dragging");
          pane.panX += dx;
          pane.panY += dy;
          draw(pane);
        }
        pointers.set(event.pointerId, [event.clientX, event.clientY]);
        tip(event, null);
      });
      const release = (event) => {
        if (!pointers.delete(event.pointerId)) return;
        pane.node.classList.remove("dragging");
        if (event.type !== "pointerup" || moved > 4 || pointers.size) return;
        const found = hit(pane, event);
        if (event.shiftKey) {
          state.net = found.pad && found.pad.n !== state.net ? found.pad.n : 0;
          overlay();
          return;
        }
        if (found.part === null || data.parts[found.part].group === null) return select(null);
        const part = data.parts[found.part];
        if (state.search && !state.rows.some((row) => row.group.index === part.group)) {
          if (searchedNet()) state.net = 0;
          state.search = $("#search").value = "";
          renderTable();
        }
        select(part.group, found.part, true);
      };
      pane.node.addEventListener("pointerup", release);
      pane.node.addEventListener("pointercancel", release);
      pane.node.addEventListener("pointerleave", () => {
        tip(null, null);
        if (state.hover !== null) {
          state.hover = null;
          overlay();
        }
      });
      pane.node.addEventListener("dblclick", fit);
    }

    function fit() {
      for (const pane of panes) Object.assign(pane, { zoom: 1, panX: 0, panY: 0 });
      redraw();
    }

    function applyOptions() {
      document.documentElement.dataset.theme = options.dark ? "dark" : "light";
      readColors();
      for (const input of $$("#view input")) input.checked = Boolean(options[input.dataset.option]);
      for (const button of $$("[data-side]")) {
        button.setAttribute("aria-pressed", button.dataset.side === options.side);
        button.disabled = !hasBack && button.dataset.side !== "F";
      }
      if (options.split) $("main").style.setProperty("--split", options.split + "%");
    }

    function setSide(side) {
      if (!hasBack && side !== "F") return;
      options.side = side;
      persist();
      applyOptions();
      buildPanes();
      renderTable();
    }

    function rotate() {
      options.rotation = (options.rotation + 90) % 360;
      persist();
      buildPanes();
    }

    function exportCsv() {
      const plain = (text) => text.trim() !== "" && Number.isFinite(Number(text));
      const inert = (text) => (/^[=+\-@\t\r]/.test(text) && !plain(text) ? "'" + text : text);
      const cell = (value) => `"${inert(String(value)).replaceAll('"', '""')}"`;
      const lines = [["Sourced", "Placed", "References", "Value", "Footprint", "Manufacturer", "Mfg part #", "LCSC", "Qty"]];
      for (const { group, here } of state.rows) lines.push([checks.sourced.has(group.key) ? "yes" : "", checks.placed.has(group.key) ? "yes" : "", here.map((at) => data.parts[at].ref).join(","), group.value, group.footprint, group.maker, group.mpn, group.lcsc, here.length]);
      const blob = new Blob(["﻿" + lines.map((line) => line.map(cell).join(",")).join("\r\n") + "\r\n"], { type: "text/csv" });
      const link = element("a", { href: URL.createObjectURL(blob), download: data.file + "-bom.csv" });
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 1000);
    }

    $("thead").addEventListener("click", (event) => {
      const key = event.target.closest("[data-sort]")?.dataset.sort;
      if (!key) return;
      state.sort = { key, direction: state.sort.key === key ? -state.sort.direction : 1 };
      renderTable();
    });
    const rows = $("#rows");
    rows.addEventListener("click", (event) => {
      const row = event.target.closest("tr");
      if (!row || event.target.closest("td.check")) return;
      const ref = event.target.closest(".ref");
      select(Number(row.dataset.group), ref ? Number(ref.dataset.part) : null);
      row.focus({ preventScroll: true });
    });
    rows.addEventListener("change", (event) => {
      const input = event.target.closest("input[data-kind]");
      if (input) toggle(input.dataset.kind, Number(input.closest("tr").dataset.group), input.checked);
    });
    rows.addEventListener("pointerover", (event) => {
      const row = event.target.closest("tr");
      const group = row ? Number(row.dataset.group) : null;
      if (group !== state.hover) {
        state.hover = group;
        overlay();
      }
    });
    rows.addEventListener("pointerleave", () => {
      state.hover = null;
      overlay();
    });

    function applySearch(text) {
      const left = searchedNet();
      state.search = text.trim();
      const net = searchedNet();
      if (net || left) state.net = net;
      renderTable();
      const at = refIndex.get(state.search.toLowerCase());
      if (at !== undefined && data.parts[at].group !== null) {
        const part = data.parts[at];
        if (!onSide(part)) {
          options.side = part.back ? "B" : "F";
          applyOptions();
          buildPanes();
          renderTable();
        }
        select(part.group, at, true);
      } else overlay();
    }
    $("#search").addEventListener("input", (event) => applySearch(event.target.value));

    function step(delta) {
      if (!state.rows.length) return;
      const at = state.rows.findIndex((row) => row.group.index === state.selected);
      const next = state.rows[at < 0 ? 0 : Math.min(state.rows.length - 1, Math.max(0, at + delta))];
      select(next.group.index, null, true);
      $(`#rows tr[data-group="${next.group.index}"]`).focus({ preventScroll: true });
    }

    addEventListener("keydown", (event) => {
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      const typing = event.target.id === "search";
      if (event.key === "Escape") {
        if (typing) event.target.blur();
        state.search = $("#search").value = "";
        state.net = 0;
        renderTable();
        select(null);
        return;
      }
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        step(event.key === "ArrowDown" ? 1 : -1);
        return;
      }
      if (typing) return;
      const key = event.key.toLowerCase();
      if (key === "/") {
        event.preventDefault();
        $("#search").focus();
      } else if (key === " " && state.selected !== null && !event.target.closest("button, input")) {
        event.preventDefault();
        toggle("placed", state.selected);
      } else if (key === "s" && state.selected !== null) toggle("sourced", state.selected);
      else if (key === "1") setSide("F");
      else if (key === "2") setSide("FB");
      else if (key === "3") setSide("B");
      else if (key === "r") rotate();
      else if (key === "0") fit();
      else if (key === "p") {
        options.pins = !options.pins;
        persist();
        applyOptions();
        redraw();
      }
    });

    for (const button of $$("[data-side]")) button.addEventListener("click", () => setSide(button.dataset.side));
    $("#view").addEventListener("change", (event) => {
      const name = event.target.dataset.option;
      options[name] = event.target.checked;
      persist();
      applyOptions();
      redraw();
      if (name === "dnp") renderTable();
    });
    $("#view").addEventListener("click", (event) => {
      const action = event.target.closest("[data-action]")?.dataset.action;
      if (action === "rotate") rotate();
      if (action === "fit") fit();
      if (action === "export") exportCsv();
      if (action === "reset" && confirm("Clear every sourced and placed mark for this board?")) {
        checks.sourced.clear();
        checks.placed.clear();
        persist();
        renderTable();
        overlay();
      }
    });

    const splitter = $("#splitter");
    const split = (percent) => {
      options.split = Math.min(75, Math.max(25, percent));
      $("main").style.setProperty("--split", options.split + "%");
      persist();
    };
    splitter.addEventListener("pointerdown", (event) => splitter.setPointerCapture(event.pointerId));
    splitter.addEventListener("pointermove", (event) => {
      if (splitter.hasPointerCapture(event.pointerId)) split((event.clientX / innerWidth) * 100);
    });
    splitter.addEventListener("keydown", (event) => {
      if (event.key === "ArrowLeft") split((options.split ?? 46) - 2);
      if (event.key === "ArrowRight") split((options.split ?? 46) + 2);
      if (event.key.startsWith("Arrow")) event.stopPropagation();
    });

    applyOptions();
    renderTable();
    buildPanes();
    if (query.get("sel")) {
      $("#search").value = "";
      const at = refIndex.get(query.get("sel").toLowerCase());
      if (at !== undefined) select(data.parts[at].group, at, true);
    }
    if (query.get("q")) applySearch(($("#search").value = query.get("q")));
    if (query.get("net")) {
      state.net = Math.max(0, data.nets.indexOf(query.get("net")));
      overlay();
    }
    requestAnimationFrame(() => requestAnimationFrame(() => (document.documentElement.dataset.ready = Math.round(performance.now()))));
  }
})();
