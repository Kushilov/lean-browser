"use strict";
// Lean Browser bookmark store.
// Bookmarks are a tree with two roots, like Chrome: the bookmarks bar and "Other bookmarks".
// BM.api mimics the parts of chrome.bookmarks that the Bookmarks Merger connector (sync.js) uses,
// so the connector code runs here unchanged.
(function (root) {
  const BM = { onChange: () => {} };
  let T = null;       // { next, bar: node, other: node }
  let silent = false; // true while the connector applies changes

  const now = () => Date.now();
  const key = s => String(s || "").trim().split(/\s+/).join(" ").toLowerCase();

  function newId() { return String(T.next++); }

  BM.init = function (S) {
    if (!S.bm || !S.bm.bar) {
      S.bm = { next: 3, bar: { id: "1", title: "Bookmarks bar", children: [], dateAdded: now() },
               other: { id: "2", title: "Other bookmarks", children: [], dateAdded: now() } };
      T = S.bm;
      // Move bookmarks saved by v1.0 and v1.1 (a flat list with a folder path) into the tree.
      (S.bookmarks || []).forEach(b => BM.add(b.title, b.url, b.folder ? b.folder.split(" / ") : [], "bar", true));
    }
    T = S.bm;
    delete S.bookmarks;
  };

  function walk(fn) {
    const go = (n, parent, path) => {
      fn(n, parent, path);
      (n.children || []).forEach(c => go(c, n, n.url === undefined && parent ? [...path, n.title] : path));
    };
    go(T.bar, null, []);
    go(T.other, null, ["Other bookmarks"]);
  }
  function find(id) { let hit = null; walk((n, p) => { if (n.id === String(id)) hit = { n, p }; }); return hit; }

  BM.all = function () {
    const out = [];
    walk((n, p, path) => { if (n.url !== undefined) out.push({ id: n.id, title: n.title, url: n.url, folder: path.join(" / ") }); });
    return out;
  };
  // Children of one folder, for the icon view. id "1" is the bookmarks bar.
  BM.list = function (id) {
    const h = find(id || "1"); if (!h || h.n.url !== undefined) return null;
    const count = n => n.url !== undefined ? 1 : (n.children || []).reduce((a, c) => a + count(c), 0);
    return { id: h.n.id, title: h.n.title, parent: h.p ? h.p.id : null,
             items: (h.n.children || []).map(c => c.url !== undefined
               ? { id: c.id, title: c.title, url: c.url }
               : { id: c.id, title: c.title, folder: true, count: count(c) }) };
  };
  // Top-level item (a direct child of the bar or of Other bookmarks) that holds this node.
  BM.topOf = function (id) {
    let h = find(id);
    while (h && h.p && h.p.id !== "1" && h.p.id !== "2") h = find(h.p.id);
    return h ? h.n.id : null;
  };
  BM.isRoot = id => id === "1" || id === "2";
  // Move a node into a folder, before another node of that folder (or at the end).
  BM.move = function (id, parentId, beforeId) {
    const h = find(id), to = find(parentId);
    if (!h || !h.p || !to || to.n.url !== undefined || id === parentId) return false;
    let a = to; while (a) { if (a.n === h.n) return false; a = a.p ? find(a.p.id) : null; } // not into itself
    h.p.children = h.p.children.filter(c => c !== h.n);
    const kids = to.n.children;
    const i = beforeId ? kids.findIndex(c => c.id === String(beforeId)) : -1;
    if (i >= 0) kids.splice(i, 0, h.n); else kids.push(h.n);
    changed();
    return true;
  };
  BM.otherCount = () => (T.other.children || []).length;
  BM.findUrl = url => BM.all().find(b => b.url === url) || null;
  BM.count = () => BM.all().length;

  function folderAt(rootName, path, create) {
    let f = T[rootName];
    for (const name of path) {
      let c = f.children.find(k => k.url === undefined && key(k.title) === key(name));
      if (!c) { if (!create) return null; c = { id: newId(), title: name, children: [], dateAdded: now() }; f.children.push(c); }
      f = c;
    }
    return f;
  }

  BM.add = function (title, url, path, rootName, quiet) {
    const f = folderAt(rootName || "bar", path || [], true);
    const n = { id: newId(), title: title || url, url, dateAdded: now() };
    f.children.push(n);
    if (!quiet) changed();
    return n;
  };
  BM.remove = function (id) {
    const h = find(id); if (!h || !h.p) return;
    h.p.children = h.p.children.filter(c => c !== h.n);
    changed();
  };

  function changed() { if (!silent) BM.onChange(); }

  // ---- chrome.bookmarks look-alike for the Bookmarks Merger connector
  const copy = n => n.url !== undefined
    ? { id: n.id, title: n.title, url: n.url, dateAdded: n.dateAdded, parentId: undefined }
    : { id: n.id, title: n.title, dateAdded: n.dateAdded, children: (n.children || []).map(copy) };
  const asyncOk = v => Promise.resolve(v);
  BM.api = {
    bookmarks: {
      getTree() {
        const bar = Object.assign(copy(T.bar), { folderType: "bookmarks-bar", syncing: false });
        const other = Object.assign(copy(T.other), { folderType: "other", syncing: false });
        return asyncOk([{ id: "0", title: "", children: [bar, other] }]);
      },
      getChildren(id) {
        const h = find(id); if (!h) return Promise.reject(new Error("no node " + id));
        return asyncOk((h.n.children || []).map(c => { const x = copy(c); delete x.children; return x; }));
      },
      create({ parentId, title, url }) {
        const h = find(parentId); if (!h || h.n.url !== undefined) return Promise.reject(new Error("no folder " + parentId));
        const n = url === undefined ? { id: newId(), title: title || "", children: [], dateAdded: now() }
                                    : { id: newId(), title: title || "", url, dateAdded: now() };
        h.n.children.push(n); changed();
        return asyncOk(copy(n));
      },
      remove(id) {
        const h = find(id); if (!h || !h.p) return Promise.reject(new Error("no node " + id));
        if (h.n.children && h.n.children.length) return Promise.reject(new Error("folder not empty"));
        h.p.children = h.p.children.filter(c => c !== h.n); changed();
        return asyncOk();
      },
      move(id, { parentId }) {
        const h = find(id), to = find(parentId);
        if (!h || !h.p || !to || to.n.url !== undefined) return Promise.reject(new Error("bad move"));
        h.p.children = h.p.children.filter(c => c !== h.n); to.n.children.push(h.n); changed();
        return asyncOk(copy(h.n));
      },
      update(id, { title }) {
        const h = find(id); if (!h) return Promise.reject(new Error("no node " + id));
        if (title !== undefined) h.n.title = title; changed();
        return asyncOk(copy(h.n));
      },
    },
  };
  BM.setSilent = v => { silent = v; };

  root.BM = BM;
})(window);
