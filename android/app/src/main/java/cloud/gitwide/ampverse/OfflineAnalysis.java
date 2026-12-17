package cloud.gitwide.ampverse;

import org.json.JSONException;
import org.json.JSONObject;

/** Library events are hints, not proof that a particular song has been analysed. */
final class OfflineAnalysis {
    private OfflineAnalysis() {}

    static boolean ready(JSONObject metadata) {
        JSONObject prep = metadata.optJSONObject("preparation");
        if (!metadata.optBoolean("preparation_current") || !metadata.optBoolean("preparation_available"))
            return false;
        // Older servers omit the analysis field. Current servers send null for cues alone.
        return prep != null && (!prep.has("analysis") || prep.optJSONObject("analysis") != null);
    }

    static JSONObject stamp(JSONObject event) throws JSONException {
        JSONObject changes = event.getJSONObject("changes");
        return new JSONObject().put("epoch", event.getString("epoch"))
                .put("analysis", changes.getLong("analysis"))
                .put("preparation", changes.getLong("preparation"));
    }

    static boolean changed(JSONObject saved, JSONObject current) {
        JSONObject previous = saved.optJSONObject("analysis_at_download");
        if (current == null || previous == null || !current.optString("epoch").equals(previous.optString("epoch")))
            return false;
        return current.optLong("analysis") > previous.optLong("analysis")
                || current.optLong("preparation") > previous.optLong("preparation");
    }
}