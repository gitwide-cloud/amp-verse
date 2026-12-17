package cloud.gitwide.ampverse;

import java.util.LinkedHashSet;
import java.util.Set;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Count distinct saved songs, including removals that cleanup already applied. */
final class OfflineChangeCounts {
    private OfflineChangeCounts() {}

    private static Set<String> keys(JSONArray array) {
        Set<String> result = new LinkedHashSet<>();
        if (array != null) {
            for (int i = 0; i < array.length(); i++) {
                String key = array.optString(i);
                if (!key.isEmpty()) result.add(key);
            }
        }
        return result;
    }

    private static Set<String> previous(JSONObject saved) {
        Set<String> before = keys(saved.optJSONArray("track_keys"));
        before.addAll(keys(saved.optJSONArray("removed_keys")));
        return before;
    }

    static void afterCleanup(JSONObject saved, JSONArray pending, JSONArray kept) throws JSONException {
        Set<String> removed = previous(saved);
        for (int i = 0; i < pending.length(); i++) {
            String key = pending.getJSONObject(i).optString("track_key");
            if (!key.isEmpty()) removed.add(key);
        }
        removed.removeAll(keys(kept));
        saved.put("removed_keys", new JSONArray(removed));
        saved.put("track_keys", kept);
        if (!removed.isEmpty()) saved.remove("last_download_change");
    }

    static void afterDownload(JSONObject old, JSONObject saved) throws JSONException {
        if (old == null || !old.has("track_keys")) return;
        Set<String> before = previous(old);
        Set<String> after = keys(saved.getJSONArray("track_keys"));
        int total = after.size();
        after.removeAll(before);
        int added = after.size();
        int removed = before.size() - (total - added);
        saved.put("last_download_change", added == 0 && removed == 0
                ? "Up to date" : "+" + added + " new, −" + removed + " removed");
    }
}