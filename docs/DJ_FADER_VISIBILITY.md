# DJ fader visibility follow-up

Owner reports RC36 default Deck page blank beneath transport, even fullscreen;
Library divider appears inert. Additional requirements: faders scale with space,
remain accessible at supported window sizes, and buttons explain their actions
on hover, including the C/E/? content marking next to Dislike.

Source findings: the short-card Deck page (4) intentionally draws no controls;
main rack height is capped at470px in six-deck mode. These interact: growing the
window never reaches the tall-card layout, and decreasing saved Library height
may leave the deck extent unchanged.

Regression work: actual default-card render checks all six visible fader hit
rectangles; pointer-driven Library divider test checks that decks grow. Test
qualification and screenshots pending. No audio behavior, music files or saved
preparation changes are intended.


Follow-up: removed the two-deck short-window270px ceiling too. Default Deck
uses compact identity/transport below360px instead of hiding faders behind the
platter. Fader regression now clears observations each frame and checks complete
slider containment against the actual nominal card clip. Pointer divider checks
cover six-deck tall and two-deck short workspaces. Lab stem/filter/EQ controls use
the same vertical faders, wrapping rows on narrow panels. Hover text explains
content badges, transports, page choices, stem settings, pad toggle and resets.

Owner’s global UI direction: no arbitrary maximum panel/fader sizes; size from
the available viewport, reflow or scroll at small sizes, preserve usable targets.
This patch covers DJ and Lab mixer controls, not a claim of an application-wide
responsive-layout audit. Cue/sampler interaction and screenshots still need
qualification. RC37 must be recut after accepted changes merge.
