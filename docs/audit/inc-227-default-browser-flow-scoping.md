# Increment 227 — default-browser flow scoping

`Set as default browser` is not a single settings-button patch on macOS. The platform mechanism is
`NSWorkspace.setDefaultApplication(at:toOpenURLsWithScheme:completionHandler:)`, but it operates on a
packaged `.app` bundle URL and requires the bundle to declare the URL schemes it can handle. Feather's
mac lane currently runs an unbundled executable, so the API cannot make that executable the system
browser and cannot be meaningfully end-to-end verified on this VM.

The correct implementation sequence is therefore:

1. Define the macOS app-bundle metadata, including `CFBundleURLTypes` for `http` and `https` and a
   stable bundle identifier.
2. Produce/sign or ad-hoc-sign a bundle in packaging, not merely copy the executable.
3. Add the shell settings row and runtime state probe using `NSWorkspace` /
   `URLForApplicationToOpenURL`.
4. Invoke `setDefaultApplication(..., toOpenURLsWithScheme: "https")` only when running inside the
   bundle; keep an explicit unsupported state for development executables.

A button without steps 1-2 would be cosmetic and would either fail silently or train users to distrust
the setting. This is lane-scale once bundle metadata exists, but it is blocked on packaging structure
rather than on the width of the platform call.
