package cloud.gitwide.ampverse;
import org.junit.Test;
import static org.junit.Assert.*;
import org.json.*;
import java.io.IOException;
import java.util.concurrent.atomic.AtomicInteger;
public class ServerRegistryTest {
 private static final class Memory implements ServerRegistry.Store{String json="";boolean fail;public String read(){return json;}public void write(String value)throws Exception{if(fail)throw new IOException("fixture write failed");json=value;}}
 private static JSONObject host(String id,String base)throws Exception{return new JSONObject().put("id",id).put("base",base).put("name",id).put("library_id","shared-music").put("kind","library_server").put("capabilities",new JSONObject().put("private_audio","library_path_v1"));}
 @Test public void restartKeepsEveryServerAndIndependentRoleSelectionsButNotStaleOnlineState()throws Exception{
  Memory store=new Memory();ServerRegistry first=new ServerRegistry(store);first.remember(host("OFFICECOMP","http://officecomp:8787"));first.remember(host("Sager","http://sager:8790"));first.select("listen","OFFICECOMP");first.select("library","OFFICECOMP");first.select("remote","Sager");
  ServerRegistry restarted=new ServerRegistry(store);assertEquals(2,restarted.snapshot().getJSONArray("servers").length());assertEquals("OFFICECOMP",restarted.selected("listen").getString("id"));assertEquals("OFFICECOMP",restarted.selected("library").getString("id"));assertEquals("Sager",restarted.selected("remote").getString("id"));assertEquals("offline",restarted.server("OFFICECOMP").getString("status"));
 }
 @Test public void sameIdentityUpdatesItsAddressWithoutDuplicateOrLostAliasAndOfflineServersRemainVisible()throws Exception{
  ServerRegistry registry=new ServerRegistry(new Memory());registry.remember(host("office-id","http://192.168.1.10:8787"));registry.rename("office-id","Office music");registry.select("library","office-id");registry.state("office-id","offline");assertEquals(1,registry.snapshot().getJSONArray("servers").length());registry.remember(host("office-id","http://192.168.1.20:8787"));assertEquals(1,registry.snapshot().getJSONArray("servers").length());assertEquals("Office music",ServerRegistry.label(registry.selected("library")));assertEquals("http://192.168.1.20:8787",registry.selected("library").getString("base"));
 }
 @Test public void allObserversSeeSharedStateAndRemovalOnlyClearsThatServersSelections()throws Exception{
  ServerRegistry registry=new ServerRegistry(new Memory());AtomicInteger library=new AtomicInteger(),remote=new AtomicInteger();registry.listen(library::incrementAndGet);registry.listen(remote::incrementAndGet);registry.remember(host("office","http://office:8787"));registry.remember(host("sager","http://sager:8790"));registry.select("library","office");registry.select("remote","sager");int before=library.get();registry.state("office","offline");assertEquals(before+1,library.get());assertEquals(library.get(),remote.get());registry.remove("office");assertNull(registry.selected("library"));assertEquals("sager",registry.selected("remote").getString("id"));assertEquals(1,registry.snapshot().getJSONArray("servers").length());
 }
 @Test public void registryNeverStoresCredentialsAndFailedStorageKeepsThePreviousIdentity()throws Exception{
  Memory store=new Memory();ServerRegistry registry=new ServerRegistry(store);JSONObject observed=host("office","http://office:8787").put("password","must-not-be-saved");observed.getJSONObject("capabilities").put("api_token","also-not-saved");registry.remember(observed);assertFalse(store.json.contains("must-not-be-saved"));assertFalse(store.json.contains("also-not-saved"));store.fail=true;try{registry.remember(host("office","http://new-office:8787"));fail();}catch(IOException expected){}assertEquals("http://office:8787",registry.server("office").getString("base"));
 }
 @Test public void castingProofIsSharedButNeverPersistedOrShownAfterDisconnect()throws Exception{
  Memory store=new Memory();ServerRegistry registry=new ServerRegistry(store);registry.remember(host("office","http://office:8787").put("station_id","radio"));
  JSONObject casting=new JSONObject().put("version",1).put("owner_server_id","office").put("owner_station_id","radio").put("host_label","Office").put("source_label","DJ").put("password","never-copy").put("outputs",new JSONArray().put(new JSONObject().put("protocol","google_cast").put("receiver_name","Test speaker").put("state","playing").put("confirmed_active",true).put("controller_active",true)));
  registry.observe("office",new JSONObject().put("server_id","office").put("station_id","radio").put("running",true).put("casting",casting));
  JSONObject shared=registry.server("office").getJSONObject("observation");assertEquals("Google CASTING",CastIdentity.read(shared).badge);assertFalse(shared.toString().contains("never-copy"));assertFalse(store.json.contains("Test speaker"));
  registry.state("office","offline");assertFalse(registry.server("office").has("observation"));assertFalse(new ServerRegistry(store).server("office").has("observation"));
 }
}
