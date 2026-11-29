package cloud.gitwide.ampverse;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.atomic.AtomicReference;
import java.io.*;
import java.util.function.Function;
public class RemoteServerWebTest {
 static final class HttpFixture implements AutoCloseable {
  final ServerSocket server=new ServerSocket(0,4,InetAddress.getByName("127.0.0.1"));final Thread worker;volatile boolean closed;
  HttpFixture(int code,Function<Map<String,String>,String> body,String location)throws Exception{worker=new Thread(()->{while(!closed)try(Socket socket=server.accept()){socket.setSoTimeout(2000);BufferedReader input=new BufferedReader(new InputStreamReader(socket.getInputStream(),StandardCharsets.US_ASCII));Map<String,String> headers=new HashMap<>();String first=input.readLine();headers.put(":method",first.split(" ")[0]);for(String line;(line=input.readLine())!=null&&!line.isEmpty();){int at=line.indexOf(':');headers.put(line.substring(0,at).toLowerCase(Locale.ROOT),line.substring(at+1).trim());}byte[] bytes=body.apply(headers).getBytes(StandardCharsets.UTF_8);OutputStream output=socket.getOutputStream();output.write(("HTTP/1.1 "+code+" Reply\r\nContent-Type: application/json\r\nContent-Length: "+bytes.length+"\r\nConnection: close\r\n"+(location==null?"":"Location: "+location+"\r\n")+"\r\n").getBytes(StandardCharsets.US_ASCII));output.write(bytes);output.flush();}catch(IOException error){if(!closed)throw new RuntimeException(error);}},"remote-web-fixture");worker.setDaemon(true);worker.start();}
  int port(){return server.getLocalPort();}
  public void close()throws Exception{closed=true;server.close();worker.join(2000);}
 }
 private JSONObject status()throws Exception{return new JSONObject().put("server_id","s").put("station_id","t").put("server_role","library_server").put("capabilities",new JSONObject().put("full_web_ui",1).put("status_events",1)).put("control_url","https://untrusted.example/").put("password_required",true);}
 @Test public void roleRequiresVerifiedIdentityAndExactCapability()throws Exception{
  JSONObject s=status();assertTrue(CastDiscovery.fullWebUiStatus(s,"s/t"));assertFalse(CastDiscovery.fullWebUiStatus(s,"other/t"));s.put("server_role","desktop");assertFalse(CastDiscovery.fullWebUiStatus(s,"s/t"));s.put("server_role","library_server");s.put("capabilities",new JSONObject());assertFalse(CastDiscovery.fullWebUiStatus(s,"s/t"));
  JSONObject advert=new JSONObject().put("protocol",1).put("service","amp-cast").put("server_id","s").put("station_id","t").put("port",8787).put("server_role","library_server").put("full_web_ui",1);byte[] bytes=advert.toString().getBytes(StandardCharsets.UTF_8);assertFalse(CastDiscovery.parse(bytes,bytes.length,InetAddress.getByName("192.168.1.20")).fullWebUi);
 }
 @Test public void openRechecksIdentityUsesOnlyDerivedRootAndNeverSendsCredentialsOrCommands()throws Exception{
  AtomicReference<String> response=new AtomicReference<>(status().toString());List<String> methods=Collections.synchronizedList(new ArrayList<>());HttpFixture server=new HttpFixture(200,headers->{methods.add(headers.get(":method"));assertNull(headers.get("x-amp-password"));return response.get();},null);
  try{String origin="http://127.0.0.1:"+server.port();CastDiscovery.Server host=new CastDiscovery.Server("Library",origin,"s/t",Collections.singletonList(origin),"Office",true);assertEquals(origin+"/",CastDiscovery.verifiedWebUiUrl(host));response.set(status().put("server_id","replacement").toString());try{CastDiscovery.verifiedWebUiUrl(host);fail("replaced host accepted");}catch(java.io.IOException expected){}response.set(status().put("capabilities",new JSONObject()).toString());try{CastDiscovery.verifiedWebUiUrl(host);fail("removed capability accepted");}catch(java.io.IOException expected){}assertEquals(Arrays.asList("GET","GET","GET"),methods);}finally{server.close();}
 }
 @Test public void identityProbeNeverFollowsRedirectToAnotherHost()throws Exception{
  HttpFixture server=new HttpFixture(302,headers->"","https://untrusted.example/");try{String origin="http://127.0.0.1:"+server.port();try{CastDiscovery.verifiedWebUiUrl(new CastDiscovery.Server("Library",origin,"s/t"));fail("redirect accepted");}catch(java.io.IOException expected){}}finally{server.close();}
 }
}
