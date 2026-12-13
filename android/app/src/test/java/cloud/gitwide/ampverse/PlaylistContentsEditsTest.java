package cloud.gitwide.ampverse;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import org.junit.Test;
import static org.junit.Assert.*;

public class PlaylistContentsEditsTest {
    @Test public void checkboxExclusionRestoresWithoutChangingRulesOrPreparation() throws Exception {
        JSONObject original = new JSONObject("{\"name\":\"edm\",\"excluded\":[\"old\"],\"filters\":[{\"bpm\":128}],\"cues\":[8,16],\"_amp_sync\":{\"revision\":7}}");
        String before = original.toString();
        JSONObject excluded = PlaylistContentsEdits.include(original, "song_a", false);
        assertFalse(PlaylistContentsEdits.included(excluded, "song_a"));
        assertEquals(original.getJSONArray("filters").toString(), excluded.getJSONArray("filters").toString());
        assertEquals(original.getJSONArray("cues").toString(), excluded.getJSONArray("cues").toString());
        assertEquals(7, excluded.getJSONObject("_amp_sync").getInt("revision"));
        JSONObject restored = PlaylistContentsEdits.include(excluded, "song_a", true);
        assertTrue(PlaylistContentsEdits.included(restored, "song_a"));
        assertFalse(PlaylistContentsEdits.included(restored, "old"));
        assertEquals(before, original.toString());
    }

    @Test public void repeatedUncheckIsIdempotentAndRecheckRemovesOnlyItsSong() throws Exception {
        JSONObject original = new JSONObject().put("excluded", new JSONArray().put("a").put("b").put("a"));
        JSONObject once = PlaylistContentsEdits.include(original, "a", false);
        JSONObject twice = PlaylistContentsEdits.include(once, "a", false);
        assertEquals(once.toString(), twice.toString());
        assertEquals(2, twice.getJSONArray("excluded").length());
        JSONObject checked = PlaylistContentsEdits.include(twice, "a", true);
        assertEquals("b", checked.getJSONArray("excluded").getString(0));
        assertEquals(1, checked.getJSONArray("excluded").length());
    }

    @Test public void regularMoveKeepsReferenceMetadataAndDeliberateDuplicates() throws Exception {
        JSONObject original = new JSONObject().put("name", "Walk up").put("tracks", new JSONArray()
            .put(new JSONObject().put("track_key", "a").put("cue_in", 12))
            .put(new JSONObject().put("track_key", "b").put("cue_out", 40))
            .put(new JSONObject().put("track_key", "a").put("cue_in", 24)));
        String before = original.toString();
        JSONObject moved = PlaylistContentsEdits.move(original, 2, 0);
        assertEquals(24, moved.getJSONArray("tracks").getJSONObject(0).getInt("cue_in"));
        assertEquals(12, moved.getJSONArray("tracks").getJSONObject(1).getInt("cue_in"));
        assertEquals("b", moved.getJSONArray("tracks").getJSONObject(2).getString("track_key"));
        assertEquals(before, original.toString());
        JSONObject removed = PlaylistContentsEdits.remove(moved, 0);
        assertEquals(2, removed.getJSONArray("tracks").length());
        assertEquals(12, removed.getJSONArray("tracks").getJSONObject(0).getInt("cue_in"));
        assertEquals(3, moved.getJSONArray("tracks").length());
    }

    @Test public void phonePlaylistMovesUseTheSameOrderWithoutChangingMembership() throws Exception {
        JSONObject original = new JSONObject().put("songs", new JSONArray().put("a").put("b").put("c"));
        assertEquals("[\"b\",\"c\",\"a\"]", PlaylistContentsEdits.move(original, 0, 2).getJSONArray("songs").toString());
        assertEquals("[\"a\",\"b\",\"c\"]", original.getJSONArray("songs").toString());
        assertEquals("[\"a\",\"b\",\"c\"]", PlaylistContentsEdits.move(original, 1, 1).getJSONArray("songs").toString());
    }

    @Test public void invalidEditsRetainTheWholeOriginalDocument() throws Exception {
        JSONObject original = new JSONObject().put("songs", new JSONArray().put("a"));
        String before = original.toString();
        assertThrows(JSONException.class, () -> PlaylistContentsEdits.move(original, -1, 0));
        assertThrows(JSONException.class, () -> PlaylistContentsEdits.move(original, 0, 1));
        assertThrows(JSONException.class, () -> PlaylistContentsEdits.remove(original, 1));
        assertThrows(JSONException.class, () -> PlaylistContentsEdits.include(original, "", false));
        assertEquals(before, original.toString());
        assertThrows(JSONException.class, () -> PlaylistContentsEdits.include(new JSONObject().put("excluded", "invalid"), "a", false));
    }
    @org.junit.Test public void offlineSmartEditsImmediatelyExcludeAndRestoreDownloadedAudio() throws Exception {
        JSONObject document = new JSONObject("{\"excluded\":[],\"cues\":{\"a\":8}}");
        JSONArray downloaded = new JSONArray("[\"a\",\"b\",\"c\"]");
        JSONObject unchecked = PlaylistContentsEdits.include(document, "b", false);
        org.junit.Assert.assertArrayEquals(new int[]{0, 2}, PlaylistContentsEdits.offlineOrder(unchecked, true, downloaded));
        org.junit.Assert.assertArrayEquals(new int[]{0, 1, 2}, PlaylistContentsEdits.offlineOrder(
            PlaylistContentsEdits.include(unchecked, "b", true), true, downloaded));
        org.junit.Assert.assertEquals(8, unchecked.getJSONObject("cues").getInt("a"));
    }

    @org.junit.Test public void offlineRegularOrderUsesSavedReferencesAndRetainsIntentionalRepeats() throws Exception {
        JSONObject document = new JSONObject("{\"tracks\":[{\"track_key\":\"b\"},{\"track_key\":\"missing\"},{\"track_key\":\"a\"},{\"track_key\":\"b\"}]}");
        org.junit.Assert.assertArrayEquals(new int[]{1, 0, 1}, PlaylistContentsEdits.offlineOrder(
            document, false, new JSONArray("[\"a\",\"b\",\"c\"]")));
        org.junit.Assert.assertArrayEquals(new int[]{0, 1, 1}, PlaylistContentsEdits.offlineOrder(
            PlaylistContentsEdits.move(document, 0, 2), false, new JSONArray("[\"a\",\"b\",\"c\"]")));
    }
}
