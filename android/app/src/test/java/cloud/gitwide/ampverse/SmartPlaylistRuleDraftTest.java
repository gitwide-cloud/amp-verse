package cloud.gitwide.ampverse;

import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Test;
import static org.junit.Assert.*;

public class SmartPlaylistRuleDraftTest {
    @Test public void serverFiltersPreserveSourcesExceptionsEnergyAndUnknownRules() throws Exception {
        JSONObject saved = new JSONObject("{\"name\":\"EDM\",\"folders\":[\"Dance\"],\"restrict_folders\":true,\"allowed\":[\"server-song\"],\"excluded\":[\"excluded-server-song\"],\"playlist_sources\":[{\"name\":\"Club\",\"songs\":[\"server-song\"]}],\"target_energy\":8,\"energy_progression\":{\"arc\":\"peak\",\"target\":9},\"future_rule\":{\"keep\":true}}");
        JSONObject before = new JSONObject(saved.toString());
        JSONObject draft = new JSONObject(saved.toString());
        draft.put("genres",new JSONArray().put("House"));
        draft.put("filters",new JSONArray().put(new JSONObject().put("type","Number").put("field","Bpm").put("min",120).put("max",135)));
        draft.put("excluded",new JSONArray().put("phone-id-must-not-leak"));
        // Editing the nested draft and cancelling must leave the saved document untouched.
        assertEquals(before.toString(),saved.toString());
        SmartPlaylistRuleDraft.apply(saved,draft,true);
        assertEquals("House",saved.getJSONArray("genres").getString(0));
        assertEquals(120,saved.getJSONArray("filters").getJSONObject(0).getInt("min"));
        saved.remove("genres");saved.remove("filters");
        assertEquals(before.toString(),saved.toString());
    }

    @Test public void appliedRulesAreIndependentAndAllGenresCanBeRestored() throws Exception {
        JSONObject saved = new JSONObject().put("genres",new JSONArray().put("Rock"));
        JSONObject draft = new JSONObject().put("genres",new JSONArray()).put("filters",new JSONArray());
        SmartPlaylistRuleDraft.apply(saved,draft,true);
        draft.getJSONArray("genres").put("Jazz");
        assertEquals(0,saved.getJSONArray("genres").length());
        assertEquals(0,saved.getJSONArray("filters").length());
    }
}
