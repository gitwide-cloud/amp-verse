package cloud.gitwide.ampverse;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;
public class CastIdentityTest {
 private JSONObject snapshot(String state,boolean confirmed,boolean controller)throws Exception {
  return new JSONObject().put("running",true).put("server_id","host").put("station_id","station").put("casting",new JSONObject().put("version",1).put("owner_server_id","host").put("owner_station_id","station").put("host_label","Living room computer").put("source_label","Player").put("control_target","player").put("outputs",new JSONArray().put(new JSONObject().put("protocol","google_cast").put("receiver_name","Kitchen speaker").put("state",state).put("confirmed_active",confirmed).put("controller_active",controller))));
 }
 @Test public void activeRequiresAllConfirmationAndFreshPlaying()throws Exception {
  CastIdentity active=CastIdentity.read(snapshot("playing",true,true));assertEquals("Google CASTING",active.badge);assertTrue(active.player);assertTrue(active.receivers.contains("Living room computer · Player → Kitchen speaker · Casting"));
  for(String state:new String[]{"connecting","stale","paused","error","discovered"})assertEquals("",CastIdentity.read(snapshot(state,true,true)).badge);
  assertEquals("",CastIdentity.read(snapshot("playing",false,true)).badge);assertEquals("",CastIdentity.read(snapshot("playing",true,false)).badge);
 }
 @Test public void ignoresAnotherOwnerAndOldServers()throws Exception {
  JSONObject value=snapshot("playing",true,true);value.getJSONObject("casting").put("owner_station_id","other");assertNull(CastIdentity.read(value));assertNull(CastIdentity.read(new JSONObject()));
 }
 @Test public void discoveryRequiresBothIdsAndExpiresAtFifteenSeconds()throws Exception {
  JSONObject value=snapshot("playing",true,true);assertNotNull(CastIdentity.discovered(value,"host/station",100,15099));assertNull(CastIdentity.discovered(value,"host/station",100,15100));assertNull(CastIdentity.discovered(value,"other/station",100,101));assertNull(CastIdentity.discovered(value,"host/other",100,101));assertNull(CastIdentity.discovered(value,"host/station",100,99));
  value.getJSONObject("casting").put("owner_server_id","other");assertNull(CastIdentity.discovered(value,"host/station",100,101));
 }
 @Test public void officeSmartRadioUsesBoundStationControlsAndTurnsGreenWhenConfirmed()throws Exception {
  JSONObject value=new JSONObject("{\"running\":true,\"server_id\":\"s\",\"station_id\":\"t\",\"casting\":{\"version\":1,\"host_label\":\"OFFICECOMP\",\"source_kind\":\"smart_radio\",\"source_label\":\"R&B\",\"control_target\":\"station\",\"owner_server_id\":\"s\",\"owner_station_id\":\"t\",\"outputs\":[{\"protocol\":\"google_cast\",\"receiver_name\":\"Bigo speaker\",\"state\":\"playing\",\"confirmed_active\":true,\"controller_active\":true}]}}");
  CastIdentity identity=CastIdentity.read(value);assertFalse(identity.player);assertEquals("Google CASTING",identity.badge);assertTrue(identity.receivers.contains("OFFICECOMP · R&B → Bigo speaker"));
  JSONObject output=value.getJSONObject("casting").getJSONArray("outputs").getJSONObject(0);output.put("confirmed_active",false);assertEquals("",CastIdentity.read(value).badge);output.put("confirmed_active",true);assertEquals("Google CASTING",CastIdentity.read(value).badge);
 }
 @Test public void stoppedSourceCannotShowCastingEvenWhileReceiverBufferPlays()throws Exception {
  JSONObject value=snapshot("playing",true,true).put("running",false);CastIdentity identity=CastIdentity.read(value);assertEquals("",identity.badge);assertFalse(identity.receivers.endsWith(" · Casting"));assertTrue(identity.receivers.contains("Kitchen speaker"));assertTrue(identity.player);
 }
 @Test public void sourceControlsSelectServerControlWithoutCredentialsOrPlaybackCommand(){
  assertEquals("http://selected-host:8787/?control=source#player",CastIdentity.playerControls("http://selected-host:8787"));
 }
 @Test public void labelsDoNotExposeUrlsOrAddresses()throws Exception {
  assertEquals("Receiver",CastIdentity.label("192.168.1.2","Receiver"));assertEquals("Receiver",CastIdentity.label("http://host/?password=secret","Receiver"));assertEquals("Receiver",CastIdentity.label("user@host","Receiver"));
 }
 @Test public void dlnaNeedsSameActiveEvidenceAndUnknownProtocolsAreIgnored()throws Exception {
  JSONObject value=snapshot("playing",true,true);JSONObject output=value.getJSONObject("casting").getJSONArray("outputs").getJSONObject(0);output.put("protocol","dlna");assertEquals("DLNA CASTING",CastIdentity.read(value).badge);output.put("protocol","discovery");assertEquals("",CastIdentity.read(value).badge);assertEquals("",CastIdentity.read(value).receivers);
 }
}
