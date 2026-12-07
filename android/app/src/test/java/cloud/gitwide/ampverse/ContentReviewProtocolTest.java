package cloud.gitwide.ampverse;
import static org.junit.Assert.*;
import org.json.*;
import org.junit.Test;
import java.util.concurrent.TimeUnit;

public final class ContentReviewProtocolTest {
  private static final String HASH="a".repeat(64);
  private static JSONObject baseline()throws Exception{return new JSONObject().put("source_sha256",HASH).put("cue_in",4).put("bpm",128);}
  private static JSONObject edit()throws Exception{return ContentReviewProtocol.request("library-A","Album/song.mp3",baseline(),"Explicit");}
  private static JSONObject receipt()throws Exception{
    JSONObject revision=new JSONObject().put("revision",3).put("device_id","server-device").put("library_id","library-A")
      .put("fields",new JSONObject().put("content_advisory",3));
    return new JSONObject().put("version",1).put("server_id","server-A").put("library_id","library-A").put("path","Album/song.mp3")
      .put("revision",revision).put("preparation",baseline().put("content_advisory","Explicit").put("cue_in",8).put("_amp_sync",new JSONObject(revision.toString())));
  }
  @Test public void requestContainsOnlyFieldBaselineAndDistinguishesAbsentNullUnknown()throws Exception{
    JSONObject before=baseline();String unchanged=before.toString();JSONObject request=edit();
    assertEquals(4,request.length());assertEquals(0,request.getJSONObject("expected").getJSONObject("extensions").length());assertEquals(unchanged,before.toString());
    for(Object marking:new Object[]{JSONObject.NULL,"Unknown","Clean"}){
      before.put("content_advisory",marking);
      JSONObject previous=ContentReviewProtocol.request("library-A","song.mp3",before,"Explicit").getJSONObject("expected").getJSONObject("extensions");
      assertTrue(previous.has("content_advisory"));assertEquals(marking,previous.get("content_advisory"));assertEquals(1,previous.length());
    }
  }
  @Test public void rejectsUnidentifiedAudioBadPathsLabelsAndUnboundedBodies()throws Exception{
    assertThrows(JSONException.class,()->ContentReviewProtocol.request("library-A","../song.mp3",baseline(),"Clean"));
    assertThrows(JSONException.class,()->ContentReviewProtocol.request("library-A","song.mp3",new JSONObject(),"Clean"));
    assertThrows(JSONException.class,()->ContentReviewProtocol.request("library-A","song.mp3",baseline(),"Maybe"));
    assertThrows(JSONException.class,()->ContentReviewProtocol.request("library-A","song.mp3",baseline().put("content_advisory","x".repeat(9000)),"Clean"));
  }
  @Test public void receiptAdoptsOnlyLabelAndRejectsDifferentAuthorityAudioMarkingOrRevision()throws Exception{
    assertEquals("Explicit",ContentReviewProtocol.receipt(receipt(),"server-A",edit()));
    for(String key:new String[]{"server_id","library_id","path","version"}){
      JSONObject wrong=receipt().put(key,"changed");assertThrows(key,JSONException.class,()->ContentReviewProtocol.receipt(wrong,"server-A",edit()));
    }
    for(String key:new String[]{"source_sha256","content_advisory"}){
      JSONObject wrong=receipt();wrong.getJSONObject("preparation").put(key,"changed");assertThrows(key,JSONException.class,()->ContentReviewProtocol.receipt(wrong,"server-A",edit()));
    }
    JSONObject wrong=receipt();wrong.getJSONObject("revision").put("revision",4);
    assertThrows(JSONException.class,()->ContentReviewProtocol.receipt(wrong,"server-A",edit()));
  }
  @Test public void selectedLibraryReviewUsesOnePostAndIdentityHeadersWithoutPlaybackCommands()throws Exception{
    JSONObject status=new JSONObject(CastLibraryApiTest.status("station-A"));status.getJSONObject("capabilities").put("content_review",1);
    try(CastLibraryApiTest.Fixture fixture=new CastLibraryApiTest.Fixture(status.toString(),receipt().toString())){
      assertEquals("Explicit",ContentReviewProtocol.save(fixture.client(),"server-A","library-A","Album/song.mp3",baseline(),"Explicit"));
      fixture.done.get(5,TimeUnit.SECONDS);assertEquals(2,fixture.requests.size());String sent=fixture.requests.get(1);
      assertTrue(sent.startsWith("POST /api/library/content HTTP/1.1"));assertTrue(sent.contains("x-amp-library: library-a"));assertTrue(sent.contains("x-amp-server: server-a"));
      assertTrue(sent.contains("x-amp-password: private-fixture-code"));assertFalse(sent.contains("cue_in"));assertFalse(sent.contains("bpm"));
    }
  }
  @Test public void unsupportedOrChangedHostNeverReceivesAnEdit()throws Exception{
    for(String server:new String[]{"server-A","other-server"})try(CastLibraryApiTest.Fixture fixture=new CastLibraryApiTest.Fixture(CastLibraryApiTest.status("station-A"))){
      assertThrows(JSONException.class,()->ContentReviewProtocol.save(fixture.client(),server,"library-A","Album/song.mp3",baseline(),"Explicit"));
      fixture.done.get(5,TimeUnit.SECONDS);assertEquals(1,fixture.requests.size());
    }
  }
}
