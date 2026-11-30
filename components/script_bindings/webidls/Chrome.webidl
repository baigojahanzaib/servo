/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// Non-standard Chrome object — present on every Chrome window. Sign-in and
// anti-fraud scripts probe its existence and shape; the shell's UA already
// claims Chrome, so the object must exist or the surface contradicts itself.
[Exposed=Window]
interface Chrome {
  readonly attribute ChromeApp app;
  readonly attribute ChromeRuntime runtime;
  object csi();
  object loadTimes();
};

[Exposed=Window]
interface ChromeApp {
  readonly attribute boolean isInstalled;
};

[Exposed=Window]
interface ChromeRuntime {
  // In page context Chrome exposes connect/sendMessage that error without an
  // extension context; presence of the object itself is the probed surface.
};
