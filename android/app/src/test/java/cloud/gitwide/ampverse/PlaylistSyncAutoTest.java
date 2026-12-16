package cloud.gitwide.ampverse;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;
public class PlaylistSyncAutoTest {
 private static JSONObject state(String server)throws Exception{
  JSONObject s=PlaylistSyncModel.state(server,"shared-library","device");
  JSONObject refs=new JSONObject();
  for(String id:new String[]{"a","b"}){String path="AMP Imports/"+id+".wav",key=PlaylistSyncModel.trackKey(path);s.getJSONObject("catalog").put(key,new JSONObject().put("library_id","shared-library").put("relative_path",path).put("track_key",key));refs.put(id,key);}
  return s.put("phone_music_refs",refs);
 }
 private static JSONObject local()throws Exception{return new JSONObject().put("id","phone-list").put("name","Phone mix").put("smart",false).put("songs",new JSONArray().put("a").put("b").put("a"));}
 private static JSONObject desired(JSONObject s)throws Exception{String id=s.getJSONObject("documents").keys().next();return s.getJSONObject("documents").getJSONObject(id).getJSONObject("desired");}
 @Test public void normalCopyIsDeterministicPreservesRepeatsAndNeverChangesPhoneDraft()throws Exception{
  JSONObject phone=local(),before=new JSONObject(phone.toString()),first=state("one");PlaylistSyncAuto.Result result=PlaylistSyncAuto.queue(first,new JSONArray().put(phone),"phone-owner");
  assertEquals(1,result.queued);assertEquals(0,result.pending);JSONObject document=desired(first);JSONArray refs=document.getJSONObject("document").getJSONArray("tracks");assertEquals(3,refs.length());assertTrue(PlaylistSyncModel.equal(refs.get(0),refs.get(2)));assertTrue(PlaylistSyncModel.equal(before,phone));
  assertEquals(0,PlaylistSyncAuto.queue(first,new JSONArray().put(phone),"phone-owner").queued);
  JSONObject second=state("two");PlaylistSyncAuto.queue(second,new JSONArray().put(phone),"phone-owner");assertEquals(document.getString("document_id"),desired(second).getString("document_id"));
 }
 @Test public void incompleteReferencesStayPendingAndSmartRulesRequireReview()throws Exception{
  JSONObject s=state("one");s.getJSONObject("phone_music_refs").remove("b");JSONObject smart=local().put("id","smart-phone").put("smart",true);
  PlaylistSyncAuto.Result result=PlaylistSyncAuto.queue(s,new JSONArray().put(local()).put(smart),"owner");
  assertEquals(0,result.queued);assertEquals(1,result.pending);assertEquals(1,result.smart);assertEquals(0,s.getJSONObject("documents").length());
 }
 @Test public void privateBackupWaitsForServerSupportAndKeepsItsOriginalIdentity()throws Exception{
  JSONObject s=state("one");JSONObject phone=local().put("visibility","private");
  String id="normal_"+PlaylistSyncAuto.id(s,"owner",phone.getString("id"));
  assertEquals(1,PlaylistSyncAuto.queue(s,new JSONArray().put(phone),"owner").queued);
  assertNull(PlaylistSyncModel.next(s));
  s.put("playlist_visibility",true);
  JSONObject create=PlaylistSyncModel.next(s);
  assertEquals(id,create.getString("document_id"));
  assertEquals("private",create.getString("creation_visibility"));
  assertFalse(create.getJSONObject("document").has("visibility"));
  s.put("playlist_visibility",false);
  assertNull(PlaylistSyncModel.next(s));
  s.put("playlist_visibility",true);
  assertTrue(PlaylistSyncModel.equal(create,PlaylistSyncModel.next(s)));
 }
 @Test public void identicalSharedServerCopyIsAdoptedAndRemoteChangesKeepOldRevisionForConflict()throws Exception{
  JSONObject first=state("one");JSONObject phone=local();PlaylistSyncAuto.queue(first,new JSONArray().put(phone),"owner");JSONObject canonical=PlaylistSyncModel.copy(desired(first));canonical.remove("new_document");canonical.put("revision",new JSONObject().put("library_id","shared-library").put("revision",1));
  JSONObject second=state("two");String id=canonical.getString("document_id");second.getJSONObject("documents").put(id,new JSONObject().put("current",canonical).put("baseline",canonical));
  assertEquals(0,PlaylistSyncAuto.queue(second,new JSONArray().put(phone),"owner").queued);
  JSONObject remote=PlaylistSyncModel.copy(canonical);remote.put("revision",new JSONObject().put("library_id","shared-library").put("revision",2)).getJSONObject("document").put("name","Remote edit");
  second.getJSONObject("documents").getJSONObject(id).put("current",remote).put("baseline",remote);
  phone.put("name","New phone edit");assertEquals(1,PlaylistSyncAuto.queue(second,new JSONArray().put(phone),"owner").queued);
  assertEquals(1,desired(second).getJSONObject("revision").getInt("revision"));assertEquals("Remote edit",second.getJSONObject("documents").getJSONObject(id).getJSONObject("current").getJSONObject("document").getString("name"));
 }
}
