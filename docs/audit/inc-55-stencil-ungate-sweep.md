# Audit increment 55 — stencil-ungate regression sweep (windows lane)

15/15 sites clean (zero panics, pages reaching Complete) on the release build
with the module stencil-compile path ungated by default (servo#357):

cnn, twitch, github, youtube, reddit, amazon, bbc, x, ebay, stackoverflow,
imdb, linkedin, weather, vuejs, cluely — all alive, all Complete.

This is the regression evidence for the stencil ungate specifically: the path
change affects every ES module execution globally, and the sweep shows no
breakage across the module-heavy site mix. Harness: per-iteration session.json
removal, zombie-free boots, log-based telemetry (no devtools dependence).
