package cloud.gitwide.ampverse;

import java.io.IOException;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class PlaylistSyncSavedSearchTest {
    private JSONObject state() throws Exception {
        JSONObject state=PlaylistSyncModel.state("server","library","phone");
        for(int i=0;i<205;i++){
            String path="songs/track-"+i+".mp3",key=PlaylistSyncModel.trackKey(path);
            state.getJSONObject("catalog").put(key,new JSONObject().put("library_id","library")
                .put("track_key",key).put("relative_path",path).put("title","Song "+i).put("artist","Beyoncé"));
        }
        return state;
    }

    @Test public void savedSearchIsBoundedAndDoesNotPublishOrMutateTheCache() throws Exception {
        JSONObject state=state(),before=PlaylistSyncModel.copy(state);
        PlaylistSyncSearch.Result result=PlaylistSyncSearch.saved(state,"BEYONCÉ",new PlaylistSyncSearch.Cancel());
        assertTrue(result.saved);assertEquals(205,result.total);assertEquals(200,result.entries.length());
        assertTrue(PlaylistSyncModel.equal(before,state));assertNull(PlaylistSyncModel.next(state));
        assertEquals(0,PlaylistSyncSearch.saved(state,"missing song",new PlaylistSyncSearch.Cancel()).total);
    }

    @Test public void savedChoiceRetainsExactIdentityAndRefusesRemovedSongs() throws Exception {
        JSONObject state=state();PlaylistSyncSearch.Cancel cancel=new PlaylistSyncSearch.Cancel();
        PlaylistSyncSearch.Result result=PlaylistSyncSearch.saved(state,"Song 204",cancel);
        String key=result.entries.keys().next();
        JSONObject reference=PlaylistSyncSearch.mergeChoice(state,result,key,"server","library",true,cancel);
        assertEquals("songs/track-204.mp3",reference.getString("relative_path"));
        assertEquals(key,reference.getString("track_key"));assertNull(PlaylistSyncModel.next(state));
        state.getJSONObject("catalog").remove(key);String before=state.toString();
        try{PlaylistSyncSearch.mergeChoice(state,result,key,"server","library",true,cancel);fail();}
        catch(IOException expected){assertTrue(expected.getMessage().contains("reopen"));}
        assertEquals(before,state.toString());
    }

    @Test public void savedSearchAndChoiceKeepCancellationAndBindingGuards() throws Exception {
        JSONObject state=state();PlaylistSyncSearch.Cancel cancel=new PlaylistSyncSearch.Cancel();
        PlaylistSyncSearch.Result result=PlaylistSyncSearch.saved(state,"Song 204",cancel);
        String key=result.entries.keys().next();
        try{PlaylistSyncSearch.mergeChoice(state,result,key,"server","library",false,cancel);fail();}catch(IOException expected){}
        cancel.cancel();try{PlaylistSyncSearch.saved(state,"",cancel);fail();}catch(IOException expected){}
        try{PlaylistSyncSearch.mergeChoice(state,result,key,"server","library",true,cancel);fail();}catch(IOException expected){}
        state.getJSONObject("catalog").getJSONObject(key).put("library_id","other");
        try{PlaylistSyncSearch.saved(state,"Song 204",new PlaylistSyncSearch.Cancel());fail();}catch(IOException expected){}
    }

    @Test public void serverSwitchAfterWorkerVerificationCannotApplyTheDraft() throws Exception {
        JSONObject state=state(),draft=new JSONObject().put("tracks",new JSONArray());
        PlaylistSyncSearch.Cancel cancel=new PlaylistSyncSearch.Cancel();
        PlaylistSyncSearch.Result result=PlaylistSyncSearch.saved(state,"Song 204",cancel);
        String key=result.entries.keys().next();
        JSONObject verified=PlaylistSyncSearch.mergeChoice(state,result,key,"server","library",true,cancel);
        try{PlaylistSyncSearch.deliver(false,cancel,()->{draft.getJSONArray("tracks").put(verified);return null;});fail();}catch(IOException expected){}
        assertEquals(0,draft.getJSONArray("tracks").length());
        PlaylistSyncSearch.deliver(true,cancel,()->{draft.getJSONArray("tracks").put(verified);return null;});
        assertEquals(1,draft.getJSONArray("tracks").length());
    }

    @Test public void identicalMetadataKeepsBothExactRecordingChoices() throws Exception {
        JSONObject state=PlaylistSyncModel.state("server","library","phone");
        for(String path:new String[]{"Album/Song.mp3","Remixes/Song.mp3"}){
            String key=PlaylistSyncModel.trackKey(path);
            state.getJSONObject("catalog").put(key,new JSONObject().put("library_id","library")
                .put("track_key",key).put("relative_path",path).put("title","Song").put("artist","Artist"));
        }
        PlaylistSyncSearch.Result result=PlaylistSyncSearch.saved(state,"Song",new PlaylistSyncSearch.Cancel());
        assertEquals(2,result.entries.length());
        for(String path:new String[]{"Album/Song.mp3","Remixes/Song.mp3"}){
            String key=PlaylistSyncModel.trackKey(path);
            assertEquals(path,result.entries.getJSONObject(key).getString("relative_path"));
        }
    }
}
