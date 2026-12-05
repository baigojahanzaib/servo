# inc-378: WebGL2 in dedicated workers

## Verdict

The engine already exposes and creates WebGL2 contexts for constructor-created `OffscreenCanvas` objects inside dedicated workers. No WebGL2-in-worker implementation gap was found on the validated path.

## Evidence

`OffscreenCanvas.getContext('webgl2')` dispatches to the existing WebGL2 context creation path, and `WebGL2RenderingContext` is exposed to both `Window` and `Worker` globals. The new integration smoke test loads a same-origin dedicated worker over HTTP and separately loads an equivalent worker through a blob object URL. Both workers create `new OffscreenCanvas(8, 8)`, obtain a WebGL2 context, and report success to the parent document.

## Test harness constraint

`net::test_util::make_server` must be called after `ServoTest` has initialized Servo's resource-thread async runtime. Calling it first makes the test utility claim the process-wide Tokio runtime handle; Servo then panics when its resource thread attempts the one-time initialization itself. The test also lives in its own integration binary because each process can initialize the resource-thread runtime only once.

## Boundaries

This is Linux software-rendering validation. It does not verify macOS accelerated GL, compositing of transferred placeholder canvases, or actual rendered pixels. Blob workers were validated from an HTTP document; the earlier data-URL-parent experiment was inconclusive and is not evidence of a blob-worker defect.
