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
