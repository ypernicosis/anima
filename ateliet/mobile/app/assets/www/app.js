/* ateliet no celular — o vault em pastas, como no Mac.
   A página é a interface; o cofre e o sync ficam do lado nativo (ponte `Ateliet`). */
(function () {
  "use strict";

  var bridge = window.Ateliet || null;

  var S = {
    notes: [],
    dirs: [],
    prefs: {},
    vault: "vault",
    folder: "",
    path: null,
    text: "",
    mode: "edit",
    view: "list",
    dirty: false,
    query: "",
    sheet: null,
    saveTimer: null
  };

  var $ = function (sel, root) { return (root || document).querySelector(sel); };
  var view = $("#view");

  function esc(s) {
    return String(s == null ? "" : s)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function call(name) {
    if (!bridge || typeof bridge[name] !== "function") return null;
    var args = Array.prototype.slice.call(arguments, 1);
    try { return bridge[name].apply(bridge, args); } catch (e) { return null; }
  }

  function parse(s, fallback) {
    if (s == null) return fallback;
    try { return JSON.parse(s); } catch (e) { return fallback; }
  }

  function toast(msg) {
    var t = $("#toast");
    t.textContent = msg;
    t.classList.add("show");
    clearTimeout(t._h);
    t._h = setTimeout(function () { t.classList.remove("show"); }, 2200);
  }

  function fmtDate(ms) {
    if (!ms) return "";
    var d = new Date(ms);
    var now = new Date();
    var same = d.getFullYear() === now.getFullYear();
    var m = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];
    return (same ? "" : d.getFullYear() + " · ") + d.getDate() + " " + m[d.getMonth()];
  }

  function titleOf(note) {
    return note.heading || note.name;
  }

  function stripMd(text) {
    return String(text || "")
      .replace(/^---[\s\S]*?---/, "")
      .replace(/```[\s\S]*?```/g, " ")
      .replace(/!\[\[[^\]]*\]\]/g, " ")
      .replace(/\[\[([^\]|]*)\|?[^\]]*\]\]/g, "$1")
      .replace(/[#>*_`~\-]+/g, " ")
      .replace(/\s+/g, " ")
      .trim();
  }

  function snippetOf(note) {
    var head = call("peek", note.path, 700) || "";
    var m = head.match(/^\s*#\s+(.+)$/m);
    if (m) note.heading = m[1].trim();
    return stripMd(head.replace(/^\s*#\s+.+$/m, "")).slice(0, 160);
  }

  /* ---------------------------------------------------------- pastas */

  /** Subpastas imediatas de `folder`, a partir da lista completa. */
  function children(folder) {
    var set = {};
    for (var i = 0; i < S.dirs.length; i++) {
      var d = S.dirs[i];
      if (folder) {
        var p = folder + "/";
        if (d.indexOf(p) !== 0) continue;
        var rest = d.slice(p.length);
        if (rest.indexOf("/") >= 0) continue;
        set[rest] = d;
      } else {
        if (d.indexOf("/") >= 0) continue;
        set[d] = d;
      }
    }
    return Object.keys(set).sort(function (a, b) {
      return a.localeCompare(b, "pt-BR");
    });
  }

  function notesIn(folder) {
    var out = [];
    for (var i = 0; i < S.notes.length; i++) {
      if (S.notes[i].dir === folder) out.push(S.notes[i]);
    }
    out.sort(function (a, b) { return b.mtime - a.mtime; });
    return out;
  }

  function countIn(folder) {
    var n = 0;
    for (var i = 0; i < S.notes.length; i++) {
      var d = S.notes[i].dir;
      if (d === folder || (d && d.indexOf(folder + "/") === 0)) n++;
    }
    return n;
  }

  function parentOf(folder) {
    if (!folder) return "";
    var i = folder.lastIndexOf("/");
    return i < 0 ? "" : folder.slice(0, i);
  }

  function folderLabel(folder) {
    return folder || S.vault;
  }

  /* ------------------------------------------------------------- boot */

  function boot() {
    if (!bridge) {
      view.innerHTML = '<div class="empty">a ponte Ateliet não existe nesta página</div>';
      return;
    }
    var raw = call("boot");
    var b = parse(raw, null);
    if (!b) {
      view.innerHTML = '<div class="empty">boot vazio · ' + esc(String(raw).slice(0, 200)) + '</div>';
      return;
    }
    if (!b.ok) {
      view.innerHTML = '<div class="empty">boot falhou · ' + esc(b.error || "?") + '</div>';
      return;
    }
    S.prefs = b.prefs || {};
    S.notes = b.notes || [];
    S.dirs = b.dirs || [];
    S.vault = (b.prefs && b.prefs.vault) || b.vault || "vault";
    $("#vaultName").textContent = S.vault;
    applyTheme();
    renderList();
    document.title = "ateliet · " + S.vault;
    setTimeout(function () { autoSync("boot"); }, 700);
  }

  function applyTheme() {
    document.body.className = S.prefs.theme === "dark" ? "dark" : "light";
  }

  function refreshNotes() {
    S.notes = parse(call("notes"), []) || [];
    S.dirs = parse(call("dirs"), []) || [];
    if (S.view === "list") renderList();
  }

  /* ------------------------------------------------------------- lista */

  function renderList() {
    S.view = "list";
    S.path = null;
    document.body.classList.remove("in-note");
    $("#back").style.display = "none";
    $("#fab").style.display = "grid";

    var q = S.query.trim().toLowerCase();
    var html = '<div class="search"><input id="q" placeholder="buscar no vault" value="' +
      esc(S.query) + '" autocomplete="off" autocorrect="off" spellcheck="false"></div>';

    if (q) {
      html += renderSearch(q);
    } else {
      html += renderFolder();
    }

    view.innerHTML = html;
    wire();
  }

  function renderFolder() {
    var folders = children(S.folder);
    var notes = notesIn(S.folder);
    var crumb = S.folder
      ? '<div class="crumb">' + esc(S.folder.split("/").join("  ›  ")) + "</div>"
      : '<div class="crumb">' + esc(S.vault) + "</div>";

    if (!folders.length && !notes.length) {
      return crumb + '<div class="empty">pasta vazia</div>';
    }

    var html = crumb + '<ul class="notes">';

    for (var i = 0; i < folders.length; i++) {
      var f = folders[i];
      var full = S.folder ? S.folder + "/" + f : f;
      var n = countIn(full);
      html += '<li class="folder" data-folder="' + esc(full) + '">' +
        '<span class="folder-icon">' +
        '<svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>' +
        '</span>' +
        '<span class="folder-name">' + esc(f) + "</span>" +
        '<span class="folder-count">' + n + "</span>" +
        '<span class="chev">›</span></li>';
    }

    var cap = 60;
    for (var j = 0; j < notes.length && j < cap; j++) {
      var note = notes[j];
      var snip = snippetOf(note);
      html += '<li data-path="' + esc(note.path) + '">' +
        '<div class="n-title">' + esc(titleOf(note)) + "</div>" +
        '<div class="n-meta">' + esc(fmtDate(note.mtime)) + "</div>" +
        '<div class="n-snippet">' + esc(snip || "nota vazia") + "</div>" +
        "</li>";
    }
    html += "</ul>";
    if (notes.length > cap) {
      html += '<div class="more">mais ' + (notes.length - cap) + " notas nesta pasta — use a busca</div>";
    }
    return html;
  }

  function renderSearch(q) {
    var found = [];
    for (var i = 0; i < S.notes.length && found.length < 40; i++) {
      var n = S.notes[i];
      var hit = (n.name + " " + n.path).toLowerCase().indexOf(q) >= 0;
      if (!hit) {
        var head = (call("peek", n.path, 800) || "").toLowerCase();
        hit = head.indexOf(q) >= 0;
      }
      if (hit) found.push(n);
    }
    if (!found.length) return '<div class="empty">nada encontrado</div>';
    var html = '<ul class="notes">';
    for (var j = 0; j < found.length; j++) {
      var note = found[j];
      snippetOf(note);
      html += '<li data-path="' + esc(note.path) + '">' +
        '<div class="n-title">' + esc(titleOf(note)) + "</div>" +
        '<div class="n-meta">' + esc(note.dir || S.vault) + " · " + esc(fmtDate(note.mtime)) + "</div>" +
        '<div class="n-snippet">' + esc(stripMd(call("peek", note.path, 400) || "").slice(0, 160)) + "</div>" +
        "</li>";
    }
    return html + "</ul>";
  }

  /** toque longo: apagar a nota. */
  function hold(el, fn) {
    var timer = null;
    function cancel() { if (timer) { clearTimeout(timer); timer = null; } }
    el.addEventListener("touchstart", function () {
      cancel();
      timer = setTimeout(function () { timer = null; fn(); }, 550);
    }, { passive: true });
    el.addEventListener("touchend", cancel);
    el.addEventListener("touchmove", cancel);
    el.addEventListener("touchcancel", cancel);
    el.addEventListener("contextmenu", function (e) { e.preventDefault(); });
  }

  function wire() {
    var input = $("#q");
    if (input) {
      input.addEventListener("input", function () {
        S.query = input.value;
        var pos = input.selectionStart;
        renderList();
        var q2 = $("#q");
        q2.focus();
        try { q2.setSelectionRange(pos, pos); } catch (e) {}
      });
    }
    Array.prototype.forEach.call(view.querySelectorAll("li[data-folder]"), function (li) {
      li.addEventListener("click", function () {
        S.folder = li.getAttribute("data-folder");
        S.query = "";
        renderList();
        view.scrollTop = 0;
      });
    });
    Array.prototype.forEach.call(view.querySelectorAll("li[data-path]"), function (li) {
      li.addEventListener("click", function () { openNote(li.getAttribute("data-path")); });
      hold(li, function () {
        var path = li.getAttribute("data-path");
        var name = li.querySelector(".n-title");
        if (confirm("apagar \"" + (name ? name.textContent : path) + "\"?")) {
          call("remove", path);
          refreshNotes();
          toast("apagada");
          schedulePush();
        }
      });
    });
  }

  /* -------------------------------------------------------------- nota */

  function openNote(path) {
    S.path = path;
    S.text = call("read", path) || "";
    S.mode = "edit";
    S.dirty = false;
    document.body.classList.add("in-note");
    $("#back").style.display = "grid";
    $("#fab").style.display = "none";
    renderNote();
  }

  function renderNote() {
    S.view = "note";
    var note = null;
    for (var i = 0; i < S.notes.length; i++) if (S.notes[i].path === S.path) note = S.notes[i];
    var title = note ? titleOf(note) : S.path;
    var dir = S.path.indexOf("/") >= 0 ? S.path.slice(0, S.path.lastIndexOf("/")) : "";

    var html = '<div class="editor">' +
      '<div class="head">' +
      '<input id="title" value="' + esc(title) + '" readonly>' +
      '<div class="modes">' +
      '<button data-mode="edit" class="' + (S.mode === "edit" ? "on" : "") + '">editar</button>' +
      '<button data-mode="read" class="' + (S.mode === "read" ? "on" : "") + '">ler</button>' +
      "</div></div>" +
      '<div class="body">';

    if (S.mode === "edit") {
      html += '<textarea id="text" spellcheck="false" autocorrect="off">' + esc(S.text) + "</textarea>";
    } else {
      html += '<div class="preview">' + renderMarkdown(S.text) + "</div>";
    }

    html += "</div></div>";
    html += '<div class="status" id="status">' + esc(dir ? dir + " · " : "") + "salvo</div>";
    view.innerHTML = html;

    Array.prototype.forEach.call(view.querySelectorAll("[data-mode]"), function (btn) {
      btn.addEventListener("click", function () {
        if (btn.getAttribute("data-mode") === S.mode) return;
        S.mode = btn.getAttribute("data-mode");
        renderNote();
      });
    });

    var ta = $("#text");
    if (ta) {
      ta.addEventListener("input", function () {
        S.text = ta.value;
        S.dirty = true;
        $("#status").textContent = "editando…";
        clearTimeout(S.saveTimer);
        S.saveTimer = setTimeout(save, 700);
      });
    }
  }

  function save() {
    if (!S.path) return;
    schedulePush();
    var r = parse(call("write", S.path, S.text), { ok: false });
    if (r && r.ok) {
      S.dirty = false;
      var st = $("#status");
      if (st) st.textContent = "salvo";
      for (var i = 0; i < S.notes.length; i++) {
        if (S.notes[i].path === S.path) {
          var m = S.text.match(/^\s*#\s+(.+)$/m);
          S.notes[i].heading = m ? m[1].trim() : null;
        }
      }
    } else {
      toast("não consegui salvar");
    }
  }

  function newNote() {
    var name = prompt("nome da nota");
    if (name === null) return;
    var r = parse(call("create", name, S.folder), { ok: false });
    if (!r || !r.ok) { toast("não consegui criar"); return; }
    refreshNotes();
    openNote(r.path);
    autoSync("create");
  }

  /* ------------------------------------------------- sync automático */

  var auto = { running: false, pending: false };

  function configured() {
    return !!(S.prefs && S.prefs.host && S.prefs.token);
  }

  function busy(on) {
    var b = $("#btnSync");
    if (b) b.classList.toggle("busy", !!on);
  }

  /** Sincroniza em silêncio: abrir o app, salvar, voltar para ele. */
  function autoSync(reason) {
    if (!configured()) return;
    if (auto.running) { auto.pending = true; return; }
    auto.running = true;
    busy(true);
    var started = parse(call("startSync", S.prefs.host, S.prefs.port, S.prefs.token), null);
    if (!started || started.started === false) {
      auto.running = false;
      busy(false);
      auto.pending = true;
      setTimeout(function () { auto.pending = false; autoSync("retry"); }, 2500);
      return;
    }
    pollAuto(0);
  }

  function pollAuto(tick) {
    var st = parse(call("syncStatus"), null);
    if (!st || st.running) {
      if (tick > 3600) { auto.running = false; busy(false); return; }
      setTimeout(function () { pollAuto(tick + 1); }, 400);
      return;
    }
    auto.running = false;
    busy(false);
    if (auto.pending) {
      auto.pending = false;
      setTimeout(function () { autoSync("pending"); }, 300);
    }
    var r = st.result;
    if (!r || !r.ok) return;

    S.prefs.lastSync = r.at;
    S.prefs.lastSyncSummary = JSON.stringify(r);

    if (r.pulled || r.pushed || r.deleted || r.conflicts) {
      var wasList = S.view === "list";
      S.notes = parse(call("notes"), []) || S.notes;
      S.dirs = parse(call("dirs"), []) || S.dirs;
      if (wasList) renderList();
      if (r.conflicts) toast(r.conflicts + " conflito(s) resolvido(s)");
    }
  }

  function schedulePush() {
    clearTimeout(S.pushTimer);
    S.pushTimer = setTimeout(function () { autoSync("save"); }, 1600);
  }

  /* ------------------------------------------------------------ markdown */

  function inline(s) {
    s = esc(s);
    s = s.replace(/`([^`]+)`/g, "<code>$1</code>");
    s = s.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
    s = s.replace(/(^|[^*])\*([^*]+)\*/g, "$1<em>$2</em>");
    s = s.replace(/~~([^~]+)~~/g, "<del>$1</del>");
    s = s.replace(/==([^=]+)==/g, "<mark>$1</mark>");
    s = s.replace(/!\[([^\]]*)\]\(([^)]+)\)/g, '<img alt="$1" src="$2">');
    s = s.replace(/\[([^\]]+)\]\(([^)]+)\)/g, '<a href="$2">$1</a>');
    s = s.replace(/\[\[([^\]|]+)(?:\|([^\]]+))?\]\]/g, function (_, a, b) {
      return '<span class="wikilink">' + (b || a) + "</span>";
    });
    s = s.replace(/(^|\s)#([A-Za-z0-9_\-\/]+)/g, '$1<span class="wikilink">#$2</span>');
    return s;
  }

  function renderMarkdown(text) {
    var lines = String(text || "").split("\n");
    var out = [];
    var i = 0;
    var inCode = false;
    var code = [];
    var list = null;

    function closeList() {
      if (list) { out.push("</" + list + ">"); list = null; }
    }

    while (i < lines.length) {
      var line = lines[i];

      if (/^```/.test(line)) {
        if (inCode) {
          out.push("<pre><code>" + esc(code.join("\n")) + "</code></pre>");
          code = [];
          inCode = false;
        } else {
          closeList();
          inCode = true;
        }
        i++;
        continue;
      }
      if (inCode) { code.push(line); i++; continue; }

      if (/^\s*$/.test(line)) { closeList(); i++; continue; }

      var h = line.match(/^(#{1,6})\s+(.*)$/);
      if (h) {
        closeList();
        var lvl = Math.min(h[1].length, 3);
        out.push("<h" + lvl + ">" + inline(h[2]) + "</h" + lvl + ">");
        i++;
        continue;
      }

      if (/^(-{3,}|\*{3,}|_{3,})\s*$/.test(line)) {
        closeList();
        out.push("<hr>");
        i++;
        continue;
      }

      if (/^\s*>\s?/.test(line)) {
        closeList();
        var quote = [];
        while (i < lines.length && /^\s*>\s?/.test(lines[i])) {
          quote.push(lines[i].replace(/^\s*>\s?/, ""));
          i++;
        }
        var callout = quote[0] && quote[0].match(/^\[!(\w+)\]\s*(.*)$/);
        if (callout) {
          quote.shift();
          out.push('<blockquote><strong>' + esc(callout[1]) +
            (callout[2] ? " · " + esc(callout[2]) : "") + "</strong><br>" +
            inline(quote.join(" ")) + "</blockquote>");
        } else {
          out.push("<blockquote>" + inline(quote.join(" ")) + "</blockquote>");
        }
        continue;
      }

      var ul = line.match(/^\s*[-*+]\s+(.*)$/);
      var ol = line.match(/^\s*\d+[.)]\s+(.*)$/);
      if (ul || ol) {
        var kind = ul ? "ul" : "ol";
        if (list !== kind) { closeList(); out.push("<" + kind + ">"); list = kind; }
        var item = ul ? ul[1] : ol[1];
        var task = item.match(/^\[([ xX])\]\s+(.*)$/);
        if (task) {
          out.push("<li>" + (task[1].toLowerCase() === "x" ? "☑ " : "☐ ") + inline(task[2]) + "</li>");
        } else {
          out.push("<li>" + inline(item) + "</li>");
        }
        i++;
        continue;
      }

      if (/^\|.*\|$/.test(line)) {
        closeList();
        var rows = [];
        while (i < lines.length && /^\|.*\|$/.test(lines[i])) { rows.push(lines[i]); i++; }
        out.push("<table>");
        for (var r = 0; r < rows.length; r++) {
          if (/^\|[\s:\-|]+\|$/.test(rows[r])) continue;
          var cells = rows[r].replace(/^\||\|$/g, "").split("|");
          out.push("<tr>");
          for (var c = 0; c < cells.length; c++) out.push("<td>" + inline(cells[c].trim()) + "</td>");
          out.push("</tr>");
        }
        out.push("</table>");
        continue;
      }

      closeList();
      var para = [line];
      i++;
      while (i < lines.length && !/^\s*$/.test(lines[i]) &&
             !/^(#{1,6}\s|```|\s*[-*+]\s|\s*\d+[.)]\s|\s*>|\|)/.test(lines[i])) {
        para.push(lines[i]);
        i++;
      }
      out.push("<p>" + inline(para.join("<br>")) + "</p>");
    }

    if (inCode) out.push("<pre><code>" + esc(code.join("\n")) + "</code></pre>");
    closeList();
    return out.join("\n");
  }

  /* --------------------------------------------------------------- sync */

  function sheet(title, body) {
    S.sheet = title;
    var root = document.createElement("div");
    root.className = "sheet";
    root.innerHTML = '<header><h1>' + esc(title) + '</h1>' +
      '<button class="icon" data-close><svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg></button></header>' +
      '<div class="content">' + body + "</div>";
    document.body.appendChild(root);
    root.querySelector("[data-close]").addEventListener("click", closeSheet);
    return root;
  }

  function closeSheet() {
    var s = document.querySelector(".sheet");
    if (s) s.remove();
    S.sheet = null;
  }

  function openSync() {
    var p = S.prefs || {};
    var body = '<div class="panel">' +
      "<h2>sync com o Mac</h2>" +
      "<p>No Mac, rode <code>vaultd --vault &lt;seu vault&gt; --port " + (p.port || 7788) +
      "</code> e use o endereço e o token que ele mostrar.</p>" +
      '<label class="field"><span>endereço do Mac</span>' +
      '<input id="host" inputmode="url" autocapitalize="off" autocorrect="off" placeholder="macvpn.local" value="' + esc(p.host || "") + '"></label>' +
      '<label class="field"><span>porta</span>' +
      '<input id="port" inputmode="numeric" value="' + (p.port || 7788) + '"></label>' +
      '<label class="field"><span>token</span>' +
      '<input id="token" autocapitalize="off" autocorrect="off" value="' + esc(p.token || "") + '"></label>' +
      '<button class="button" id="doSync">sincronizar agora</button>' +
      '<div class="log" id="syncLog">' + esc(lastSyncText()) + "</div>" +
      "</div>";

    var root = sheet("sincronizar", body);
    $("#doSync", root).addEventListener("click", doSync);
  }

  function lastSyncText() {
    var p = S.prefs || {};
    if (!p.lastSync) return "nunca sincronizado";
    var r = parse(p.lastSyncSummary, null);
    if (!r) return "último sync: " + new Date(p.lastSync).toLocaleString();
    return "último sync: " + new Date(p.lastSync).toLocaleString() +
      "\n" + (r.ok ? "ok" : "erro: " + (r.error || "?")) +
      " · " + (r.pulled || 0) + " baixadas · " + (r.pushed || 0) + " enviadas" +
      (r.conflicts ? " · " + r.conflicts + " conflito(s)" : "") +
      " · " + (r.ms || 0) + " ms";
  }

  function doSync() {
    var host = $("#host").value.trim();
    var port = parseInt($("#port").value, 10) || 7788;
    var token = $("#token").value.trim();
    var log = $("#syncLog");

    S.prefs = parse(call("savePrefs", JSON.stringify({
      host: host, port: port, token: token, theme: S.prefs.theme
    })), S.prefs);

    log.textContent = "sincronizando…";
    var started = parse(call("startSync", host, port, token), null);
    if (!started || !started.started) {
      log.textContent = "já existe um sync em andamento";
      return;
    }
    pollSync(log, 0);
  }

  function pollSync(log, tick) {
    var st = parse(call("syncStatus"), null);
    if (!st) { log.textContent = "sem resposta do app"; return; }
    if (st.running) {
      log.textContent = "sincronizando… " + Math.round(tick * 0.5) + " s";
      setTimeout(function () { pollSync(log, tick + 1); }, 500);
      return;
    }
    var r = st.result;
    if (!r) { log.textContent = "não começou"; return; }

    if (r.ok) {
      log.textContent = "pronto · " + r.pulled + " baixadas · " + r.pushed + " enviadas" +
        (r.conflicts ? " · " + r.conflicts + " resolvido(s)" : "") +
        (r.deleted ? " · " + r.deleted + " apagadas" : "") +
        " · " + r.ms + " ms";
      toast("sincronizado");
      refreshNotes();
      S.prefs.lastSync = r.at;
      S.prefs.lastSyncSummary = JSON.stringify(r);
    } else {
      log.textContent = "erro: " + (r.error || "desconhecido");
    }
  }

  /* ------------------------------------------------------ menu/atualizar */

  function openMenu() {
    var body = '<div class="panel">' +
      '<div class="row" id="mSync"><span>sincronizar</span><span class="hint">vault do Mac</span></div>' +
      '<div class="row" id="mUpdate"><span>atualizar o app</span><span class="hint" id="updHint">verificar</span></div>' +
      '<div class="row" id="mTheme"><span>tema</span><span class="hint" id="themeHint">' +
      (S.prefs.theme === "dark" ? "escuro" : "claro") + "</span></div>" +
      '<div class="sep"></div>' +
      '<div class="about">ateliet mobile ' + esc(S.prefs.version || "0.1") +
      '<br>um vault. dois jeitos de trabalhar.<br>o cofre fica no celular e sincroniza com o Mac pela rede local.</div>' +
      "</div>";

    var root = sheet("menu", body);
    $("#mSync", root).addEventListener("click", function () { closeSheet(); openSync(); });
    $("#mUpdate", root).addEventListener("click", function () { checkUpdate(root); });
    $("#mTheme", root).addEventListener("click", function () {
      S.prefs.theme = S.prefs.theme === "dark" ? "light" : "dark";
      S.prefs = parse(call("savePrefs", JSON.stringify(S.prefs)), S.prefs);
      applyTheme();
      $("#themeHint", root).textContent = S.prefs.theme === "dark" ? "escuro" : "claro";
    });
  }

  function checkUpdate(root) {
    var hint = $("#updHint", root);
    hint.textContent = "verificando…";
    setTimeout(function () { checkUpdateNow(hint); }, 60);
  }

  function checkUpdateNow(hint) {
    var r = parse(call("checkUpdate"), null);
    if (!r) { hint.textContent = "sem conexão"; return; }
    if (!r.ok) { hint.textContent = "sem conexão"; return; }
    if (!r.available) { hint.textContent = "já é a " + (r.current || ""); return; }

    hint.textContent = "baixar " + r.version;
    var go = confirm("versão " + r.version + " disponível (a sua é " + r.current + "). baixar e instalar?");
    if (!go) return;
    var i = parse(call("installUpdate", r.apk || "ateliet.apk"), null);
    if (i && i.ok) hint.textContent = "abrindo o instalador…";
    else hint.textContent = "falhou: " + ((i && i.error) || "?");
  }

  /* -------------------------------------------------------------- volta */

  window.atelietResume = function () {
    autoSync("resume");
  };

  window.atelietBack = function () {
    if (document.querySelector(".sheet")) { closeSheet(); return true; }
    if (S.view === "note") {
      if (S.dirty) save();
      renderList();
      setTimeout(function () { autoSync("back"); }, 200);
      return true;
    }
    if (S.folder) {
      S.folder = parentOf(S.folder);
      renderList();
      view.scrollTop = 0;
      return true;
    }
    return false;
  };

  /* -------------------------------------------------------------- liga */

  document.addEventListener("DOMContentLoaded", function () {
    boot();
    $("#back").addEventListener("click", function () { window.atelietBack(); });
    $("#fab").addEventListener("click", newNote);
    $("#btnSync").addEventListener("click", function () {
      if (S.view === "note" && S.dirty) save();
      openSync();
    });
    $("#btnMenu").addEventListener("click", openMenu);
    document.addEventListener("visibilitychange", function () {
      if (!document.hidden) autoSync("resume");
    });
  });
})();
