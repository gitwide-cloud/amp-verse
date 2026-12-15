package cloud.gitwide.ampverse;

import org.junit.Test;
import static org.junit.Assert.*;
import org.json.*;
import java.util.*;

public class PlaylistSyncModelTest {
    private JSONObject conflictedPlaylist()throws Exception {
        JSONObject state=state(),original=normal("Original",1);
        PlaylistSyncModel.pull(state,snapshot(original).put("playlist_visibility",true));
        JSONObject mine=PlaylistSyncModel.copy(original.getJSONObject("document")).put("name","Phone edit");
        PlaylistSyncModel.save(state,original,mine);
        PlaylistSyncModel.reply(state,PlaylistSyncModel.next(state),409,new JSONObject());
        JSONObject theirs=normal("Other edit",2);
        theirs.getJSONObject("document").put("companion_available",false);
        PlaylistSyncModel.pull(state,snapshot(theirs).put("playlist_visibility",true));
        return state;
    }
    private static JSONObject conflictEntry(JSONObject state)throws Exception {
        return state.getJSONObject("documents").getJSONObject("normal_stable");
    }
    @Test public void choosingMineAppliesThePhoneEditAndKeepsUnrelatedChanges()throws Exception {
        JSONObject state=conflictedPlaylist();
        PlaylistSyncModel.resolveReviewedConflict(state,"normal_stable",
            PlaylistSyncModel.copy(conflictEntry(state)),"mine");
        JSONObject operation=PlaylistSyncModel.next(state);
        assertEquals(2,operation.getJSONObject("base_revision").getInt("revision"));
        JSONObject document=operation.getJSONObject("document");
        assertEquals("Phone edit",document.getString("name"));
        assertFalse(document.getBoolean("companion_available"));
    }
    @Test public void choosingTheirsLeavesTheLatestPlaylistAndNoQueuedEdit()throws Exception {
        JSONObject state=conflictedPlaylist();
        PlaylistSyncModel.resolveReviewedConflict(state,"normal_stable",
            PlaylistSyncModel.copy(conflictEntry(state)),"theirs");
        assertEquals("Other edit",PlaylistSyncModel.visible(conflictEntry(state)).getJSONObject("document").getString("name"));
        assertNull(PlaylistSyncModel.next(state));
    }
    @Test public void keepingBothQueuesAnIndependentPrivateCopyWithAllTrackPositions()throws Exception {
        JSONObject state=conflictedPlaylist();
        PlaylistSyncModel.resolveReviewedConflict(state,"normal_stable",
            PlaylistSyncModel.copy(conflictEntry(state)),"both");
        assertEquals("Other edit",PlaylistSyncModel.visible(conflictEntry(state)).getJSONObject("document").getString("name"));
        JSONObject copy=PlaylistSyncModel.next(state),document=copy.getJSONObject("document");
        assertEquals("create",copy.getString("action"));
        assertNotEquals("normal_stable",copy.getString("document_id"));
        assertEquals("private",copy.getString("creation_visibility"));
        assertEquals("Phone edit (my copy)",document.getString("name"));
        JSONArray tracks=document.getJSONArray("tracks");
        assertEquals(3,tracks.length());
        assertEquals(tracks.getJSONObject(0).getString("track_key"),tracks.getJSONObject(2).getString("track_key"));
    }
    @Test public void reviewingAStaleVersionDoesNotDiscardThePhoneEdit()throws Exception {
        JSONObject state=conflictedPlaylist(),reviewed=PlaylistSyncModel.copy(conflictEntry(state));
        PlaylistSyncModel.pull(state,snapshot(normal("A newer edit",3)).put("playlist_visibility",true));
        assertThrows(JSONException.class,()->PlaylistSyncModel.resolveReviewedConflict(state,"normal_stable",reviewed,"both"));
        assertEquals(1,state.getJSONObject("documents").length());
        assertEquals("Phone edit",conflictEntry(state).getJSONObject("desired").getJSONObject("document").getString("name"));
    }
    @Test public void independentSongAppendsMergeWithoutStoppingForReview()throws Exception {
        JSONObject state=state(),original=normal("Original",1);
        PlaylistSyncModel.pull(state,snapshot(original));
        JSONObject mine=PlaylistSyncModel.copy(original.getJSONObject("document"));
        mine.getJSONArray("tracks").put(ref("phone"));
        PlaylistSyncModel.save(state,original,mine);
        JSONObject theirs=normal("Original",2);
        theirs.getJSONObject("document").getJSONArray("tracks").put(ref("computer"));
        PlaylistSyncModel.pull(state,snapshot(theirs));
        assertFalse(conflictEntry(state).has("blocked"));
        JSONObject operation=PlaylistSyncModel.next(state);
        assertEquals(2,operation.getJSONObject("base_revision").getInt("revision"));
        JSONArray merged=operation.getJSONObject("document").getJSONArray("tracks");
        assertEquals(5,merged.length());
        assertEquals(ref("computer").getString("track_key"),merged.getJSONObject(3).getString("track_key"));
        assertEquals(ref("phone").getString("track_key"),merged.getJSONObject(4).getString("track_key"));
    }
    @Test public void unlistedCardsContainNamesWithoutEnteringThePlayableCollection()throws Exception {
        JSONObject state=state(),remote=normal("Shared",1).put("owner_device","laptop");
        JSONObject locked=new JSONObject().put("locked",true).put("document_id","normal_unlisted")
            .put("name","Unlisted mix").put("owner_device","laptop").put("owner_name","Laptop")
            .put("document",new JSONObject().put("tracks",new JSONArray().put("hidden.wav")));
        PlaylistSyncModel.pull(state,snapshot(remote).put("locked_playlists",new JSONArray().put(locked)));
        assertFalse(state.getJSONObject("documents").has("normal_unlisted"));
        JSONObject card=state.getJSONArray("locked_playlists").getJSONObject(0);
        assertEquals("Unlisted mix",card.getString("name"));
        assertEquals("Laptop",card.getString("owner_name"));
        assertFalse(card.has("document"));
    }

