package cloud.gitwide.ampverse;

import java.io.IOException;
import java.util.*;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class PlaylistSyncPlaybackTest {
    private JSONObject status() throws Exception {
        return new JSONObject().put("server_id","server-A").put("library_id","library-A")
            .put("capabilities",new JSONObject().put("playlist_snapshot","library_path_v1").put("private_audio","library_path_v1"));
    }
    private JSONObject envelope(boolean smart) throws Exception {
        return new JSONObject().put("document_id",smart?"smart_edm":"normal_saved").put("kind",smart?"smart":"normal");
    }
    private JSONObject snapshot(boolean smart) throws Exception {
        return new JSONObject().put("library_id","library-A").put("playlist_id",smart?"smart_edm":"normal_saved")
            .put("selection_mode",smart?"eligible_snapshot":"ordered").put("unavailable",1)
            .put("tracks",new JSONArray().put(new JSONObject().put("path","Music/A.mp3")).put(new JSONObject().put("path","Music/A.mp3")));
    }
    @Test public void normalAndSmartUseReadOnlyServerSelectionWithoutLocalFiles() throws Exception {
        for(boolean smart:new boolean[]{false,true}) {
            List<String> requests=new ArrayList<>();
            CastLibraryModel.Snapshot result=PlaylistSyncPlayback.resolve(path->{requests.add(path);return path.equals("/api/status")?status():snapshot(smart);},()->true,"server-A","library-A",envelope(smart));
            assertEquals("[\"Music/A.mp3\",\"Music/A.mp3\"]",result.paths.toString());
            assertEquals(1,result.unavailable);assertEquals(smart,result.smart);
            assertEquals(3,requests.size());assertEquals("/api/status",requests.get(0));assertEquals("/api/status",requests.get(2));
            assertTrue(requests.get(1).startsWith("/api/player/playlist?"));
            for(String path:requests)assertFalse(path.contains("/play?"));
        }
    }
    @Test public void switchingServersDuringFetchDiscardsThePreparedSelection() throws Exception {
        boolean[] current={true};int[] requests={0};
        try {
            PlaylistSyncPlayback.resolve(path->{requests[0]++;if(!path.equals("/api/status"))current[0]=false;return path.equals("/api/status")?status():snapshot(false);},()->current[0],"server-A","library-A",envelope(false));
            fail("Changed authority must not return songs");
        } catch(IOException expected){assertTrue(expected.getMessage().contains("Selected server changed"));}
        assertEquals(2,requests[0]);
    }
    @Test public void identityChangeAfterSnapshotAndEmptyListsKeepCurrentPlayback() throws Exception {
        for(boolean empty:new boolean[]{false,true}) {
            int[] calls={0};
            try {
                PlaylistSyncPlayback.resolve(path->{calls[0]++;if(path.equals("/api/status")){JSONObject status=status();if(!empty&&calls[0]==3)status.put("server_id","replacement");return status;}JSONObject data=snapshot(false);if(empty)data.put("tracks",new JSONArray());return data;},()->true,"server-A","library-A",envelope(false));
                fail("Unavailable selection must not replace playback");
            } catch(IOException expected){assertTrue(expected.getMessage().contains(empty?"Current playback was kept":"pairing changed"));}
        }
    }    @Test public void loadingCatalogIsNotMistakenForChangedPairing()throws Exception{
        try{PlaylistSyncPlayback.resolve(path->status().put("catalog_state","starting").put("library_id",JSONObject.NULL),()->true,"server-A","library-A",envelope(false));fail("Loading library must wait");}
        catch(IOException expected){assertTrue(expected.getMessage().contains("loading"));assertFalse(expected.getMessage().contains("pairing changed"));}
    }

}
