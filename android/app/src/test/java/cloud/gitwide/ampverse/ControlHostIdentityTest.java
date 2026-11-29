package cloud.gitwide.ampverse;
import org.junit.Test;
import org.json.JSONObject;
import static org.junit.Assert.*;
public class ControlHostIdentityTest {
 @Test public void hostnameRequiresSameValidatedControlSession()throws Exception{
  JSONObject info=new JSONObject().put("session","live-session");assertEquals("OFFICECOMP",ControlDiscovery.verifiedHostName(info,"live-session","OFFICECOMP"));assertEquals("Connected computer",ControlDiscovery.verifiedHostName(info,"old-session","OFFICECOMP"));assertEquals("Connected computer",ControlDiscovery.verifiedHostName(info,null,null));
  info.put("name","Sager");assertEquals("Sager",ControlDiscovery.verifiedHostName(info,"old-session","OFFICECOMP"));
 }
}
