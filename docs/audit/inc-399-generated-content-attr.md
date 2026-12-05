# Increment 399: generated-content `attr()` exposure

Chromium exposes basic generated-content attribute substitution: `content: attr(data-label)` produces a static text accessibility object containing the host element's attribute value, while a missing attribute produces no text object. Servo now parses basic `attr(name)` content items, resolves them against the pseudo-element's originating element during box construction, and exposes the resulting rendered text through the same generated-content accessibility path as literal strings.

Attribute mutation is mechanism-level rather than test-special-cased: generating content from `attr()` marks the originating node with the existing `USES_ATTR_IN_CONTENT_ATTRIBUTE` flag. Later attribute mutations dirty that node's content/heritage, causing style/layout and the accessibility tree to update. The flag was pre-existing infrastructure but had no consumer because `attr()` was not represented in generated content.

Validation on Linux: compile passes and the focused generated-content `attr()` accessibility test passes, covering both initial substitution and live `data-label` mutation.

Remaining limitations: this implements the common string form `attr(name)`. CSS Values typed attribute substitutions, explicit fallback arguments, namespace selectors, and non-string type coercion are not yet represented in the computed content model. Attribute dirtying remains deliberately coarse: any attribute mutation on a flagged element restyles it rather than only the referenced attribute.