    @Test public void visibilityChangeHidesCachedForeignPlaylistAndRestoresItWhenVisible()throws Exception {
        JSONObject state=state(),remote=normal("Shared",1).put("owner_device","laptop");
        JSONObject listed=snapshot(remote).put("playlist_visibility",true);
        PlaylistSyncModel.pull(state,listed);
        JSONObject hidden=PlaylistSyncModel.copy(listed).put("documents",new JSONArray());
        PlaylistSyncModel.pull(state,hidden);
        JSONObject entry=state.getJSONObject("documents").getJSONObject(remote.getString("document_id"));
        assertTrue(entry.getBoolean("hidden_by_server"));
        assertTrue(entry.has("baseline"));
        assertEquals(0,PlaylistSyncModel.removed(state).length());
        PlaylistSyncModel.pull(state,listed);
        assertFalse(entry.optBoolean("hidden_by_server"));
    }

    @Test public void backupRequiresAcknowledgedVisibility()throws Exception {
        JSONObject state=state().put("playlist_visibility",true);
        JSONObject playlist=normal("Private",0).put("document_id","normal_private")
            .put("revision",JSONObject.NULL).put("new_document",true).put("creation_visibility","private");
        PlaylistSyncModel.save(state,playlist,playlist.getJSONObject("document"));
        JSONObject operation=PlaylistSyncModel.next(state),receipt=ack(operation,1);
        assertThrows(JSONException.class,()->PlaylistSyncModel.reply(state,operation,200,receipt));
        assertTrue(PlaylistSyncModel.equal(operation,PlaylistSyncModel.next(state)));
        receipt.getJSONObject("canonical").put("visibility","private");
        PlaylistSyncModel.reply(state,operation,200,receipt);
        assertNull(PlaylistSyncModel.next(state));
    }

