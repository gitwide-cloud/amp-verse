package cloud.gitwide.ampverse;

import java.util.HashSet;
import java.util.Set;
import org.json.JSONArray;
import org.json.JSONObject;

/** Compares a playlist download with the server's current version of that playlist. */
final class OfflineFreshness {
    private OfflineFreshness() {}

    /** Positive for new songs, negative for other changes, zero for no update. */
    static int cardChange(JSONObject list, JSONObject saved, Set<String> skipped) {
        JSONObject envelope = list == null ? null : list.optJSONObject("_sync_envelope");
        if (saved == null || envelope == null || envelope.isNull("revision")
                || envelope.optJSONObject("document") == null || envelope.optBoolean("locked")
                || list.optBoolean("_sync_pending") || list.optBoolean("_sync_blocked")
                || list.optBoolean("_unlisted")) return 0;
        int added = newOnServer(list, saved, skipped);
        if (added != 0) return added;
        return canonical(envelope.opt("revision")).equals(canonical(saved.opt("revision"))) ? 0 : -1;
    }
    /** Songs on the server that the download doesn't have: 0 when up to date, -1 when changed but uncountable. */
    static int newOnServer(JSONObject list, JSONObject saved) {
        return newOnServer(list, saved, java.util.Collections.emptySet());
    }

    static int newOnServer(JSONObject list, JSONObject saved, Set<String> skipped) {
        JSONObject envelope = list == null ? null : list.optJSONObject("_sync_envelope");
        JSONObject document = envelope == null ? null : envelope.optJSONObject("document");
        if (document == null || saved == null
                || canonical(envelope.opt("revision")).equals(canonical(saved.opt("revision")))) return 0;
        if (saved.optBoolean("selected_songs_only") && skipped.isEmpty()) return -1;
        JSONArray tracks = document.optJSONArray("tracks"), have = saved.optJSONArray("track_keys");
        // Smart playlists and downloads saved before this version can't be counted.
        if (tracks == null || have == null) return -1;
        Set<String> accountedFor = new HashSet<>();
        for (int n = 0; n < have.length(); n++) accountedFor.add(have.optString(n));
        accountedFor.addAll(skipped);
        int missing = 0;
        for (int n = 0; n < tracks.length(); n++) {
            JSONObject ref = tracks.optJSONObject(n);
            if (ref == null || ref.optString("track_key").isEmpty()) return -1;
            if (accountedFor.add(ref.optString("track_key"))) missing++;
        }
        return missing;
    }

    static boolean needsRefresh(JSONObject list, JSONObject saved, Set<String> skipped) {
        if (saved == null || list.optBoolean("_sync_pending") || list.optBoolean("_sync_blocked")
                || list.optBoolean("_unlisted")) return false;
        JSONObject envelope = list.optJSONObject("_sync_envelope");
        if (envelope == null || envelope.isNull("revision") || envelope.optBoolean("locked")
                || envelope.optJSONObject("document") == null) return false;
        // An old selective download without its saved choices needs an explicit decision.
        if (saved.optBoolean("selected_songs_only") && skipped.isEmpty()) return false;
        return !canonical(envelope.opt("revision")).equals(canonical(saved.opt("revision")));
    }

    /** Same value regardless of the order its fields were saved in. */
    static String canonical(Object value) {
        if (value instanceof JSONObject) {
            JSONObject object = (JSONObject) value;
            java.util.TreeMap<String, String> sorted = new java.util.TreeMap<>();
            for (java.util.Iterator<String> keys = object.keys(); keys.hasNext();) {
                String key = keys.next();
                sorted.put(key, canonical(object.opt(key)));
            }
            return "{" + sorted + "}";
        }
        if (value instanceof JSONArray) {
            JSONArray array = (JSONArray) value;
            StringBuilder out = new StringBuilder("[");
            for (int n = 0; n < array.length(); n++) out.append(n == 0 ? "" : ",").append(canonical(array.opt(n)));
            return out.append(']').toString();
        }
        return value == null || value == JSONObject.NULL ? "null" : value.getClass().getSimpleName() + ":" + value;
    }
}
