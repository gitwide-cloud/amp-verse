package cloud.gitwide.ampverse;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.atomic.AtomicReference;
import com.sun.net.httpserver.HttpServer;
public class RemoteServerWebTest {
 private JSONObject status()throws Exception{return new JSONObject().put("server_id","s").put("station_id","t").put("server_role","library_server").put("capabilities",new JSONObject().put("full_web_ui",1)).put("control_url","https://untrusted.example/").put("password_required",true);}
 @Test public void roleRequiresVerifiedIdentityAndExactCapability()throws Exception{
  JSONObject s=status();assertTrue(CastDiscovery.fullWebUiStatus(s,"s/t"));assertFalse(CastDiscovery.fullWebUiStatus(s,"other/t"));s.put("server_role","desktop");assertFalse(CastDiscovery.fullWebUiStatus(s,"s/t"));s.put("server_role","library_server");s.put("capabilities",new JSONObject());assertFalse(CastDiscovery.fullWebUiStatus(s,"s/t"));
  JSONObject advert=new JSONObject().put("protocol",1).put("service","amp-cast").put("server_id","s").put("station_id","t").put("port",8787).put("server_role","library_server").put("full_web_ui",1);byte[] bytes=advert.toString().getBytes(StandardCharsets.UTF_8);assertFalse(CastDiscovery.parse(bytes,bytes.length,InetAddress.getByName("192.168.1.20")).fullWebUi);
 }
 @Test public void openRechecksIdentityUsesOnlyDerivedRootAndNeverSendsCredentialsOrCommands()throws Exception{
  AtomicReference<String> response=new AtomicReference<>(status().toString());List<String> methods=new ArrayList<>();HttpServer server=HttpServer.create(new InetSocketAddress("127.0.0.1",0),0);
  server.createContext("/api/status",exchange->{methods.add(exchange.getRequestMethod());assertNull(exchange.getRequestHeaders().getFirst("x-amp-password"));byte[] bytes=response.get().getBytes(StandardCharsets.UTF_8);exchange.sendResponseHeaders(200,bytes.length);exchange.getResponseBody().write(bytes);exchange.close();});server.start();
  try{String origin="http://127.0.0.1:"+server.getAddress().getPort();CastDiscovery.Server host=new CastDiscovery.Server("Library",origin,"s/t",Collections.singletonList(origin),"Office",true);assertEquals(origin+"/",CastDiscovery.verifiedWebUiUrl(host));response.set(status().put("server_id","replacement").toString());try{CastDiscovery.verifiedWebUiUrl(host);fail("replaced host accepted");}catch(java.io.IOException expected){}response.set(status().put("capabilities",new JSONObject()).toString());try{CastDiscovery.verifiedWebUiUrl(host);fail("removed capability accepted");}catch(java.io.IOException expected){}assertEquals(Arrays.asList("GET","GET","GET"),methods);}finally{server.stop(0);}
 }
 @Test public void identityProbeNeverFollowsRedirectToAnotherHost()throws Exception{
  HttpServer server=HttpServer.create(new InetSocketAddress("127.0.0.1",0),0);server.createContext("/api/status",exchange->{exchange.getResponseHeaders().set("Location","https://untrusted.example/");exchange.sendResponseHeaders(302,-1);exchange.close();});server.start();try{String origin="http://127.0.0.1:"+server.getAddress().getPort();try{CastDiscovery.verifiedWebUiUrl(new CastDiscovery.Server("Library",origin,"s/t"));fail("redirect accepted");}catch(java.io.IOException expected){}}finally{server.stop(0);}
 }
}
