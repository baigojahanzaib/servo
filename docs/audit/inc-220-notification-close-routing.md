# Increment 220 — notification close routing

Embedders can now report platform/user closure through `Servo::notify_notification_closed`. The
same per-webview pipeline fanout used for clicks reaches the owning document, removes the retained
notification registration, and queues `close` exactly once. Script-initiated `Notification.close()`
remains the separate forward path and does not need to be echoed back by embedders.
