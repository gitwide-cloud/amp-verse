package cloud.gitwide.ampverse;

import static org.junit.Assert.*;
import org.junit.Test;

public class JoinLoadControlTest {
    @Test public void firstStartAndRebufferUseDifferentDeadlines() {
        assertFalse(JoinLoadControl.directFeedReady(249_999, false, 1f));
        assertTrue(JoinLoadControl.directFeedReady(250_000, false, 1f));
        assertFalse(JoinLoadControl.directFeedReady(449_999, true, 1f));
        assertTrue(JoinLoadControl.directFeedReady(450_000, true, 1f));
    }

    @Test public void fasterPlaybackNeedsTheSameAmountOfListeningTimeBuffered() {
        assertFalse(JoinLoadControl.directFeedReady(300_000, false, 1.5f));
        assertTrue(JoinLoadControl.directFeedReady(375_000, false, 1.5f));
    }
}
