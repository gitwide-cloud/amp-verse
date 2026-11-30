package cloud.gitwide.ampverse;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class OfflinePlaylistPruneTest {
    private JSONObject item(String path,String file)throws Exception{return new JSONObject().put("track_key",PlaylistSyncModel.trackKey(path)).put("file",file);}
    private JSONObject album()throws Exception{return new JSONObject().put("playlist",new JSONObject().put("tracks",new JSONArray().put("a.mp3").put("b.mp3").put("a.mp3"))).put("items",new JSONArray().put(item("a.mp3","a.mp3")).put(item("b.mp3","b.mp3")).put(item("a.mp3","a.mp3")));}
    @Test public void confirmedNormalRemovalDeduplicatesPendingFilesAndRetainsOtherSongs()throws Exception{
        JSONObject original=album(),envelope=new JSONObject().put("kind","normal").put("document",new JSONObject().put("tracks",new JSONArray().put(new JSONObject().put("track_key",PlaylistSyncModel.trackKey("b.mp3")))));
        JSONObject next=OfflinePlaylistPrune.plan(original,envelope);assertEquals(1,next.getJSONArray("items").length());assertEquals(1,next.getJSONArray("pending_removals").length());assertEquals("a.mp3",next.getJSONArray("pending_removals").getJSONObject(0).getString("file"));assertEquals(1,next.getJSONObject("playlist").getJSONArray("tracks").length());assertEquals(3,original.getJSONArray("items").length());assertTrue(PlaylistSyncModel.equal(next,OfflinePlaylistPrune.plan(next,envelope)));
    }
    @Test public void smartRemovalUsesExplicitExclusionsAndRetainsDurablePendingWork()throws Exception{
        JSONObject original=album().put("pending_removals",new JSONArray().put(item("old.mp3","old.mp3")));
        JSONObject envelope=new JSONObject().put("kind","smart").put("document",new JSONObject().put("excluded",new JSONArray().put(PlaylistSyncModel.trackKey("b.mp3"))));
        JSONObject next=OfflinePlaylistPrune.plan(original,envelope);assertEquals(2,next.getJSONArray("items").length());assertEquals(2,next.getJSONArray("pending_removals").length());assertTrue(PlaylistSyncModel.equal(next,OfflinePlaylistPrune.plan(next,envelope)));
    }
}