    @Test public void publishedAvoidExplicitSchemaFivePullsAndFutureSchemaIsStillRejected()throws Exception{
        JSONObject remote=normal("Content policy",1).put("kind","smart").put("document_id","smart_policy").put("document_version",5);remote.getJSONObject("document").put("id","policy");ContentPolicy.apply(remote.getJSONObject("document"),ContentPolicy.AVOID_EXPLICIT);
        JSONObject current=state();PlaylistSyncModel.pull(current,snapshot(remote).put("smart_document_version",5).put("max_smart_document_version",5));
        assertEquals(5,current.getInt("smart_document_version"));assertEquals(5,current.getJSONObject("documents").getJSONObject("smart_policy").getJSONObject("current").getInt("document_version"));
        assertFalse(PhoneSmartRules.allowsContent(new JSONObject().put("content_advisory","Explicit"),PlaylistSyncModel.visible(current.getJSONObject("documents").getJSONObject("smart_policy")).getJSONObject("document")));
        assertThrows(JSONException.class,()->PlaylistSyncModel.pull(state(),snapshot(remote).put("smart_document_version",6)));
        assertThrows(JSONException.class,()->PlaylistSyncModel.pull(state(),snapshot(PlaylistSyncModel.copy(remote).put("document_version",6))));
    }
    @Test public void avoidExplicitWaitsForServerSupportAndCannotBeAcknowledgedAsOlderSchema()throws Exception {
        JSONObject state=state(),remote=normal("Music",1).put("kind","smart").put("document_id","smart_policy").put("document_version",3);
        remote.getJSONObject("document").put("id","policy");
        PlaylistSyncModel.pull(state,snapshot(remote).put("max_smart_document_version",4));
        JSONObject draft=PlaylistSyncModel.copy(remote.getJSONObject("document"));ContentPolicy.apply(draft,1);
        PlaylistSyncModel.save(state,remote,draft);assertNull(PlaylistSyncModel.next(state));
        assertEquals("server_update_required",state.getJSONObject("documents").getJSONObject("smart_policy").getJSONObject("blocked").getString("status"));
        PlaylistSyncModel.pull(state,snapshot(remote).put("max_smart_document_version",5));
        JSONObject operation=PlaylistSyncModel.next(state);assertNotNull(operation);assertEquals(5,operation.getInt("document_version"));
        JSONObject receipt=ack(operation,2);receipt.getJSONObject("canonical").put("document_version",4);
        assertThrows(JSONException.class,()->PlaylistSyncModel.reply(state,operation,200,receipt));
        assertTrue(PlaylistSyncModel.equal(operation,PlaylistSyncModel.next(state)));
    }
    @Test public void legacySmartRenameKeepsItsKnownContainerVersion() throws Exception {
        JSONObject s=state(),remote=normal("Old",1).put("kind","smart").put("document_id","smart_legacy");
        PlaylistSyncModel.pull(s,snapshot(remote));
        PlaylistSyncModel.save(s,remote,PlaylistSyncModel.copy(remote.getJSONObject("document")).put("name","Renamed"));
        JSONObject op=PlaylistSyncModel.next(s);assertEquals(1,op.getInt("document_version"));
        PlaylistSyncModel.reply(s,op,200,ack(op,2));assertNull(PlaylistSyncModel.next(s));
    }
    @Test public void downgradedSmartAcknowledgmentCannotDiscardThePendingDraft() throws Exception {
        JSONObject s=state(),remote=normal("Smart",1).put("kind","smart").put("document_id","smart_clean").put("document_version",3);
        remote.getJSONObject("document").put("filters",new JSONArray().put(new JSONObject().put("type","Flag").put("field","Clean").put("value",true)));
        PlaylistSyncModel.pull(s,snapshot(remote));
        PlaylistSyncModel.save(s,remote,PlaylistSyncModel.copy(remote.getJSONObject("document")).put("name","Renamed"));
        JSONObject op=PlaylistSyncModel.next(s),receipt=ack(op,2);receipt.getJSONObject("canonical").put("document_version",2);
        try{PlaylistSyncModel.reply(s,op,200,receipt);fail("A lower schema cannot acknowledge the operation");}catch(JSONException expected){}
        assertTrue(PlaylistSyncModel.equal(op,PlaylistSyncModel.next(s)));
    }
    @Test public void removingCategoryRuleReleasesTheDraftOnTheExistingServer() throws Exception {
        JSONObject s=state(),remote=normal("Smart",1).put("document_id","smart_cat").put("kind","smart").put("document_version",3);
        remote.getJSONObject("document").put("id","cat");
        PlaylistSyncModel.pull(s,snapshot(remote).put("max_smart_document_version",3));
        JSONObject entry=s.getJSONObject("documents").getJSONObject("smart_cat"),view=PlaylistSyncModel.visible(entry);
        JSONObject draft=PlaylistSyncModel.copy(view.getJSONObject("document"));
        draft.put("filters",new JSONArray().put(new JSONObject().put("type","Flag").put("field","Clip").put("value",true)));
        PlaylistSyncModel.save(s,view,draft);assertNull(PlaylistSyncModel.next(s));
        assertEquals("server_update_required",entry.getJSONObject("blocked").getString("status"));
        JSONObject reopened=PlaylistSyncModel.visible(entry),edited=PlaylistSyncModel.copy(reopened.getJSONObject("document"));
        edited.put("filters",new JSONArray());PlaylistSyncModel.save(s,reopened,edited);
        assertFalse(entry.has("blocked"));
        JSONObject op=PlaylistSyncModel.next(s);assertEquals(3,op.getInt("document_version"));
        JSONObject receipt=ack(op,2);receipt.getJSONObject("canonical").put("document_version",3);
        PlaylistSyncModel.reply(s,op,200,receipt);assertNull(PlaylistSyncModel.next(s));
    }
    @Test public void categoryDraftWaitsForCompatibleServerWithoutLosingRules() throws Exception {
        JSONObject s=state(),remote=normal("Smart",1).put("document_id","smart_cat").put("kind","smart").put("document_version",2);
        remote.getJSONObject("document").put("id","cat");
        PlaylistSyncModel.pull(s,snapshot(remote).put("max_smart_document_version",3));
        JSONObject entry=s.getJSONObject("documents").getJSONObject("smart_cat"),view=PlaylistSyncModel.visible(entry);
        JSONObject draft=PlaylistSyncModel.copy(view.getJSONObject("document"));
        draft.put("filters",new JSONArray().put(new JSONObject().put("type","Flag").put("field","Clip").put("value",true)));
        PlaylistSyncModel.save(s,view,draft);
        assertNull(PlaylistSyncModel.next(s));
        assertEquals("server_update_required",entry.getJSONObject("blocked").getString("status"));
        assertFalse(entry.has("pending"));
        assertEquals(4,entry.getJSONObject("desired").getInt("document_version"));
        PlaylistSyncModel.pull(s,snapshot(remote).put("max_smart_document_version",4));
        JSONObject op=PlaylistSyncModel.next(s);
        assertEquals(4,op.getInt("document_version"));
        assertTrue(PlaylistSyncModel.equal(draft,op.getJSONObject("document")));
        JSONObject receipt=ack(op,2);receipt.getJSONObject("canonical").put("document_version",4);
        PlaylistSyncModel.reply(s,op,200,receipt);
        assertNull(PlaylistSyncModel.next(s));
    }

