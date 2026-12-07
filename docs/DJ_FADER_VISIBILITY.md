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


Follow-up: removed the two-deck short-window270px ceiling too. Default Deck retains a usable130px platter in short cards; finite pane/rack
overflow keeps its lower controls reachable without displacing the Library. Fader regression now clears observations each frame and checks complete
slider containment against the actual nominal card clip from369px upward. Smaller workspaces use
scrollable overflow rather than shrinking controls to unusable sizes. Pointer divider checks
cover six-deck tall and two-deck short workspaces. Lab stem/filter/EQ controls use
the same vertical faders, wrapping rows on narrow panels. Hover text explains
content badges, transports, page choices, stem settings, pad toggle and resets.

Owner’s global UI direction: no arbitrary maximum panel/fader sizes; size from
the available viewport, reflow or scroll at small sizes, preserve usable targets.
This patch covers DJ and Lab mixer controls, not a claim of an application-wide
responsive-layout audit. Cue/sampler interaction and screenshots still need
qualification. RC37 must be recut after accepted changes merge.


CI d4cac46:642passed/3failed. Default fader containment and Lab finite-scroll
checks passed; failures caught a hidden platter, a bottom auxiliary extending
past its viewport, and9px pane overflow. New candidate restores the platter,
reserves each quick row’s actual minimum height, and provides pane overflow.
The bank divider also respects the opposite bank’s space instead of resetting
both banks to equal widths. Qualification remains pending.


Source3a3568f Linux:644passed/1failed. Faders, platter readability, Lab finite
scroll, integrated cue/sampler toggle, Library divider and short-pane containment
passed. Remaining failure: bottom auxiliary row clipped in a wide1000px-high
workspace. Follow-up omits the optional drag hint on short auxiliary cards,
retaining title, state and transport within their actual height; the full hint
remains on taller cards. Added actual wheel-driven tiny-deck reachability test.


Source75066b8 passed the full Linux workspace unit suite, including646 desktop
checks (76special tests separately scheduled), the tiny wheel-driven reachability
case, default faders, integrated cue/sampler controls, both Library-divider
assertions, platter readability and all resize cases. Subsequent clocked audio
and transport checks also passed. Strict Clippy found one collapsible nested if
in the new test; the follow-up uses a let-chain, with no production-code change.
Fresh release qualification and rendered screenshots are still required before
publishing RC37. No strict-Clippy/release pass is claimed yet.
