# Testing fluid keys in the next engine update

This guide is prepared for the next build. It is not a claim that RC52 contains fluid keys.

A fluid key is the musical key at this point in the song. Some songs change key; many stay in one. The deck should follow the current passage, and Auto Mix should compare the keys where its blend actually starts and finishes.

## A simple listening check

1. Use two familiar songs. Start with a song whose pitch or final chorus noticeably changes.
2. In Library, run the normal analysis action only when the release notes say the new engine is included. Keep your manual cues and reviewed grid. Protected preparation should offer a proposal rather than replace your work.
3. Play the song and watch the Camelot key beside the deck. Seek before and after the change; the displayed key should follow the passage. A section with no clear pitch may show --. That is preferable to inventing a confident answer.
4. If you set a key manually, it stays authoritative. Review a generated timeline explicitly if you want to use its changes instead.
5. Run Auto Mix and flag a bad blend using Flag last mix. A good key result does not prove the drums, lyrics, timing or loudness will mix well; those have separate checks.

## What feedback helps

Song title, the time where the key sounded wrong, whether the display changed too early/late, and whether a manual key was set. You do not need to prepare annotations or learn musical notation. Optional examples: "at2:14 it changed, but the final chorus starts2:20" or "this song stays in one key but the display flickers".

The generated tests check known tones, modulation, uncertainty, source validation and saved-data protection. They cannot establish real-song accuracy. The existing19/21 real-music loudness result remains open; no thresholds were changed to hide it.

Update the desktop, server and phone together before sharing newly generated heuristic7 analysis. Older apps keep working with older preparation but may not understand new engine evidence. Model packs remain optional; fluid-key chroma itself adds no neural model.
