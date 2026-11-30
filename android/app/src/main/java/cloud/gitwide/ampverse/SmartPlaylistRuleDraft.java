package cloud.gitwide.ampverse;

import org.json.JSONObject;

/** Copies only controls exposed by this editor; server identities and sources stay opaque. */
final class SmartPlaylistRuleDraft {
    private SmartPlaylistRuleDraft() {}

    static void apply(JSONObject destination, JSONObject draft, boolean serverFiltersOnly) throws Exception {
        JSONObject snapshot = new JSONObject(draft.toString());
        String[] keys = serverFiltersOnly
                ? new String[]{"genres", "filters"}
                : new String[]{"genres", "filters", "excluded", "preferred", "recognition_song",
                        "energy_progression", "recent_repeat", "fallback", "use_manual_cues"};
        for (String key : keys) {
            if (snapshot.has(key)) destination.put(key, snapshot.get(key));
            else destination.remove(key);
        }
    }
}
