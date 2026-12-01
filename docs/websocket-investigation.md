# Internet WebSocket (wss) silently stalls after accepted handshake — investigation state

**Status: CONFIRMED matrix-class defect, root cause not yet dug. Highest-value unowned engine bug as of 2026-12-01.**

## Symptom

Secure WebSocket connections to internet servers never reach `open` in feather/servo:

- The HTTP upgrade handshake **completes successfully** — server returns `101 Switching Protocols`
  (`net::http_loader` logs `got 101 response`), and tungstenite logs `Client handshake done`.
- The page's `WebSocket` object stays in `readyState === 0` (CONNECTING) forever —
  observed still pending at 15–25 seconds after load.
- `onopen` never fires. No `error`, no `close`, no frames in either direction. **Silent stall.**

Local (plaintext, ws://) echo roundtrips have historically tested green, so the defect is
specific to the TLS and/or internet path.

## Reproduction

Serve `/tmp/wstest.html` over `python3 -m http.server 8077` and load
`http://127.0.0.1:8077/wstest.html` in the feather shell:

```html
<!doctype html><html><body><div id=out>pending</div><script>
const o=document.getElementById('out');
const w=new WebSocket('wss://ws.ifelse.io');
w.onopen=()=>{o.textContent='OPEN'};
w.onmessage=(m)=>{o.textContent='MSG:'+m.data};
w.onerror=()=>{o.textContent='ERROR state:'+w.readyState};
w.onclose=(c)=>{o.textContent='CLOSE code:'+c.code};
</script></body></html>
```

Probe with the FEATHER_EVAL harness: write `document.getElementById("out").textContent`
to `/tmp/rvfc_eval.js`. Expected in a working engine: `OPEN` within a second.
Actual: `pending` indefinitely.

**Harness gotcha (cost several runs):** FEATHER_EVAL only fires when the probe file is
*rewritten* — an unchanged file produces zero eval activity and looks like a broken harness.

## Evidence log

Two independent confirmation runs against `wss://ws.ifelse.io` (public echo):

```
INFO net::http_loader] got 101 response for "https://ws.ifelse.io/"
... then nothing. eval probes return "pending" at 15s and 25s. No reset/error/close.
```

Against `wss://web.whatsapp.com` (the original report — QR code never appears, spinner forever):

```
TRACE tungstenite::handshake::client] Client handshake initiated.   (x2)
DEBUG tungstenite::handshake::client] Client handshake done.        (x2)
TRACE net::websocket_loader] processing WS stream: Some(Err(Protocol(ResetWithoutClosingHandshake)))
WARN net::websocket_loader] Error in WebSocket communication: Protocol(ResetWithoutClosingHandshake)
```

Whatsapp additionally shows an **active** server-side reset on the first stream read —
consistent with bot defense on top of the general stall — but the echo-server stall has
no reset at all, so the general defect is upstream of any server behavior.

Whatsapp DOM state while stalled: QR `<canvas>` exists in DOM (228px wide, ready to draw),
`typeof WebSocket === "function"`. The shell UI renders fully; only the realtime channel is dead.

## Ruled out

- **Close-vs-fail event semantics.** `WebSocketNetworkEvent::Fail` already queues a CloseTask
  with code 1006 (ABNORMAL) script-side (`components/script/dom/document/websocket.rs`,
  `fail_the_websocket_connection` line ~95). Per-spec. Not the defect.
- **Handshake header rejection at the HTTP layer** — servers return 101.
- Missing `WebSocket` API surface — constructor works, object exists.

## Prime suspects (in dig order)

1. **The upgraded-stream handoff.** After the 101 is processed, the connection must be
   driven as a websocket on the WS tokio runtime. If the `ConnectStream` handoff loses
   buffered TLS bytes, or the spawned task is never polled (runtime not driven for this
   connection type), the exact observed symptom results: handshake done, then silence
   forever. Entry point: `components/net/websocket_loader.rs` — find where the stream
   is spawned after `ConnectionEstablished` (line ~375) and trace whether `run_ws_loop`
   (line ~215) ever executes its first iteration (`trace!("processing WS stream")` —
   note the whatsapp log shows this trace firing with the reset error, so the loop *does*
   run at least sometimes; for the echo server no trace lines were captured with
   `net::websocket_loader=trace`, suggesting the loop may never start there).
2. **ConnectionEstablished IPC never reaching script.** Net side sends it
   (line ~375); script queues the open task at
   `components/script/dom/document/websocket.rs` line ~352. Add trace logging on both
   sides to localize the break.
3. **TLS-specific stream wrapping** — rustls stream not correctly switched into
   websocket mode (buffered plaintext from the handshake read-ahead discarded).

## Cheap first experiments for the digging lane

1. `RUST_LOG=net::websocket_loader=trace,tungstenite=trace` on the echo repro:
   does `about to start ws loop` / `processing WS stream` ever appear?
   (No ws-loader trace lines appeared in the existing echo runs — handshake-level only.)
2. If the loop never starts: instrument the spawn site — is the task spawned on a runtime
   that gets driven? Compare with the ws:// plaintext path (which works).
3. If the loop starts but nothing flows: dump what `ConnectStream` variant TLS uses vs plaintext.

## Impact

Every realtime web application: whatsapp web (QR never appears — confirmed),
slack/discord/collab tools, live dashboards, google docs realtime sync, chat widgets.
This single defect likely explains multiple "shell renders but app never works" scoreboard entries.

## Related lanes

- The linux fleet lane is implementing TLS/UA alignment for Google sign-in — coordinate
  before touching shared TLS connector surface (`components/net/connector.rs`).
- whatsapp crash half already fixed: defensive guard in
  `pending_parsing_blocking_script_loaded` merged as PR #249.
