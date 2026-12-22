(function () {
  "use strict";

  var transcript = document.getElementById("transcript");
  var toBottom = document.getElementById("toBottom");
  var toBottomLabel = document.getElementById("toBottomLabel");

  var pinned = true;
  var nearThreshold = 40;
  var strings = { toBottom: "回到底部", copied: "已复制" };

  function post(msg) {
    // 桥：优先向宿主（父窗口）发送 Tauri 适配消息；保留 webkit 回退
    try {
      if (window.parent && window.parent !== window) {
        window.parent.postMessage(Object.assign({ __verba: true }, msg), "*");
        return;
      }
    } catch (e) {}
    try {
      if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.bridge) {
        window.webkit.messageHandlers.bridge.postMessage(msg);
      }
    } catch (e) {}
  }

  function atBottom() {
    var doc = document.scrollingElement || document.documentElement;
    return doc.scrollHeight - doc.scrollTop - window.innerHeight <= nearThreshold;
  }

  function scrollToBottom(force) {
    var doc = document.scrollingElement || document.documentElement;
    doc.scrollTop = doc.scrollHeight;
    if (force || pinned) {
      pinned = true;
      post({ type: "atBottom", value: true });
    }
    updateToBottom();
  }

  function updateToBottom() { toBottom.hidden = pinned; }
  function follow() { if (pinned) scrollToBottom(false); }

  function escapeText(text) {
    return String(text).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  }

  window.verba = window.verba || {};

  window.verba.setStrings = function (s) {
    strings = Object.assign(strings, s || {});
    if (toBottomLabel) toBottomLabel.textContent = strings.toBottom || "";
  };

  window.verba.setVars = function (cssText) {
    var el = document.getElementById("vars");
    if (!el) { el = document.createElement("style"); el.id = "vars"; document.head.appendChild(el); }
    el.textContent = cssText || "";
  };

  function streamingNode() { return transcript.querySelector('article.msg[data-streaming]'); }
  // 流式文章永远保持在末尾，避免新提交消息被追加到它下面导致错位
  function pinStreamingLast() { var s = streamingNode(); if (s) transcript.appendChild(s); }

  window.verba.setAll = function (html) {
    // 整段重建：不保留流式节点（宿主仅在非流式/收尾时调用）
    transcript.innerHTML = html || "";
    scrollToBottom(true);
    post({ type: "rendered", count: transcript.querySelectorAll("article.msg").length });
  };

  // 仅当可见消息顺序与给定 id 序列不符时，按序重排（保留流式文章在末尾）
  window.verba.order = function (ids) {
    var doc = transcript.querySelectorAll("article.msg");
    var current = [];
    for (var i = 0; i < doc.length; i++) {
      if (!doc[i].hasAttribute("data-streaming")) current.push(doc[i].getAttribute("data-id"));
    }
    var ok = current.length === ids.length;
    if (ok) {
      for (var j = 0; j < ids.length; j++) { if (current[j] !== ids[j]) { ok = false; break; } }
    }
    if (!ok) {
      for (var k = 0; k < ids.length; k++) {
        var el = transcript.querySelector('article.msg[data-id="' + CSS.escape(ids[k]) + '"]');
        if (el) transcript.appendChild(el);
      }
    }
    pinStreamingLast();
  };

  window.verba.upsert = function (id, html) {
    var existing = transcript.querySelector('article.msg[data-id="' + CSS.escape(id) + '"]');
    var openStates = [];
    if (existing) {
      existing.querySelectorAll("details").forEach(function (d) { openStates.push(d.open); });
    }
    var tmp = document.createElement("div");
    tmp.innerHTML = html;
    var node = tmp.firstElementChild;
    if (!node) return;
    if (openStates.length) {
      var target = node.querySelectorAll("details");
      for (var i = 0; i < target.length && i < openStates.length; i++) { target[i].open = openStates[i]; }
    }
    // 保持插入顺序：工具卡片应位于当轮助手消息之下（不把流式节点顶到前面）
    if (existing) existing.replaceWith(node); else transcript.appendChild(node);
    follow();
  };

  window.verba.remove = function (id) {
    var existing = transcript.querySelector('article.msg[data-id="' + CSS.escape(id) + '"]');
    if (existing) existing.remove();
    pinStreamingLast();
  };

  function streamBodyHTML() {
    // 单层加载：消息内一行状态（spinner + 文案），正文出现后自动隐藏
    return '<div class="body"><div class="stream-status"><span class="spin"></span><span class="status-text"></span></div><div class="stream-blocks"></div><div class="stream-tail-wrap"><span class="stream-tail"></span></div></div>';
  }

  function ensureStreamBody(art) {
    var blocks = art.querySelector(".stream-blocks");
    if (blocks) return { blocks: blocks, tail: art.querySelector(".stream-tail") };
    var body = art.querySelector(".body");
    body.innerHTML = '<div class="stream-status"><span class="spin"></span><span class="status-text"></span></div><div class="stream-blocks"></div><div class="stream-tail-wrap"><span class="stream-tail"></span></div>';
    return { blocks: art.querySelector(".stream-blocks"), tail: art.querySelector(".stream-tail") };
  }

  function hideStreamStatus(art) {
    var s = art.querySelector(".stream-status");
    if (s) s.style.display = "none";
  }

  window.verba.streamBegin = function (id, headHtml, _placeholderText) {
    var art = document.createElement("article");
    art.className = "msg assistant";
    art.setAttribute("data-id", id);
    art.setAttribute("data-streaming", "1");
    art.innerHTML = (headHtml || "") + streamBodyHTML();
    var existing = transcript.querySelector('article.msg[data-id="' + CSS.escape(id) + '"]');
    if (existing) existing.replaceWith(art); else transcript.appendChild(art);
    scrollToBottom(true);
  };

  // 设置流式消息内的状态行文案（空=隐藏）
  window.verba.streamStatus = function (id, text) {
    var art = transcript.querySelector('article.msg[data-id="' + CSS.escape(id) + '"][data-streaming]');
    if (!art) return;
    var s = art.querySelector(".stream-status");
    if (!s) return;
    var t = s.querySelector(".status-text");
    if (text) {
      if (t) t.textContent = text;
      s.style.display = "";
    } else {
      s.style.display = "none";
    }
  };

  // 追加一个已完成块（Markdown HTML）
  window.verba.streamBlock = function (id, html) {
    var art = transcript.querySelector('article.msg[data-id="' + CSS.escape(id) + '"][data-streaming]');
    if (!art) return;
    var parts = ensureStreamBody(art);
    var tmp = document.createElement("div");
    tmp.innerHTML = html;
    while (tmp.firstChild) parts.blocks.appendChild(tmp.firstChild);
    follow();
  };

  // 设置进行中的尾部（纯文本，替换）
  window.verba.streamTail = function (id, text) {
    var art = transcript.querySelector('article.msg[data-id="' + CSS.escape(id) + '"][data-streaming]');
    if (!art) return;
    var parts = ensureStreamBody(art);
    parts.tail.textContent = text || "";
    if (text) hideStreamStatus(art);
    follow();
  };

  // 流式思考过程：在流式文章顶部维护一个可折叠的 reasoning 块
  window.verba.streamReasoning = function (id, text) {
    var art = transcript.querySelector('article.msg[data-id="' + CSS.escape(id) + '"][data-streaming]');
    if (!art) return;
    var d = art.querySelector('details.reasoning[data-live]');
    if (!d) {
      d = document.createElement("details");
      d.className = "reasoning";
      d.setAttribute("data-live", "1");
      d.open = false;
      d.innerHTML = '<summary>思考过程</summary><div class="reason-text"></div>';
      var body = art.querySelector(".body");
      if (body) art.insertBefore(d, body);
      else art.appendChild(d);
    }
    var rt = d.querySelector(".reason-text");
    if (rt) rt.textContent = text || "";
    follow();
  };

  // 用整段 HTML 覆盖流式块（保留流式态与光标），用于流式中实时渲染 Markdown
  window.verba.streamRender = function (id, html) {
    var art = transcript.querySelector('article.msg[data-id="' + CSS.escape(id) + '"][data-streaming]');
    if (!art) return;
    var parts = ensureStreamBody(art);
    parts.blocks.innerHTML = html || "";
    parts.tail.textContent = "";
    if (html) hideStreamStatus(art);
    follow();
  };

  window.verba.streamFinalize = function (id, html) {
    var art = transcript.querySelector('article.msg[data-id="' + CSS.escape(id) + '"]');
    if (!art) return;
    var tmp = document.createElement("div");
    tmp.innerHTML = html;
    var node = tmp.firstElementChild;
    if (node) art.replaceWith(node);
    follow();
  };



  window.verba.setPinned = function (value) { pinned = !!value; if (pinned) scrollToBottom(true); updateToBottom(); };
  window.verba.scrollToBottom = function () { scrollToBottom(true); };

  window.verba.tickDurations = function () {
    var now = Date.now();
    document.querySelectorAll("[data-elapsed-start]").forEach(function (el) {
      var start = parseFloat(el.getAttribute("data-elapsed-start"));
      if (!isNaN(start)) el.textContent = ((now - start) / 1000).toFixed(1) + "s";
    });
  };

  window.onerror = function (m) { post({ type: "error", message: String(m) }); };
  if (toBottomLabel) toBottomLabel.textContent = strings.toBottom;
  post({ type: "ready" });

  // ---- 事件 ----
  window.addEventListener("scroll", function () {
    var b = atBottom();
    if (b !== pinned) { pinned = b; post({ type: "atBottom", value: b }); }
    updateToBottom();
  }, { passive: true });

  toBottom.addEventListener("click", function () { scrollToBottom(true); });

  transcript.addEventListener("contextmenu", function (ev) {
    var img = ev.target.closest("img.kb-img, img.mdimg");
    if (img) {
      ev.preventDefault();
      post({ type: "saveImage", src: img.getAttribute("data-ref") || img.src });
    }
  });

  transcript.addEventListener("click", function (ev) {    var jump = ev.target.closest("[data-jump]");
    if (jump) {
      var target = transcript.querySelector('article.msg[data-id="' + CSS.escape(jump.getAttribute("data-jump")) + '"]');
      if (target) {
        target.scrollIntoView({ block: "center" });
        target.classList.add("jump-flash");
        setTimeout(function () { target.classList.remove("jump-flash"); }, 900);
      }
      return;
    }

    var img = ev.target.closest("img.kb-img, img.mdimg");
    if (img) {
      var grid = img.closest(".kb-grid, .img-grid");
      var imgs = grid ? Array.prototype.slice.call(grid.querySelectorAll("img.kb-img, img.mdimg")) : [img];
      var refs = imgs.map(function (x) { return x.getAttribute("data-ref") || x.src; });
      post({ type: "openImage", images: refs, index: Math.max(0, imgs.indexOf(img)) });
      return;
    }

    var el = ev.target.closest("[data-act]");
    if (el) {
      var act = el.getAttribute("data-act");
      if (act === "copy") {
        var text = el.getAttribute("data-copy") || "";
        if (navigator.clipboard) navigator.clipboard.writeText(text);
        var lbl = el.querySelector(".lbl");
        if (lbl) { var t = lbl.textContent; lbl.textContent = strings.copied; setTimeout(function () { lbl.textContent = t; }, 1200); }
        return;
      }
      if (act === "reveal") { post({ type: "reveal", path: el.getAttribute("data-path") || "" }); return; }
      if (act === "edit") { post({ type: "edit", id: el.getAttribute("data-id") || "" }); return; }
      if (act === "retry") { post({ type: "retry", id: el.getAttribute("data-id") || "" }); return; }
      if (act === "trace") { post({ type: "trace", id: el.getAttribute("data-id") || "" }); return; }
    }

    var link = ev.target.closest("a[href]");
    if (link) { ev.preventDefault(); post({ type: "openURL", url: link.getAttribute("href") }); }
  });

  setInterval(function () { window.verba.tickDurations(); }, 1000);
  updateToBottom();
})();
