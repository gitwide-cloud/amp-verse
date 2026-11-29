package cloud.gitwide.ampverse;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;
public class PhonePlaylistProjectionTest {
 private static JSONObject server(String owner,String kind,String local)throws Exception{
  JSONObject document=new JSONObject().put("name","Canonical server name").put("phone_sync",PhonePlaylistProjection.tag(kind,owner,local));
  return new JSONObject().put("id","server-row").put("name","Canonical server name").put("_sync_binding","binding").put("_sync_pending",false).put("_sync_envelope",new JSONObject().put("document_id","normal_copy").put("kind","normal").put("document",document));
 }
 @Test public void acknowledgedMirrorDisplaysOneCanonicalCardAndKeepsOriginalDraft()throws Exception{
  JSONObject draft=new JSONObject().put("id","phone-list").put("name","Original phone name").put("songs",new JSONArray().put("a").put("a")).put("future",new JSONObject().put("keep",true));JSONArray local=new JSONArray().put(draft);
  JSONArray visible=PhonePlaylistProjection.merge(local,new JSONArray().put(server("owner","playlist","phone-list")).put(server("owner","source","helper")),"owner");
  assertEquals(1,visible.length());JSONObject card=visible.getJSONObject(0);assertEquals("phone-list",card.getString("id"));assertEquals("Canonical server name",card.getString("name"));assertTrue(card.has("_sync_envelope"));assertTrue(card.getBoolean("_phone_sync_copy"));assertTrue(PlaylistSyncModel.equal(draft,card.getJSONObject("_phone_local_draft")));assertEquals("Original phone name",local.getJSONObject(0).getString("name"));
 }
 @Test public void anotherPhonesPlaylistAndUserNamedSourceStayVisible()throws Exception{
  JSONObject local=new JSONObject().put("id","phone-list").put("name","Local");JSONObject other=server("other","playlist","phone-list"),ordinary=new JSONObject().put("id","ordinary").put("name","[Phone source] User mix");
  JSONArray rows=PhonePlaylistProjection.merge(new JSONArray().put(local),new JSONArray().put(other).put(ordinary),"owner");assertEquals(3,rows.length());assertEquals("Local",rows.getJSONObject(0).getString("name"));
  JSONObject invalid=server("owner","source","helper");invalid.getJSONObject("_sync_envelope").getJSONObject("document").getJSONObject("phone_sync").put("version",2);assertEquals(1,PhonePlaylistProjection.merge(new JSONArray(),new JSONArray().put(invalid),"owner").length());
 }
 @Test public void pendingAndConflictFlagsBelongToCanonicalViewWithoutMutatingPhoneData()throws Exception{
  JSONObject local=new JSONObject().put("id","p").put("name","Local"),remote=server("owner","playlist","p").put("_sync_pending",true).put("_sync_blocked",true);
  JSONObject view=PhonePlaylistProjection.merge(new JSONArray().put(local),new JSONArray().put(remote),"owner").getJSONObject(0);assertTrue(view.getBoolean("_sync_pending"));assertTrue(view.getBoolean("_sync_blocked"));assertFalse(local.has("_sync_envelope"));
  JSONObject retained=PhonePlaylistProjection.draft(view.getJSONObject("_phone_local_draft"));assertTrue(PlaylistSyncModel.equal(local,retained));
 }
}