    @Test public void cleanRuleSurvivesOpaqueSmartRenameAndVersionThreeAck()throws Exception{
        JSONObject s=state(),remote=normal("Clean set",1).put("document_id","smart_clean").put("kind","smart").put("document_version",3);
        JSONArray filters=new JSONArray().put(new JSONObject().put("type","Flag").put("field","Clean").put("value",true));
        remote.getJSONObject("document").put("id","clean").put("filters",filters);
        PlaylistSyncModel.pull(s,snapshot(remote));
        JSONObject view=PlaylistSyncModel.visible(s.getJSONObject("documents").getJSONObject("smart_clean"));
        PlaylistSyncModel.save(s,view,PlaylistSyncModel.copy(view.getJSONObject("document")).put("name","Renamed"));
        JSONObject op=PlaylistSyncModel.next(s);assertEquals(3,op.getInt("document_version"));
        assertTrue(PlaylistSyncModel.equal(filters,op.getJSONObject("document").getJSONArray("filters")));
        JSONObject receipt=ack(op,2);receipt.getJSONObject("canonical").put("document_version",3);
        PlaylistSyncModel.reply(s,op,200,receipt);assertNull(PlaylistSyncModel.next(s));
        JSONObject durable=new JSONObject(s.toString());
        assertTrue(PlaylistSyncModel.equal(filters,PlaylistSyncModel.visible(durable.getJSONObject("documents").getJSONObject("smart_clean")).getJSONObject("document").getJSONArray("filters")));
    }

