/**
 * Preview WebView client shim (`ac-preview-shim.ts` — Design Doc §1.8, P1-10).
 *
 * Injected before `/bundle/bundle.js` (nonce-stamped by `PreviewHost`):
 * - Captures `error`, `unhandledrejection`, `console.error`, `console.warn`
 * - Queues early boot messages until WebSocket opens (`ws://127.0.0.1:<port>/__ac/events?token=...`)
 * - Applies incoming `{"type":"reload"}` and `{"type":"css-update","id":...,"css":...}` hot swaps.
 */

export interface PreviewShimOptions {
  readonly previewPort: number;
  readonly previewToken: string;
}

export function buildPreviewShimScript(options: PreviewShimOptions): string {
  const wsUrl = `ws://127.0.0.1:${options.previewPort}/__ac/events?token=${encodeURIComponent(options.previewToken)}`;
  return `(function(){
  if (window.__AC_PREVIEW_SHIM_INSTALLED__) return;
  window.__AC_PREVIEW_SHIM_INSTALLED__ = true;
  var WS_URL = ${JSON.stringify(wsUrl)};
  var queue = [];
  var ws = null;
  function flush(){
    if (!ws || ws.readyState !== 1) return;
    while (queue.length > 0) {
      try { ws.send(queue.shift()); } catch(_) { break; }
    }
  }
  function send(payload){
    try {
      var text = JSON.stringify(payload);
      if (ws && ws.readyState === 1) { ws.send(text); }
      else if (queue.length < 64) { queue.push(text); }
    } catch(_) {}
  }
  function connect(){
    try {
      ws = new WebSocket(WS_URL);
      ws.addEventListener("open", flush);
      ws.addEventListener("message", function(ev){
        try {
          var msg = JSON.parse(String(ev.data || "{}"));
          if (msg.type === "reload") {
            location.reload();
          } else if (msg.type === "css-update" && typeof msg.css === "string") {
            var id = String(msg.id || "ac-preview-styles");
            var el = document.querySelector('style[data-ac-css="' + id + '"]');
            if (!el) {
              el = document.createElement("style");
              el.setAttribute("data-ac-css", id);
              document.head.appendChild(el);
            }
            el.textContent = msg.css;
          }
        } catch(_) {}
      });
    } catch(_) {}
  }
  function formatArgs(args){
    var out = [];
    for (var i = 0; i < args.length; i++) {
      var a = args[i];
      if (a instanceof Error) out.push(a.stack || a.message);
      else if (typeof a === "object" && a !== null) {
        try { out.push(JSON.stringify(a)); } catch(_) { out.push(String(a)); }
      } else {
        out.push(String(a));
      }
    }
    return out.join(" ");
  }
  window.addEventListener("error", function(ev){
    var err = ev.error;
    send({
      type: "error",
      message: String(ev.message || (err && err.message) || "Runtime error"),
      file: String(ev.filename || ""),
      line: Number(ev.lineno || 0),
      col: Number(ev.colno || 0),
      stack: err && err.stack ? String(err.stack) : ""
    });
  });
  window.addEventListener("unhandledrejection", function(ev){
    var r = ev.reason;
    send({
      type: "unhandledrejection",
      message: r && r.message ? String(r.message) : String(r || "Unhandled promise rejection"),
      stack: r && r.stack ? String(r.stack) : ""
    });
  });
  var origError = console.error;
  console.error = function(){
    send({ type: "console.error", message: formatArgs(arguments) });
    if (typeof origError === "function") return origError.apply(console, arguments);
  };
  var origWarn = console.warn;
  console.warn = function(){
    send({ type: "console.warn", message: formatArgs(arguments) });
    if (typeof origWarn === "function") return origWarn.apply(console, arguments);
  };
  connect();
})();`;
}
