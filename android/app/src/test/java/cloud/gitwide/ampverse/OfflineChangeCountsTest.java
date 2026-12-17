package cloud.gitwide.ampverse;

import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Test;
import static org.junit.Assert.*;

public class OfflineChangeCountsTest {
    private static JSONObject saved(String... keys) throws Exception {
        return new JSONObject().put("track_keys", new JSONArray(keys));
    }

    @Test public void retriesDoNotDoubleCountAndRestoredSongsCancelOut() throws Exception {
        JSONObject old = saved("a", "b", "c", "c");
        JSONArray pending = new JSONArray().put(new JSONObject().put("track_key", "b"));
        JSONArray kept = new JSONArray().put("a").put("c");
        OfflineChangeCounts.afterCleanup(old, pending, kept);
        OfflineChangeCounts.afterCleanup(old, pending, kept);
        assertEquals(1, old.getJSONArray("removed_keys").length());
        JSONObject fresh = saved("c", "d", "d", "a");
        OfflineChangeCounts.afterDownload(new JSONObject(old.toString()), fresh);
        assertEquals("+1 new, −1 removed", fresh.getString("last_download_change"));
        JSONObject restored = saved("b", "c", "a");
        OfflineChangeCounts.afterDownload(old, restored);
        assertEquals("Up to date", restored.getString("last_download_change"));
    }

    @Test public void olderDownloadsDoNotInventTotals() throws Exception {
        JSONObject fresh = saved("new");
        OfflineChangeCounts.afterDownload(null, fresh);
        OfflineChangeCounts.afterDownload(new JSONObject(), fresh);
        assertFalse(fresh.has("last_download_change"));
        OfflineChangeCounts.afterDownload(saved("old", "older"), fresh);
        assertEquals("+1 new, −2 removed", fresh.getString("last_download_change"));
    }
}