    JSONObject state()throws Exception{return PlaylistSyncModel.state("server","library","phone");}
    JSONObject normal(String name,int revision)throws Exception{return new JSONObject().put("document_id","normal_stable").put("kind","normal").put("document_version",1).put("revision",new JSONObject().put("revision",revision)).put("document",new JSONObject().put("version",1).put("name",name).put("companion_available",true).put("future",new JSONObject().put("keep",true)).put("tracks",new JSONArray().put(ref("a")).put(ref("missing")).put(ref("a"))));}
    JSONObject ref(String key)throws Exception{return new JSONObject().put("track_key",PlaylistSyncModel.trackKey(key+".mp3")).put("library_id","library").put("relative_path",key+".mp3");}
    JSONObject snapshot(JSONObject doc)throws Exception{return new JSONObject().put("protocol",1).put("server_id","server").put("library_id","library").put("max_smart_document_version",4).put("smart_revision",new JSONObject().put("revision",1)).put("documents",new JSONArray().put(doc));}
    JSONObject ack(JSONObject op,int revision)throws Exception{return new JSONObject().put("server_id","server").put("library_id","library").put("operation_id",op.getString("operation_id")).put("status","applied").put("canonical",new JSONObject().put("document_id",op.getString("document_id")).put("kind",op.getString("kind")).put("document_version",op.getInt("document_version")).put("revision",new JSONObject().put("revision",revision).put("library_id","library")).put("document",PlaylistSyncModel.copy(op.getJSONObject("document"))));}
    @Test public void pullPreservesDuplicatesAndUnresolvedMappingWithoutTouchingMedia()throws Exception{
        JSONObject s=state(),remote=normal("Server",1);PlaylistSyncModel.pull(s,snapshot(remote));JSONObject view=PlaylistSyncModel.visible(s.getJSONObject("documents").getJSONObject("normal_stable"));
        assertEquals(3,PlaylistSyncModel.orderedReferences(view).length());JSONObject mappings=new JSONObject().put(PlaylistSyncModel.trackKey("a.mp3"),"local-content-id");assertEquals(Arrays.asList("local-content-id","local-content-id"),PlaylistSyncModel.mappedNormal(view,mappings));assertEquals(3,remote.getJSONObject("document").getJSONArray("tracks").length());assertEquals(-14,LoudnessTarget.config(s.getJSONObject("playback")),0);assertFalse(s.has("playing"));assertFalse(s.has("preparation"));
    }
    @Test public void openDraftKeepsCapturedBaselineAndPollingDoesNotOverwriteSavedDesired()throws Exception{
        JSONObject s=state();PlaylistSyncModel.pull(s,snapshot(normal("Old",1)));JSONObject draft=PlaylistSyncModel.visible(s.getJSONObject("documents").getJSONObject("normal_stable"));
        PlaylistSyncModel.pull(s,snapshot(normal("Desktop new",2)));assertEquals("Old",draft.getJSONObject("document").getString("name"));
        JSONObject desired=PlaylistSyncModel.copy(draft.getJSONObject("document")).put("name","Phone edit");PlaylistSyncModel.save(s,draft,desired);PlaylistSyncModel.pull(s,snapshot(normal("Desktop later",3)));
        JSONObject op=PlaylistSyncModel.next(s);assertEquals(1,op.getJSONObject("base_revision").getInt("revision"));assertEquals("Phone edit",op.getJSONObject("document").getString("name"));assertEquals("Desktop later",s.getJSONObject("documents").getJSONObject("normal_stable").getJSONObject("current").getJSONObject("document").getString("name"));
    }
    @Test public void offlineRestartRetriesExactOperationAndAckCannotEraseNewerSavedEdit()throws Exception{
        JSONObject s=state();JSONObject original=normal("Old",1);PlaylistSyncModel.pull(s,snapshot(original));PlaylistSyncModel.save(s,original,PlaylistSyncModel.copy(original.getJSONObject("document")).put("name","First"));
        JSONObject op=PlaylistSyncModel.next(s);s=new JSONObject(s.toString());assertTrue(PlaylistSyncModel.equal(op,PlaylistSyncModel.next(s)));
        JSONObject openedLater=PlaylistSyncModel.visible(s.getJSONObject("documents").getJSONObject("normal_stable"));PlaylistSyncModel.save(s,openedLater,PlaylistSyncModel.copy(openedLater.getJSONObject("document")).put("name","Newer"));PlaylistSyncModel.reply(s,op,200,ack(op,2));
        JSONObject next=PlaylistSyncModel.next(s);assertNotEquals(op.getString("operation_id"),next.getString("operation_id"));assertEquals(2,next.getJSONObject("base_revision").getInt("revision"));assertEquals("Newer",next.getJSONObject("document").getString("name"));assertTrue(next.getJSONObject("document").getJSONObject("future").getBoolean("keep"));assertTrue(next.getJSONObject("document").getBoolean("companion_available"));
    }
    @Test public void uncertainConflictNeverAutomaticallyReissuesPublication()throws Exception{
        JSONObject s=state(),original=normal("Old",1);PlaylistSyncModel.pull(s,snapshot(original));PlaylistSyncModel.save(s,original,PlaylistSyncModel.copy(original.getJSONObject("document")).put("name","Phone"));JSONObject op=PlaylistSyncModel.next(s);
        PlaylistSyncModel.reply(s,op,409,new JSONObject().put("status","uncertain"));s=new JSONObject(s.toString());assertNull(PlaylistSyncModel.next(s));assertEquals("Phone",PlaylistSyncModel.visible(s.getJSONObject("documents").getJSONObject("normal_stable")).getJSONObject("document").getString("name"));
        JSONObject desktop=normal("Old",3);desktop.getJSONObject("document").getJSONObject("future").put("desktop_extension",7);PlaylistSyncModel.pull(s,snapshot(desktop));PlaylistSyncModel.reviewKeepDraft(s,"normal_stable",s.getJSONObject("documents").getJSONObject("normal_stable").getJSONObject("current"));JSONObject reviewed=PlaylistSyncModel.next(s);assertEquals(3,reviewed.getJSONObject("base_revision").getInt("revision"));assertNotEquals(op.getString("operation_id"),reviewed.getString("operation_id"));
    }
    @Test public void otherAuthorityAndWrongAckCannotReplaceBaselines()throws Exception{
        JSONObject s=state(),original=normal("Old",1);PlaylistSyncModel.pull(s,snapshot(original));JSONObject before=PlaylistSyncModel.copy(s);try{PlaylistSyncModel.pull(s,snapshot(normal("Other",2)).put("library_id","different"));fail();}catch(JSONException expected){}assertTrue(PlaylistSyncModel.equal(before,s));
        PlaylistSyncModel.save(s,original,PlaylistSyncModel.copy(original.getJSONObject("document")).put("name","Phone"));JSONObject op=PlaylistSyncModel.next(s);try{PlaylistSyncModel.reply(s,op,200,ack(op,2).put("operation_id","other"));fail();}catch(JSONException expected){}assertNotNull(PlaylistSyncModel.next(s));
    }
    @Test public void absentRemoteDocumentIsNotADeletionAndMappingsStayDeviceLocal()throws Exception{
        JSONObject s=state();s.getJSONObject("mappings").put(PlaylistSyncModel.trackKey("a.mp3"),"content-local");PlaylistSyncModel.pull(s,snapshot(normal("Old",1)));PlaylistSyncModel.pull(s,snapshot(normal("Old",1)).put("documents",new JSONArray()));
        assertTrue(s.getJSONObject("documents").has("normal_stable"));JSONObject original=normal("Old",1);PlaylistSyncModel.save(s,original,PlaylistSyncModel.copy(original.getJSONObject("document")).put("name","Changed"));JSONObject op=PlaylistSyncModel.next(s);assertFalse(op.has("mappings"));assertFalse(op.toString().contains("content-local"));
    }

