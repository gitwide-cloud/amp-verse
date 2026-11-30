package cloud.gitwide.ampverse;
import java.io.IOException;
import java.util.*;
import java.util.concurrent.atomic.AtomicInteger;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;
public class SavedServerReconnectTest {
 private static ServerRegistry registry()throws Exception{return new ServerRegistry(new ServerRegistry.Store(){String value="";public String read(){return value;}public void write(String next){value=next;}});}
 private static JSONObject host(String id,String address)throws Exception{return new JSONObject().put("id",id).put("base",address).put("name",id).put("kind","library").put("library_id","same-collection");}
 @Test public void launchChecksUniqueSelectedHostsAndRetainsOfflineHistory()throws Exception{
  ServerRegistry registry=registry();registry.remember(host("office","http://office:8787"));registry.remember(host("sager","http://sager:8790"));registry.select("library","office");registry.select("listen","office");registry.select("remote","sager");AtomicInteger probes=new AtomicInteger();
  SavedServerReconnect.run(registry,false,new SavedServerReconnect.Transport(){public JSONObject probe(JSONObject saved)throws Exception{probes.incrementAndGet();if(saved.getString("id").equals("sager"))throw new IOException("offline");return saved;}public List<JSONObject> discover(){fail("A healthy address does not need discovery");return Collections.emptyList();}});
  assertEquals(2,probes.get());assertEquals(2,registry.snapshot().getJSONArray("servers").length());assertEquals("offline",registry.server("sager").getString("status"));assertEquals("sager",registry.selected("remote").getString("id"));
 }
 @Test public void networkChangeRepairsSameIdentityOnlyEvenWhenAnotherServerSharesTheMusic()throws Exception{
  ServerRegistry registry=registry();registry.remember(host("office","http://192.168.1.10:8787"));registry.rename("office","Office music");registry.select("library","office");AtomicInteger discovery=new AtomicInteger();List<String> probed=new ArrayList<>();
  SavedServerReconnect.run(registry,true,new SavedServerReconnect.Transport(){public JSONObject probe(JSONObject saved)throws Exception{probed.add(saved.getString("base"));if(saved.getString("base").contains(".10:"))throw new IOException("old address");return saved;}public List<JSONObject> discover()throws Exception{discovery.incrementAndGet();return Arrays.asList(host("other","http://192.168.1.20:8790"),host("office","http://192.168.1.30:8787"));}});
  assertEquals(1,discovery.get());assertEquals(Arrays.asList("http://192.168.1.10:8787","http://192.168.1.30:8787"),probed);assertEquals(1,registry.snapshot().getJSONArray("servers").length());assertEquals("Office music",ServerRegistry.label(registry.selected("library")));assertEquals("http://192.168.1.30:8787",registry.selected("library").getString("base"));
 }
 @Test public void replacementAtOldAddressCannotTakeOverSelection()throws Exception{
  ServerRegistry registry=registry();registry.remember(host("office","http://office:8787"));registry.select("listen","office");
  SavedServerReconnect.run(registry,false,new SavedServerReconnect.Transport(){public JSONObject probe(JSONObject saved)throws Exception{return host("replacement",saved.getString("base"));}public List<JSONObject> discover(){fail();return Collections.emptyList();}});
  assertNull(registry.server("replacement"));assertEquals("office",registry.selected("listen").getString("id"));assertEquals("offline",registry.server("office").getString("status"));
 }
 @Test public void lateReplyCannotRestoreAUserRemovedServer()throws Exception{
  ServerRegistry registry=registry();registry.remember(host("office","http://office:8787"));registry.select("remote","office");
  SavedServerReconnect.run(registry,false,new SavedServerReconnect.Transport(){public JSONObject probe(JSONObject saved)throws Exception{registry.remove(saved.getString("id"));return saved;}public List<JSONObject> discover(){fail();return Collections.emptyList();}});
  assertNull(registry.server("office"));assertNull(registry.selected("remote"));
 }
 @Test public void lateReplyCannotUndoAManualAddressEdit()throws Exception{
  ServerRegistry registry=registry();registry.remember(host("office","http://old-office:8787"));registry.select("library","office");
  SavedServerReconnect.run(registry,false,new SavedServerReconnect.Transport(){public JSONObject probe(JSONObject saved)throws Exception{registry.remember(host("office","http://new-office:8787"));return saved;}public List<JSONObject> discover(){fail();return Collections.emptyList();}});
  assertEquals("http://new-office:8787",registry.selected("library").getString("base"));
 }
}
