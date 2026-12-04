"use strict";
// Connector logic. Loaded by the service worker (importScripts) and by the test page.
// `api` is the `chrome` object, injected so tests can pass a fake.
(function (root) {
  const BMC = { BASE: "http://127.0.0.1:47615" };

  BMC.folderKey = s => String(s || "").trim().split(/\s+/).join(" ").toLowerCase();

  // chrome.bookmarks can show several permanent folders of one kind (local + account). Read all, write to the syncing one.
  BMC.findRoots = async function (api) {
    const [top] = await api.bookmarks.getTree();
    const kids = top.children || [];
    const pick = (type, id, idx) => {
      const typed = kids.filter(k => k.folderType === type);
      const all = typed.length ? typed : [kids.find(k => k.id === id) || kids[idx]].filter(Boolean);
      return { target: all.find(k => k.syncing) || all[0], all };
    };
    return { bar: pick("bookmarks-bar", "1", 0), other: pick("other", "2", 1) };
  };

  const slim = n => (n.url !== undefined)
    ? { id: n.id, title: n.title, url: n.url, dateAdded: n.dateAdded }
    : { id: n.id, title: n.title, dateAdded: n.dateAdded, children: (n.children || []).map(slim) };

  BMC.takeSnapshot = async function (api) {
    const roots = await BMC.findRoots(api);
    const flat = r => r.all.flatMap(f => (f.children || []).map(slim));
    return { bar: flat(roots.bar), other: flat(roots.other) };
  };

  async function resolveFolder(api, roots, path, create) {
    const r = roots[path[0]];
    if (!r || !r.target) throw new Error("no root " + path[0]);
    let id = r.target.id;
    for (const name of path.slice(1)) {
      const kids = await api.bookmarks.getChildren(id);
      let f = kids.find(k => k.url === undefined && BMC.folderKey(k.title) === BMC.folderKey(name));
      if (!f) {
        if (!create) return null;
        f = await api.bookmarks.create({ parentId: id, title: name });
      }
      id = f.id;
    }
    return id;
  }

  // Runs the server's patch. Individual failures are counted, never fatal: the next cycle retries.
  BMC.applyOps = async function (api, ops) {
    const roots = await BMC.findRoots(api);
    const out = { done: 0, failed: 0, errors: [] };
    for (const op of ops) {
      try {
        if (op.op === "mkdir") await resolveFolder(api, roots, op.to, true);
        else if (op.op === "remove") await api.bookmarks.remove(op.id);
        else if (op.op === "move") await api.bookmarks.move(op.id, { parentId: await resolveFolder(api, roots, op.to, true) });
        else if (op.op === "rename") await api.bookmarks.update(op.id, { title: op.title });
        else if (op.op === "create") await api.bookmarks.create({ parentId: await resolveFolder(api, roots, op.to, true), title: op.title || "", url: op.url });
        else if (op.op === "prune") { if (!(await api.bookmarks.getChildren(op.id)).length) await api.bookmarks.remove(op.id); }
        else throw new Error("unknown op " + op.op);
        out.done++;
      } catch (e) {
        out.failed++;
        if (out.errors.length < 5) out.errors.push(op.op + ": " + e.message);
      }
    }
    return out;
  };

  BMC.post = async function (body) {
    const r = await fetch(BMC.BASE + "/api/sync", {
      method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body),
    });
    if (!r.ok) throw new Error("service answered " + r.status);
    return r.json();
  };

  // One round trip: report, maybe apply a patch, confirm. `hooks.onApplying(bool)` lets the caller ignore its own edits.
  BMC.cycle = async function (api, browser, hooks) {
    hooks = hooks || {};
    let r = await BMC.post({ browser, tree: await BMC.takeSnapshot(api) });
    if (r.status === "apply") {
      if (hooks.onApplying) hooks.onApplying(true);
      let applied;
      try { applied = await BMC.applyOps(api, r.ops); } finally { if (hooks.onApplying) hooks.onApplying(false); }
      const v = await BMC.post({ browser, tree: await BMC.takeSnapshot(api), verify: true, plan: r.plan });
      r = { status: v.status === "verified" ? "applied" : "partial", applied, ops: r.ops.length };
    }
    return r;
  };

  root.BMC = BMC;
})(typeof self !== "undefined" ? self : window);
