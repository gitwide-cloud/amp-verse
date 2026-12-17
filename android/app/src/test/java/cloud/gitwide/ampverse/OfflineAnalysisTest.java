package cloud.gitwide.ampverse;

import org.json.JSONObject;
import org.junit.Test;
import static org.junit.Assert.*;

public class OfflineAnalysisTest {
    @Test public void savedCuesAloneAreNotAnalysis() throws Exception {
        JSONObject prep = new JSONObject().put("analysis", JSONObject.NULL).put("bpm", 128);
        JSONObject metadata = new JSONObject().put("preparation", prep)
                .put("preparation_current", true).put("preparation_available", true);
        assertFalse(OfflineAnalysis.ready(metadata));
        prep.put("analysis", new JSONObject().put("engine", "fixture"));
        assertTrue(OfflineAnalysis.ready(metadata));
        metadata.put("preparation_current", false);
        assertFalse(OfflineAnalysis.ready(metadata));
        prep.remove("analysis");
        metadata.put("preparation_current", true);
        assertTrue("Legacy response", OfflineAnalysis.ready(metadata));
    }

    @Test public void unrelatedChangesAndReconnectsDoNotClaimFinishedSongs() throws Exception {
        JSONObject counts = new JSONObject().put("analysis", 4).put("preparation", 2);
        JSONObject state = new JSONObject().put("epoch", "first").put("changes", counts);
        JSONObject saved = new JSONObject().put("analysis_at_download", OfflineAnalysis.stamp(state));
        counts.put("playlists", 5);
        assertFalse(OfflineAnalysis.changed(saved, OfflineAnalysis.stamp(state)));
        counts.put("analysis", 5);
        assertTrue(OfflineAnalysis.changed(saved, OfflineAnalysis.stamp(state)));
        counts.put("analysis", 4).put("preparation", 3);
        assertTrue(OfflineAnalysis.changed(saved, OfflineAnalysis.stamp(state)));
        state.put("epoch", "second");
        assertFalse(OfflineAnalysis.changed(saved, OfflineAnalysis.stamp(state)));
        assertFalse(OfflineAnalysis.changed(saved, null));
        assertFalse(OfflineAnalysis.changed(new JSONObject(), OfflineAnalysis.stamp(state)));
    }
}