    @Test public void phoneDeleteReachesTheServerAndServerDeletesRemoveUntouchedCopies()throws Exception{
        JSONObject s=state(),original=normal("Old",1);PlaylistSyncModel.pull(s,snapshot(original));
        PlaylistSyncModel.requestDelete(s,"normal_stable");JSONObject op=PlaylistSyncModel.next(s);
        assertEquals("delete",op.getString("action"));assertTrue(op.isNull("document"));assertEquals(1,op.getJSONObject("base_revision").getInt("revision"));
        JSONObject receipt=new JSONObject().put("server_id","server").put("library_id","library").put("operation_id",op.getString("operation_id")).put("status","applied").put("canonical",new JSONObject().put("document_id","normal_stable").put("kind","normal").put("deleted",true).put("revision",new JSONObject().put("revision",2)));
        PlaylistSyncModel.reply(s,op,200,receipt);assertFalse(s.getJSONObject("documents").has("normal_stable"));assertEquals("normal_stable",s.getJSONArray("removed_documents").getString(0));assertNull(PlaylistSyncModel.next(s));
        JSONObject gone=new JSONObject().put("document_id","normal_stable");
        JSONObject t=state();PlaylistSyncModel.pull(t,snapshot(normal("Old",1)));PlaylistSyncModel.pull(t,snapshot(normal("Old",1)).put("documents",new JSONArray()).put("deleted",new JSONArray().put(gone)));assertFalse(t.getJSONObject("documents").has("normal_stable"));
        JSONObject u=state();PlaylistSyncModel.pull(u,snapshot(original));PlaylistSyncModel.save(u,original,PlaylistSyncModel.copy(original.getJSONObject("document")).put("name","Phone"));
        PlaylistSyncModel.pull(u,snapshot(original).put("documents",new JSONArray()).put("deleted",new JSONArray().put(gone)));JSONObject kept=u.getJSONObject("documents").getJSONObject("normal_stable");
        assertEquals("deleted_on_server",kept.getJSONObject("blocked").getString("status"));assertEquals("Phone",PlaylistSyncModel.visible(kept).getJSONObject("document").getString("name"));
    }
    @Test public void playlistsOwnedByAnotherDeviceStayAsTheyAre()throws Exception{
        JSONObject s=state(),original=normal("Old",1);PlaylistSyncModel.pull(s,snapshot(original));PlaylistSyncModel.requestDelete(s,"normal_stable");JSONObject op=PlaylistSyncModel.next(s);
        PlaylistSyncModel.reply(s,op,403,new JSONObject().put("code","playlist_not_yours").put("error","Only the device that made this playlist can change it."));
        JSONObject entry=s.getJSONObject("documents").getJSONObject("normal_stable");assertFalse(entry.has("pending"));assertFalse(entry.has("delete"));assertEquals("Old",PlaylistSyncModel.visible(entry).getJSONObject("document").getString("name"));assertNull(PlaylistSyncModel.next(s));
    }
    @Test public void sameFieldConflictCannotBeBlindlyRebased()throws Exception{
        JSONObject s=state(),original=normal("Old",1);PlaylistSyncModel.pull(s,snapshot(original));PlaylistSyncModel.save(s,original,PlaylistSyncModel.copy(original.getJSONObject("document")).put("name","Phone"));JSONObject op=PlaylistSyncModel.next(s);PlaylistSyncModel.reply(s,op,409,new JSONObject().put("status","uncertain"));PlaylistSyncModel.pull(s,snapshot(normal("Desktop",2)));
        try{PlaylistSyncModel.reviewKeepDraft(s,"normal_stable",s.getJSONObject("documents").getJSONObject("normal_stable").getJSONObject("current"));fail();}catch(JSONException expected){}
        assertNull(PlaylistSyncModel.next(s));assertEquals("Phone",PlaylistSyncModel.visible(s.getJSONObject("documents").getJSONObject("normal_stable")).getJSONObject("document").getString("name"));
    }
    @Test public void numericAckAndFullSmartRuleExtensionsRoundtrip()throws Exception{
        JSONObject s=state();JSONObject original=normal("Smart",1).put("document_id","smart_saved").put("kind","smart");JSONObject rules=original.getJSONObject("document");rules.remove("tracks");rules.put("id","saved").put("style","steady").put("target_energy",1.0).put("filters",new JSONArray().put(new JSONObject().put("type","Flag").put("field","Analyzed").put("value",true)));
        PlaylistSyncModel.pull(s,snapshot(original));PlaylistSyncModel.save(s,original,PlaylistSyncModel.copy(rules).put("name","Phone smart"));JSONObject op=PlaylistSyncModel.next(s),result=ack(op,2);result.getJSONObject("canonical").getJSONObject("document").put("target_energy",1.0);
        PlaylistSyncModel.reply(s,op,200,result);assertNull(PlaylistSyncModel.next(s));JSONObject saved=PlaylistSyncModel.visible(s.getJSONObject("documents").getJSONObject("smart_saved")).getJSONObject("document");assertEquals(1,saved.getJSONArray("filters").length());assertTrue(saved.getJSONObject("future").getBoolean("keep"));
    }

