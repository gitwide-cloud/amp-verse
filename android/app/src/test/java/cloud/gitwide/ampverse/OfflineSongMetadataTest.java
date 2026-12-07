package cloud.gitwide.ampverse;

import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class OfflineSongMetadataTest {
    @Test public void checksumMigratesLegacyButPrefersBasicIntegrity() throws Exception {
        JSONObject old = new JSONObject().put("preparation", new JSONObject().put("source_sha256", "legacy"));
        assertEquals("legacy", OfflineSongMetadata.checksum(old));
        old.put("sha256", "current");
        assertEquals("current", OfflineSongMetadata.checksum(old));
        assertEquals("", OfflineSongMetadata.checksum(new JSONObject()));
    }
    @Test public void basicRefreshPreservesManualPreparationAndRemoteBaseline() throws Exception {
        JSONObject old = new JSONObject().put("preparation", new JSONObject().put("bpm",129).put("manual_override",true))
            .put("remote_preparation",new JSONObject().put("bpm",128)).put("revision",new JSONObject().put("old",1));
        JSONObject item = new JSONObject(old.toString());
        OfflineSongMetadata.mergePreparation(item, old, null, "new-sha", "song-key", new JSONArray());
        assertEquals(129,item.getJSONObject("preparation").getInt("bpm"));
        assertTrue(item.getJSONObject("preparation").getBoolean("manual_override"));
        assertEquals(128,item.getJSONObject("remote_preparation").getInt("bpm"));
        assertEquals("new-sha",item.getString("sha256"));
        assertEquals("",item.getJSONObject("preparation").optString("source_sha256"));
        assertTrue(item.getJSONObject("revision").has("old"));
    }
    @Test public void latePreparationMergesAgainstRetainedBaselineWithoutDiscardingManualEdits() throws Exception {
        JSONObject old = new JSONObject().put("preparation",new JSONObject().put("bpm",129).put("cue_in",2))
            .put("remote_preparation",new JSONObject().put("bpm",128).put("cue_in",2));
        JSONObject incoming = new JSONObject().put("preparation",new JSONObject().put("bpm",130).put("cue_in",3))
            .put("revision",new JSONObject().put("incoming",1));
        JSONArray conflicts=new JSONArray();JSONObject item=new JSONObject(old.toString());
        OfflineSongMetadata.mergePreparation(item,old,incoming,"sha","song-key",conflicts);
        assertEquals(129,item.getJSONObject("preparation").getInt("bpm"));
        assertEquals(3,item.getJSONObject("preparation").getInt("cue_in"));
        assertEquals(130,item.getJSONObject("remote_preparation").getInt("bpm"));
        assertEquals(1,conflicts.length());assertEquals("sha",item.getString("sha256"));
    }
    @Test public void basicOnlyTrackNeverInventsDjPreparation() throws Exception {
        JSONObject item=new JSONObject();OfflineSongMetadata.mergePreparation(item,null,null,"sha","song-key",new JSONArray());
        assertFalse(item.has("preparation"));assertFalse(item.has("remote_preparation"));
    }
    @Test public void replacementFileCannotInheritCleanMarkingAndFailureDoesNotMutateEitherRecord()throws Exception {
        JSONObject old=new JSONObject().put("sha256","old-source").put("preparation",new JSONObject().put("source_sha256","old-source").put("content_advisory","Clean").put("cue_in",12));
        JSONObject item=new JSONObject().put("title","Replacement"),incoming=new JSONObject().put("preparation",new JSONObject().put("content_advisory","Explicit"));
        String before=old.toString(),beforeItem=item.toString();JSONArray conflicts=new JSONArray();
        assertThrows(JSONException.class,()->OfflineSongMetadata.mergePreparation(item,old,incoming,"new-source","song-key",conflicts));
        assertEquals(before,old.toString());assertEquals(beforeItem,item.toString());assertEquals(0,conflicts.length());
        assertThrows(JSONException.class,()->OfflineSongMetadata.mergePreparation(item,old,null,"new-source","song-key",conflicts));
        assertEquals(beforeItem,item.toString());
        JSONObject stale=new JSONObject().put("sha256","new-source").put("preparation",old.getJSONObject("preparation"));
        assertThrows(JSONException.class,()->OfflineSongMetadata.requireSameSource(stale,"new-source"));
    }
    @Test public void unchangedAudioRetainsLocalContentChoiceAndReportsAConcurrentRemoteMarking()throws Exception {
        JSONObject baseline=new JSONObject().put("source_sha256","same-source").put("content_advisory","Clean").put("cue_in",2);
        JSONObject old=new JSONObject().put("sha256","same-source").put("preparation",new JSONObject(baseline.toString()).put("content_advisory","Explicit"))
            .put("remote_preparation",baseline);
        JSONObject incoming=new JSONObject().put("preparation",new JSONObject(baseline.toString()).put("content_advisory","Unknown").put("cue_in",3));
        String before=old.toString();JSONObject item=new JSONObject();JSONArray conflicts=new JSONArray();
        OfflineSongMetadata.mergePreparation(item,old,incoming,"same-source","song-key",conflicts);
        assertTrue(ContentAdvisory.isKnownExplicit(item.getJSONObject("preparation")));
        assertEquals(3,item.getJSONObject("preparation").getInt("cue_in"));assertEquals("Unknown",item.getJSONObject("remote_preparation").getString("content_advisory"));
        assertEquals(1,conflicts.length());assertEquals("preparation.song-key.content_advisory",conflicts.getJSONObject(0).getString("field"));assertEquals(before,old.toString());
    }
    @Test public void unidentifiedManualMarkingCannotBeCopiedButLegacyBasicMetadataStillWorks()throws Exception {
        JSONObject unidentified=new JSONObject().put("preparation",new JSONObject().put("content_advisory","Unknown"));
        assertThrows(JSONException.class,()->OfflineSongMetadata.requireSameSource(unidentified,"new-source"));
        assertThrows(JSONException.class,()->OfflineSongMetadata.requireSameSource(new JSONObject().put("preparation",new JSONObject().put("extensions",new JSONObject().put("content_advisory","Clean"))),"new-source"));
        OfflineSongMetadata.requireSameSource(new JSONObject().put("preparation",new JSONObject().put("bpm",128)),"new-source");
        OfflineSongMetadata.requireSameSource(new JSONObject().put("sha256","ABCDEF"),"abcdef");
    }
    @Test public void unmarkedReplacementRetainsExistingIncrementalSyncContract()throws Exception {
        JSONObject old=new JSONObject().put("sha256","old-source").put("preparation",new JSONObject().put("source_sha256","old-source").put("cue_in",2).put("manual_override",true));
        OfflineSongMetadata.requireSameSource(old,"new-source");
        JSONObject item=new JSONObject(),incoming=new JSONObject().put("preparation",new JSONObject().put("cue_in",3));
        OfflineSongMetadata.mergePreparation(item,old,incoming,"new-source","song-key",new JSONArray());
        assertEquals("new-source",item.getString("sha256"));assertFalse(item.getJSONObject("preparation").has("content_advisory"));
        assertEquals(3,item.getJSONObject("preparation").getInt("cue_in"));assertTrue(old.getJSONObject("preparation").getBoolean("manual_override"));
    }
}
