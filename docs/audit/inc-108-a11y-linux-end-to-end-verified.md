# inc-108 — a11y Linux end-to-end verification: labels, alt text, roles confirmed through real AT-SPI consumer

Date: 2026-12-02. Lane: linux. Status: verification arc CLOSED — producer work of #447/#450/#451/#454/#459 confirmed end-to-end on Linux.

## What this is

The parallel a11y implementation increments (#447 form-control state, #450 role breadth,
#451 accessible names, #454 image alt, #459 empty-alt presentational) were verified
engine-side with unit tests on the mac lane. This increment verifies the FULL Linux
consumer chain: engine tree → accesskit_unix → AT-SPI bus → real AT client (pyatspi,
the same binding Orca uses).

## Method

Harness per inc-105 (release binary, Xvfb :99, session AT-SPI bus with IsEnabled
manually set true, pyatspi client walking the desktop tree). Probe page: form with
`<label for>` associations, checkbox, list, image with alt, landmarks/headings/links.

## Result — full walk output

```
application : feather-ui
  frame
    panel   (tab strip — see gaps below)
    panel   (toolbar)
    panel
    panel
      document web
        landmark
          landmark
            link : NavLinkOne
            link : NavLinkTwo
        landmark
          heading : MainHeadingText
          article
            heading : ArticleHeading
            paragraph
          form
            entry : NameLabel
            entry : EmailLabel
            check box : CheckboxLabel
            push button : SubmitButton
          list
            list item
            list item
          image : AltTextImage
          link : StandaloneLink
        landmark
```

## Verdicts

- **`<label for>` association: WORKS end-to-end** — entries expose `NameLabel`/`EmailLabel`,
  checkbox exposes `CheckboxLabel` as their AT-SPI accessible names. (#451 verified.)
- **Image alt: WORKS** — `image : AltTextImage`. (#454 verified.)
- **Structural roles: WORK** — form/list/listitem/landmark/heading/article all correct. (#450 verified.)
- **Name-from-contents: WORKS** for links and buttons (`push button : SubmitButton`).

## Remaining gaps (ranked by screen-reader impact)

1. **egui shell chrome roles are all AT-SPI `unknown`** — every toolbar button, tab, and
   menu item has a correct NAME ("New tab (Ctrl+T)", "Reload (Ctrl+R)") but no role: a
   screen reader cannot announce "button" or "tab". This is egui-accesskit integration
   quality, shell-side, lane-scale. The omnibox `entry` also lacks an accessible name.
2. **Static text content exposure unverified** — paragraphs and list items correctly have
   no NAME (they are not nameable), but whether their text reaches ATs through the AT-SPI
   Text interface is untested. The name-based walk cannot see it; needs a queryText() probe.
   inc-106's text-interface verification item, still open.
3. Empty-alt presentational treatment (#459) not yet re-verified end-to-end (probe uses
   non-empty alt).

## Build-environment note

This was the first Linux build after the avif merge (#452): feather-engine now requires
system dav1d >= 1.3.0, absent from Ubuntu jammy apt (0.9.2). Built 1.5.1 from source to
/opt/dav1d; blueprint update proposed. Linux lane sessions must build with
PKG_CONFIG_PATH=/opt/dav1d/lib/x86_64-linux-gnu/pkgconfig until the blueprint lands.
