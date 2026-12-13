package cloud.gitwide.ampverse;

import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class PlaylistContentsDataTest {
    private String key(String suffix) { return "song_" + String.join("", java.util.Collections.nCopies(64, suffix)); }
    private JSONObject envelope(String kind) throws Exception { return new JSONObject().put("document_id", kind+"_demo").put("kind",kind); }
    private JSONObject data(String kind) throws Exception {
        return new JSONObject().put("contents_version",1).put("selection_mode","playlist_contents")
            .put("server_id","server").put("library_id","library").put("playlist_id",kind+"_demo")
            .put("kind",kind).put("unavailable",0).put("tracks",new JSONArray().put(row("a","A")));
    }
    private JSONObject row(String suffix,String title) throws Exception {
        return new JSONObject().put("reference",new JSONObject().put("library_id","library").put("track_key",key(suffix)).put("relative_path",title+".mp3"))
            .put("title",title).put("artist","Artist").put("duration",120).put("included",true);
    }
    @Test public void wrongAuthorityAndPlayableSnapshotsCannotBecomeEditorMetadata() throws Exception {
        JSONObject data=data("smart");
        assertThrows(JSONException.class,()->PlaylistContentsData.validate(data,"another","library",envelope("smart")));
        data.put("selection_mode","eligible_snapshot");
        assertThrows(JSONException.class,()->PlaylistContentsData.validate(data,"server","library",envelope("smart")));
        data.put("selection_mode","playlist_contents").getJSONArray("tracks").getJSONObject(0).getJSONObject("reference").put("relative_path","../song.mp3");
        assertThrows(JSONException.class,()->PlaylistContentsData.validate(data,"server","library",envelope("smart")));
    }
    @Test public void pendingOfflineCheckboxWinsWithoutRemovingGreyRows() throws Exception {
        JSONObject data=data("smart"),document=new JSONObject().put("excluded",new JSONArray().put(key("a")));
        JSONArray rows=PlaylistContentsData.rows(data,document,true);
        assertEquals(1,rows.length());assertFalse(rows.getJSONObject(0).getBoolean("included"));
        assertTrue(data.getJSONArray("tracks").getJSONObject(0).getBoolean("included"));
        assertTrue(PlaylistContentsData.rows(data,PlaylistContentsEdits.include(document,key("a"),true),true).getJSONObject(0).getBoolean("included"));
    }
    @Test public void missingAndRepeatedNormalEntriesRetainTheirExactPositions() throws Exception {
        JSONObject data=data("normal"),ref=data.getJSONArray("tracks").getJSONObject(0).getJSONObject("reference");
        JSONObject missing=new JSONObject().put("library_id","library").put("track_key",key("b")).put("relative_path","Folder/Missing Song.mp3");
        JSONObject document=new JSONObject().put("tracks",new JSONArray().put(ref).put(missing).put(ref));
        JSONArray rows=PlaylistContentsData.rows(data,document,false);
        assertEquals(3,rows.length());assertEquals("Missing Song",rows.getJSONObject(1).getString("title"));
        assertTrue(rows.getJSONObject(1).getBoolean("unavailable"));assertEquals(2,rows.getJSONObject(2).getInt("entry_index"));
        assertEquals(3,document.getJSONArray("tracks").length());
    }
    @Test public void selectionChangeAfterResponseRejectsTheWholeResult() throws Exception {
        final int[] calls={0};
        JSONObject status=new JSONObject().put("server_id","server").put("library_id","library").put("catalog_state","ready")
            .put("capabilities",new JSONObject().put("playlist_contents",1));
        assertThrows(java.io.IOException.class,()->PlaylistContentsData.fetch(path->{calls[0]++;return path.equals("/api/status")?status:data("smart");},
            ()->calls[0]<2,"server","library",envelope("smart")));
        assertEquals(2,calls[0]);
    }
    @Test public void olderServerRequiresAnUpdateInsteadOfPretendingEligibleSongsAreComplete() throws Exception {
        final int[] calls={0};JSONObject status=new JSONObject().put("server_id","server").put("library_id","library").put("capabilities",new JSONObject());
        assertThrows(java.io.IOException.class,()->PlaylistContentsData.fetch(path->{calls[0]++;return status;},()->true,"server","library",envelope("smart")));
        assertEquals(1,calls[0]);
        assertEquals("Song",PlaylistContentsData.title("","Folder/Song.mp3"));
        assertEquals("AC/DC",PlaylistContentsData.title("AC/DC","Folder/Song.mp3"));
    }
}