    @Test public void newerSavedDraftPatchesOwnAckWithoutRevertingOtherOwnFields()throws Exception{
        JSONObject s=state(),original=normal("Old",1);PlaylistSyncModel.pull(s,snapshot(original));JSONObject first=PlaylistSyncModel.copy(original.getJSONObject("document"));first.put("tracks",new JSONArray().put(ref("missing")));PlaylistSyncModel.save(s,original,first);JSONObject operation=PlaylistSyncModel.next(s);
        PlaylistSyncModel.save(s,original,PlaylistSyncModel.copy(original.getJSONObject("document")).put("name","Later name"));PlaylistSyncModel.reply(s,operation,200,ack(operation,2));JSONObject next=PlaylistSyncModel.next(s);
        assertEquals("Later name",next.getJSONObject("document").getString("name"));assertEquals(1,next.getJSONObject("document").getJSONArray("tracks").length());assertEquals(PlaylistSyncModel.trackKey("missing.mp3"),next.getJSONObject("document").getJSONArray("tracks").getJSONObject(0).getString("track_key"));
    }
    @Test public void ownSmartAckAdvancesOnlyMatchingQueuedContainerBaselines()throws Exception{
        JSONObject s=state(),a=normal("A",1).put("kind","smart").put("document_id","smart_a"),b=normal("B",1).put("kind","smart").put("document_id","smart_b");JSONObject snap=snapshot(a).put("documents",new JSONArray().put(a).put(b));PlaylistSyncModel.pull(s,snap);
        PlaylistSyncModel.save(s,a,PlaylistSyncModel.copy(a.getJSONObject("document")).put("name","A phone"));PlaylistSyncModel.save(s,b,PlaylistSyncModel.copy(b.getJSONObject("document")).put("name","B phone"));JSONObject first=PlaylistSyncModel.next(s);PlaylistSyncModel.reply(s,first,200,ack(first,2));JSONObject second=PlaylistSyncModel.next(s);assertEquals("smart_b",second.getString("document_id"));assertEquals(2,second.getJSONObject("base_revision").getInt("revision"));
    }


    @Test public void staleConflictReviewCannotAuthorizeAChangedServerVersion()throws Exception {
        JSONObject s=state(),original=normal("Old",1);PlaylistSyncModel.pull(s,snapshot(original));PlaylistSyncModel.save(s,original,PlaylistSyncModel.copy(original.getJSONObject("document")).put("name","Phone"));JSONObject op=PlaylistSyncModel.next(s);PlaylistSyncModel.reply(s,op,409,new JSONObject().put("status","uncertain"));JSONObject reviewed=PlaylistSyncModel.copy(s.getJSONObject("documents").getJSONObject("normal_stable").getJSONObject("current"));PlaylistSyncModel.pull(s,snapshot(normal("New desktop",2)));
        try{PlaylistSyncModel.reviewKeepDraft(s,"normal_stable",reviewed);fail();}catch(JSONException expected){}assertNull(PlaylistSyncModel.next(s));assertTrue(s.getJSONObject("documents").getJSONObject("normal_stable").has("desired"));
    }

    @Test public void unchangedSaveDoesNotLosePendingEditsOrChurnRevisions()throws Exception {
        JSONObject s=state(),original=normal("Old",1);PlaylistSyncModel.pull(s,snapshot(original));PlaylistSyncModel.save(s,original,original.getJSONObject("document"));assertNull(PlaylistSyncModel.next(s));
        PlaylistSyncModel.save(s,original,PlaylistSyncModel.copy(original.getJSONObject("document")).put("name","First"));JSONObject pending=PlaylistSyncModel.next(s);JSONObject opened=PlaylistSyncModel.visible(s.getJSONObject("documents").getJSONObject("normal_stable"));PlaylistSyncModel.save(s,opened,opened.getJSONObject("document"));assertTrue(PlaylistSyncModel.equal(pending,PlaylistSyncModel.next(s)));
    }
    @Test public void overlappingLocalEditorsRetainBothRatherThanBlindlyOverwrite()throws Exception {
        JSONObject s=state(),original=normal("Old",1);PlaylistSyncModel.pull(s,snapshot(original));PlaylistSyncModel.save(s,original,PlaylistSyncModel.copy(original.getJSONObject("document")).put("name","First"));JSONObject pending=PlaylistSyncModel.next(s);PlaylistSyncModel.save(s,original,PlaylistSyncModel.copy(original.getJSONObject("document")).put("name","Second"));PlaylistSyncModel.reply(s,pending,200,ack(pending,2));assertNull(PlaylistSyncModel.next(s));JSONObject entry=s.getJSONObject("documents").getJSONObject("normal_stable");assertEquals("First",entry.getJSONObject("other_local_draft").getJSONObject("document").getString("name"));assertEquals("Second",entry.getJSONObject("desired").getJSONObject("document").getString("name"));
    }

    @Test public void invalidSavedNameCannotPoisonTheDurableOutbox()throws Exception {
        JSONObject s=state(),original=normal("Old",1);PlaylistSyncModel.pull(s,snapshot(original));JSONObject before=PlaylistSyncModel.copy(s);try{PlaylistSyncModel.save(s,original,PlaylistSyncModel.copy(original.getJSONObject("document")).put("name","é".repeat(150)));fail();}catch(JSONException expected){}assertTrue(PlaylistSyncModel.equal(before,s));assertNull(PlaylistSyncModel.next(s));
    }

