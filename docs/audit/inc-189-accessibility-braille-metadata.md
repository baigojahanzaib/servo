# Increment 189 — braille accessibility metadata

`aria-braillelabel` and `aria-brailleroledescription` are now serialized into AccessKit braille
metadata, including dynamic attribute updates. These attributes are braille-specific alternatives
to the accessible label and role description for braille displays.

Verification: release accessibility test coverage added for initial values, removal, and mutation.
