(() => {
  if (window.__avelloTr) return;

  const SKIP_TAGS = new Set([
    'SCRIPT', 'STYLE', 'NOSCRIPT', 'TEXTAREA', 'SELECT', 'OPTION',
    'CODE', 'PRE', 'KBD', 'SAMP', 'VAR', 'SVG', 'MATH', 'CANVAS',
    'VIDEO', 'AUDIO', 'IFRAME', 'OBJECT', 'EMBED', 'TEMPLATE'
  ]);
  const ATTRS = ['placeholder', 'title', 'alt', 'aria-label'];
  const CJK_RE = /[\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uac00-\ud7af]/;
  const LETTER_RE = /\p{L}/u;

  const st = {
    active: false,
    jobId: 0,
    nonce: '',
    target: 'ru',
    nextId: 1,
    applying: false,
    origTitle: null,
    nodes: new Map(),
    seenText: new WeakMap(),
    seenAttr: new WeakMap(),
    observer: null,
    pendingRoots: new Set(),
    flushTimer: 0,
  };

  function post(msg) {
    try {
      window.chrome.webview.postMessage(JSON.stringify(msg));
    } catch (_) {}
  }

  function validText(str) {
    if (!str || str.length > 8192) return false;
    const t = str.trim();
    if (!t || !LETTER_RE.test(t)) return false;
    return t.length >= 2 || CJK_RE.test(t);
  }

  function isSkippedEl(el) {
    let cur = el;
    while (cur && cur.nodeType === 1) {
      if (SKIP_TAGS.has(cur.tagName.toUpperCase())) return true;
      if (cur.tagName === 'INPUT' && ['password', 'hidden'].includes(cur.type)) return true;
      if (cur.classList && cur.classList.contains('notranslate')) return true;
      const tr = cur.getAttribute('translate');
      if (tr && tr.toLowerCase() === 'no') return true;
      const ce = cur.getAttribute('contenteditable');
      if (ce !== null && ce.toLowerCase() !== 'false') return true;
      if (cur.getAttribute('aria-hidden') === 'true') return true;
      if (cur.hasAttribute('hidden')) return true;
      cur = cur.parentElement;
    }
    return false;
  }

  function trackAttr(el, attr, val, items) {
    let map = st.seenAttr.get(el);
    if (!map) {
      map = Object.create(null);
      st.seenAttr.set(el, map);
    }
    const prev = st.nodes.get(map[attr]);
    if (prev && val === (prev.applied ?? prev.orig)) return;
    if (prev) st.nodes.delete(map[attr]);
    if (!validText(val)) return;
    const id = st.nextId++;
    map[attr] = id;
    st.nodes.set(id, { kind: 'attr', node: el, attr, orig: val });
    items.push([id, val]);
  }

  function trackText(node, items) {
    const parent = node.parentElement;
    if (!parent || isSkippedEl(parent)) return;
    const raw = node.nodeValue;
    const key = st.seenText.get(node);
    const prev = st.nodes.get(key);
    if (prev && raw === (prev.applied ?? prev.orig)) return;
    if (prev) st.nodes.delete(key);
    if (!validText(raw)) return;
    const trimmed = raw.trim();
    const start = raw.indexOf(trimmed);
    const lead = raw.slice(0, start);
    const trail = raw.slice(start + trimmed.length);
    const id = st.nextId++;
    st.seenText.set(node, id);
    st.nodes.set(id, { kind: 'text', node, orig: raw, lead, trail });
    items.push([id, trimmed]);
  }

  function collectSubtree(root, items) {
    if (!root) return;
    if (root.nodeType === 1 && !isSkippedEl(root)) {
      for (const attr of ATTRS) {
        if (root.hasAttribute(attr)) {
          trackAttr(root, attr, root.getAttribute(attr), items);
        }
      }
    }
    const walker = document.createTreeWalker(
      root,
      NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT,
      {
        acceptNode(n) {
          if (n.nodeType === 1) {
            return isSkippedEl(n) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT;
          }
          return NodeFilter.FILTER_ACCEPT;
        },
      }
    );
    let cur;
    while ((cur = walker.nextNode())) {
      if (cur.nodeType === 1) {
        for (const attr of ATTRS) {
          if (cur.hasAttribute(attr)) {
            trackAttr(cur, attr, cur.getAttribute(attr), items);
          }
        }
      } else if (cur.nodeType === 3) {
        trackText(cur, items);
      }
    }
  }

  function sendItems(items) {
    if (!items.length) {
      post({ av_tr_n: st.nonce, kind: 'empty', job: st.jobId, target: st.target });
      return;
    }
    const CHUNK = 80;
    for (let i = 0; i < items.length; i += CHUNK) {
      post({
        av_tr_n: st.nonce,
        kind: 'scan',
        job: st.jobId,
        target: st.target,
        source: document.documentElement.lang || 'auto',
        items: items.slice(i, i + CHUNK),
      });
    }
  }

  function stopObserver() {
    if (st.observer) {
      st.observer.disconnect();
      st.observer = null;
    }
    if (st.flushTimer) {
      clearTimeout(st.flushTimer);
      st.flushTimer = 0;
    }
    st.pendingRoots.clear();
  }

  function scheduleFlush() {
    if (st.flushTimer || !st.active) return;
    st.flushTimer = setTimeout(() => {
      st.flushTimer = 0;
      if (!st.active) return;
      const roots = Array.from(st.pendingRoots);
      st.pendingRoots.clear();
      const items = [];
      if (st.prune) {
        for (const [id, entry] of st.nodes) {
          if (!entry.node.isConnected) st.nodes.delete(id);
        }
        st.prune = false;
      }
      for (const r of roots) {
        if (r && r.isConnected) {
          if (r.nodeType === 3) {
            trackText(r, items);
          } else if (r.nodeType === 1) {
            collectSubtree(r, items);
          }
        }
      }
      if (items.length) sendItems(items);
    }, 350);
  }

  function ensureObserver() {
    if (st.observer || !document.body) return;
    st.observer = new MutationObserver((muts) => {
      if (!st.active || st.applying) return;
      for (const m of muts) {
        if (m.type === 'childList') {
          if (m.removedNodes.length) st.prune = true;
          for (const node of m.addedNodes) {
            if (node.nodeType === 1 || node.nodeType === 3) {
              st.pendingRoots.add(node);
            }
          }
        } else if (m.type === 'characterData') {
          const entry = st.nodes.get(st.seenText.get(m.target));
          if (!entry || entry.applied !== m.target.nodeValue) st.pendingRoots.add(m.target);
        } else if (m.type === 'attributes') {
          const entry = st.nodes.get(st.seenAttr.get(m.target)?.[m.attributeName]);
          if (!entry || entry.applied !== m.target.getAttribute(m.attributeName)) st.pendingRoots.add(m.target);
        }
      }
      if (st.prune || st.pendingRoots.size > 0) scheduleFlush();
    });
    st.observer.observe(document.body, {
      childList: true, subtree: true, characterData: true, attributeFilter: ATTRS
    });
  }

  function restoreNodes() {
    stopObserver();
    st.applying = true;
    try {
      if (st.origTitle !== null && document.title === st.appliedTitle) {
        document.title = st.origTitle;
      }
      for (const entry of st.nodes.values()) {
        try {
          if (entry.applied === undefined || !entry.node.isConnected) continue;
          if (entry.kind === 'text' && entry.node.nodeValue === entry.applied) {
            entry.node.nodeValue = entry.orig;
          } else if (entry.kind === 'attr' && entry.node.getAttribute(entry.attr) === entry.applied) {
            entry.node.setAttribute(entry.attr, entry.orig);
          }
        } catch (_) {}
      }
    } finally {
      st.applying = false;
    }
    st.nodes.clear();
    st.seenText = new WeakMap();
    st.seenAttr = new WeakMap();
    st.nextId = 1;
    st.origTitle = null;
    st.appliedTitle = null;
    st.prune = false;
  }

  window.__avelloTr = {
    start(nonce, jobId, target) {
      if (st.active) {
        restoreNodes();
      }
      st.active = true;
      st.nonce = nonce;
      st.jobId = jobId;
      st.target = target;
      const items = [];
      if (validText(document.title)) {
        st.origTitle = document.title;
        items.push([0, document.title]);
      }
      if (document.body) {
        collectSubtree(document.body, items);
      }
      sendItems(items);
      if (items.length) ensureObserver();
    },

    apply(jobId, pairs) {
      if (!st.active || st.jobId !== jobId) return;
      st.applying = true;
      try {
        for (const pair of pairs) {
          const id = pair[0];
          const text = pair[1];
          if (typeof text !== 'string' || !text) continue;
          if (id === 0) {
            if (document.title === st.origTitle) {
              document.title = text;
              st.appliedTitle = document.title;
            }
            continue;
          }
          const entry = st.nodes.get(id);
          if (!entry || !entry.node.isConnected) continue;
          if (entry.kind === 'text' && entry.node.nodeValue === entry.orig) {
            entry.applied = entry.lead + text + entry.trail;
            entry.node.nodeValue = entry.applied;
          } else if (entry.kind === 'attr' && entry.node.getAttribute(entry.attr) === entry.orig) {
            entry.applied = text;
            entry.node.setAttribute(entry.attr, entry.applied);
          }
        }
      } finally {
        st.applying = false;
      }
    },

    restore() {
      st.active = false;
      restoreNodes();
    },
  };
})();
