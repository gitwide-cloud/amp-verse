package cloud.gitwide.ampverse;
import java.net.*;
import java.util.*;
import java.nio.charset.StandardCharsets;
import org.json.*;
import org.junit.Test;
import static org.junit.Assert.*;
public class CastDiscoveryIdentityTest {
 private CastDiscovery.Server reply(String host)throws Exception{
  JSONObject json=new JSONObject().put("protocol",1).put("service","amp-cast").put("server_id","s").put("station_id","t").put("name","AMP Radio · R&B").put("port",8787);if(host!=null)json.put("host_label",host);
  byte[] bytes=json.toString().getBytes(StandardCharsets.UTF_8);return CastDiscovery.parse(bytes,bytes.length,InetAddress.getByName("192.168.1.178"));
 }
 @Test public void hostIdentityIsSeparateFromStationAndNeverInferredFromPeer()throws Exception{
  CastDiscovery.Server office=reply("OFFICECOMP");assertEquals("OFFICECOMP",office.hostLabel);assertEquals("AMP Radio · R&B",office.name);assertEquals("s/t",office.id);assertEquals("http://192.168.1.178:8787",office.url);
  assertEquals("Host name unavailable",reply(null).hostLabel);assertEquals("Host name unavailable",reply("192.168.1.178").hostLabel);
 }
 @Test public void addressSelectionAndDiscoveryMergeRetainComputerIdentity()throws Exception{
  CastDiscovery.Server office=reply("OFFICECOMP");assertEquals("OFFICECOMP",office.atUrl("http://192.168.1.200:8787").hostLabel);assertEquals("OFFICECOMP",office.mergedWith(reply(null)).hostLabel);assertEquals("Sager",office.mergedWith(reply("Sager")).hostLabel);
  CastHostSelection state=new CastHostSelection(null);state.merge(Collections.singletonList(office));assertEquals("OFFICECOMP",state.merge(Collections.emptyList()).get(0).hostLabel);
 }
}
