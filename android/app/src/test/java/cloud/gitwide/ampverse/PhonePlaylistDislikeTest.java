package cloud.gitwide.ampverse;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class PhonePlaylistDislikeTest {
    @Test public void smartExclusionIsPersistentIdempotentAndPreservesRules()throws Exception {
        JSONObject original=new JSONObject().put("genres",new JSONArray().put("EDM")).put("excluded",new JSONArray().put("old")).put("name","EDM");
        JSONObject result=PhonePlaylistDislike.edit(original,true,"wrong-song");
        result=PhonePlaylistDislike.edit(result,true,"wrong-song");
        assertEquals(2,result.getJSONArray("excluded").length());assertEquals("EDM",result.getJSONArray("genres").getString(0));assertEquals(1,original.getJSONArray("excluded").length());
    }
    @Test public void regularPlaylistRemovesEveryOccurrenceAndPreservesOtherOrder()throws Exception {
        JSONObject original=new JSONObject().put("songs",new JSONArray().put("a").put("bad").put("b").put("bad"));
        assertEquals("[\"a\",\"b\"]",PhonePlaylistDislike.edit(original,false,"bad").getJSONArray("songs").toString());assertEquals(4,original.getJSONArray("songs").length());
    }
    @Test public void serverPlaylistEditsReferencesWithoutChangingFilesOrOtherFields()throws Exception {
        JSONObject a=new JSONObject().put("track_key","a").put("relative_path","music/a.mp3"),b=new JSONObject().put("track_key","b").put("relative_path","music/b.mp3");
        JSONObject original=new JSONObject().put("tracks",new JSONArray().put(a).put(b).put(a)).put("version",1);
        JSONObject result=PhonePlaylistDislike.edit(original,false,"a");assertEquals(1,result.getJSONArray("tracks").length());assertEquals("music/b.mp3",result.getJSONArray("tracks").getJSONObject(0).getString("relative_path"));assertEquals(1,result.getInt("version"));assertEquals(3,original.getJSONArray("tracks").length());
    }
}
