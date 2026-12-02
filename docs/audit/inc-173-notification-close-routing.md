# Increment 173: notification close routing

## Finding

`Notification.close()` fired only the DOM close event. The embedder received no identifier or close request, so Feather could not remove either native notifications or in-chrome fallback toasts when page/script code closed a notification.

## Change

Notifications now receive an opaque engine-generated UUID. The identifier is included in the embedder notification payload, and `Notification.close()` sends a `CloseNotification` embedder message. Servo routes that message to the originating webview delegate when possible and otherwise to the global embedder delegate.

## Verification

`cargo check -p servo` passes on macOS arm64. End-to-end shell removal requires the follow-up Feather integration.

## Remaining gaps

Native/in-chrome dismissal in Feather, platform/user-initiated close events back into script, click-to-focus, action activation, persistent service-worker notification events, and correct replacement semantics for tagged notifications remain incomplete. Embedders must track notification IDs rather than tags because a stale tagged notification must not close its replacement.
