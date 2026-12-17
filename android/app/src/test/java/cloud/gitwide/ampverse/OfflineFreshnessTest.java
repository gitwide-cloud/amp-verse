package cloud.gitwide.ampverse;

import static org.junit.Assert.*;
import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Test;

public class OfflineFreshnessTest {
    private static JSONObject list(String revision, String... keys) throws Exception {
        JSONArray tracks = new JSONArray();
        for (String key : keys) tracks.put(new JSONObject().put("track_key", key));
        return new JSONObject().put("_sync_envelope", new JSONObject().put("revision", revision)
                .put("document", new JSONObject().put("tracks", tracks)));
    }
    private static JSONObject saved(String revision, String... keys) throws Exception {
        return new JSONObject().put("revision", revision).put("track_keys", new JSONArray(keys));
    }
    @Test public void cardOffersUpdatesForOrderAndRemovalWithoutInventingNewSongs() throws Exception {
        JSONObject download = saved("r1", "a", "b");
        java.util.Set<String> none = java.util.Collections.emptySet();
        assertEquals(-1, OfflineFreshness.cardChange(list("r2", "b", "a"), download, none));
        assertEquals(-1, OfflineFreshness.cardChange(list("r2", "b"), download, none));
        assertEquals(0, OfflineFreshness.cardChange(list("r1", "a", "b"), download, none));
        assertEquals(1, OfflineFreshness.cardChange(list("r2", "a", "b", "c", "d"), download,
                java.util.Collections.singleton("d")));
    }
    @Test public void countsOnlySongsTheDownloadIsMissing() throws Exception {
        assertEquals(0, OfflineFreshness.newOnServer(list("r1", "a", "b"), saved("r1", "a", "b")));
        assertEquals(2, OfflineFreshness.newOnServer(list("r2", "a", "b", "c", "d"), saved("r1", "a", "b")));
        // A removal alone changes the revision but adds nothing.
        assertEquals(0, OfflineFreshness.newOnServer(list("r3", "a"), saved("r1", "a", "b")));
    }
    @Test public void revisionFieldOrderDoesNotCountAsAChange() throws Exception {
        JSONObject list = new JSONObject().put("_sync_envelope", new JSONObject()
                .put("revision", new JSONObject("{\"device\":\"desk\",\"counter\":4}"))
                .put("document", new JSONObject().put("tracks", new JSONArray().put(new JSONObject().put("track_key", "z")))));
        JSONObject saved = new JSONObject().put("revision", new JSONObject("{\"counter\":4,\"device\":\"desk\"}")).put("track_keys", new JSONArray());
        assertEquals(0, OfflineFreshness.newOnServer(list, saved));
        saved.put("revision", new JSONObject("{\"counter\":5,\"device\":\"desk\"}"));
        assertEquals(1, OfflineFreshness.newOnServer(list, saved));
    }
    @Test public void uncountableChangesAreReportedAsChanged() throws Exception {
        JSONObject smart = new JSONObject().put("_sync_envelope", new JSONObject().put("revision", "r2").put("document", new JSONObject()));
        assertEquals(-1, OfflineFreshness.newOnServer(smart, saved("r1", "a")));
        assertEquals(-1, OfflineFreshness.newOnServer(list("r2", "a"), new JSONObject().put("revision", "r1")));
        assertEquals(0, OfflineFreshness.newOnServer(list("r2", "a"), null));
    }
    @Test public void selectedDownloadsDoNotReportSkippedSongsAsNew() throws Exception {
        JSONObject partial = saved("r1", "a").put("selected_songs_only",true);
        assertEquals(0, OfflineFreshness.newOnServer(list("r1","a","b"), partial));
        assertEquals(-1, OfflineFreshness.newOnServer(list("r2","a","b","c"), partial));
    }
    @Test public void countOnlyNewSongsAfterOfflineSelection() throws Exception {
        JSONObject partial = saved("r1", "a").put("selected_songs_only", true);
        java.util.Set<String> skipped = java.util.Collections.singleton("b");
        assertEquals(1, OfflineFreshness.newOnServer(list("r2", "a", "b", "c"), partial, skipped));
        assertEquals(0, OfflineFreshness.newOnServer(list("r3", "b", "a"), partial, skipped));
    }

    @Test public void repeatedSongNeedsOnlyOneDownload() throws Exception {
        assertEquals(1, OfflineFreshness.newOnServer(list("r2", "a", "b", "b"), saved("r1", "a")));
    }
    @org.junit.Test public void refreshRequiresAnExistingDownloadAndAnAcceptedChange() throws Exception {
        JSONObject envelope = new JSONObject().put("document", new JSONObject()).put("revision", "v2");
        JSONObject list = new JSONObject().put("_sync_envelope", envelope);
        JSONObject saved = new JSONObject().put("revision", "v1");
        java.util.Set<String> none = java.util.Collections.emptySet();
        assertFalse(OfflineFreshness.needsRefresh(list, null, none));
        assertTrue(OfflineFreshness.needsRefresh(list, saved, none));
        for (String field : new String[]{"_sync_pending", "_sync_blocked", "_unlisted"}) {
            list.put(field, true);
            assertFalse(OfflineFreshness.needsRefresh(list, saved, none));
            list.remove(field);
        }
        envelope.put("locked", true);
        assertFalse(OfflineFreshness.needsRefresh(list, saved, none));
        envelope.remove("locked");
        saved.put("revision", "v2");
        assertFalse(OfflineFreshness.needsRefresh(list, saved, none));
    }

    @org.junit.Test public void missingChoicesNeverTurnASelectiveDownloadIntoAFullDownload() throws Exception {
        JSONObject list = new JSONObject().put("_sync_envelope",
                new JSONObject().put("document", new JSONObject()).put("revision", 2));
        JSONObject saved = new JSONObject().put("revision", 1).put("selected_songs_only", true);
        assertFalse(OfflineFreshness.needsRefresh(list, saved, java.util.Collections.emptySet()));
        assertTrue(OfflineFreshness.needsRefresh(list, saved, java.util.Collections.singleton("skipped")));
    }
}