    @Test public void reviewedSmartMergePreservesNewServerFieldsAndSchemaVersion()throws Exception {
        JSONObject s=state(),original=normal("Old",1).put("document_id","smart_saved").put("kind","smart");PlaylistSyncModel.pull(s,snapshot(original));PlaylistSyncModel.save(s,original,PlaylistSyncModel.copy(original.getJSONObject("document")).put("name","Phone"));JSONObject op=PlaylistSyncModel.next(s);PlaylistSyncModel.reply(s,op,409,new JSONObject().put("status","uncertain"));
        JSONObject remote=PlaylistSyncModel.copy(original).put("revision",new JSONObject().put("revision",2)).put("document_version",2);remote.getJSONObject("document").put("new_server_rule",new JSONObject().put("preserve",true));PlaylistSyncModel.pull(s,snapshot(remote));PlaylistSyncModel.reviewKeepDraft(s,"smart_saved",remote);JSONObject reviewed=PlaylistSyncModel.next(s);assertEquals(2,reviewed.getInt("document_version"));assertTrue(reviewed.getJSONObject("document").getJSONObject("new_server_rule").getBoolean("preserve"));assertEquals("Phone",reviewed.getJSONObject("document").getString("name"));
    }

    @Test public void oversizedWireEditDoesNotBecomeAnUnsendablePendingOperation()throws Exception {
        JSONObject s=state(),original=normal("Old",1);PlaylistSyncModel.pull(s,snapshot(original));JSONObject before=PlaylistSyncModel.copy(s);JSONObject large=PlaylistSyncModel.copy(original.getJSONObject("document")).put("large_compatible_field","x".repeat(1024*1024));try{PlaylistSyncModel.save(s,original,large);fail();}catch(JSONException expected){}assertTrue(PlaylistSyncModel.equal(before,s));assertNull(PlaylistSyncModel.next(s));
    }

    @Test public void malformedCanonicalAckDoesNotClearTheDurableOperation()throws Exception {
        for(String invalid:new String[]{"kind","version","version_type","revision","revision_type","library"}){
            JSONObject s=state(),original=normal("Old",1);PlaylistSyncModel.pull(s,snapshot(original));PlaylistSyncModel.save(s,original,PlaylistSyncModel.copy(original.getJSONObject("document")).put("name","Phone"));JSONObject op=PlaylistSyncModel.next(s),reply=ack(op,2),canonical=reply.getJSONObject("canonical");
            if(invalid.equals("kind"))canonical.put("kind","smart");
            if(invalid.equals("version"))canonical.put("document_version",0);
            if(invalid.equals("version_type"))canonical.put("document_version","1");
            if(invalid.equals("revision"))canonical.put("revision","not an object");
            if(invalid.equals("revision_type"))canonical.getJSONObject("revision").put("revision","2");
            if(invalid.equals("library"))canonical.getJSONObject("revision").put("library_id","other");
            try{PlaylistSyncModel.reply(s,op,200,reply);fail(invalid);}catch(JSONException expected){}
            assertTrue(PlaylistSyncModel.equal(op,PlaylistSyncModel.next(s)));
        }
    }
    @Test public void newNormalAndSmartDocumentsUseExplicitCreateAndContainerBaseline()throws Exception {
        JSONObject s=state();JSONObject normal=normal("New",0).put("document_id","normal_new").put("revision",JSONObject.NULL).put("new_document",true);PlaylistSyncModel.save(s,normal,normal.getJSONObject("document"));JSONObject create=PlaylistSyncModel.next(s);assertEquals("create",create.getString("action"));assertTrue(create.isNull("base_revision"));
        JSONObject smartState=state(),smart=normal("Smart",4).put("document_id","smart_new").put("kind","smart").put("document_version",2).put("new_document",true);PlaylistSyncModel.save(smartState,smart,smart.getJSONObject("document"));JSONObject smartCreate=PlaylistSyncModel.next(smartState);assertEquals("create",smartCreate.getString("action"));assertEquals(4,smartCreate.getJSONObject("base_revision").getInt("revision"));assertEquals(2,smartCreate.getInt("document_version"));
    }
    @Test public void libraryTargetSurvivesSyncStateRestartWithoutChangingPlaylistReferences()throws Exception {
        JSONObject state=state(),doc=normal("Music",1),snapshot=snapshot(doc).put("playback",new JSONObject().put("version",1).put("target_lufs",-16));
        String original=doc.toString();PlaylistSyncModel.pull(state,snapshot);
        JSONObject restarted=new JSONObject(state.toString());assertEquals(-16,LoudnessTarget.envelope(restarted),0);
        assertEquals(original,restarted.getJSONObject("documents").getJSONObject("normal_stable").getJSONObject("baseline").toString());
        String before=state.toString();snapshot.put("playback",new JSONObject().put("version",1).put("target_lufs",-2));
        assertThrows(JSONException.class,()->PlaylistSyncModel.pull(state,snapshot));assertEquals(before,state.toString());
    }
}
