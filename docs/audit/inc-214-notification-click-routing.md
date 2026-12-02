# Increment 214 — notification click routing

Non-persistent `Notification` objects are now retained by their owning global while displayed,
keyed by the same opaque identifier exposed to embedders. Embedders can report a user click through
`Servo::activate_notification`; the constellation forwards that activation to the webview's live
pipelines and the owning document queues the notification's `click` event.

This is the missing return path for embedder notification activation. It intentionally does not
implement persistent service-worker `notificationclick` events or action-button dispatch: persistent
notifications are still separate service-worker lifecycle work, and non-persistent constructors
correctly reject actions per the Notifications specification.
