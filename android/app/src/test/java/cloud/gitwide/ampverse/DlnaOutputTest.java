package cloud.gitwide.ampverse;
import org.junit.Test;
import static org.junit.Assert.*;
import java.net.URL;
public class DlnaOutputTest {
    private static final String XML="<root xmlns=\"urn:schemas-upnp-org:device-1-0\"><device><friendlyName>Living room TV</friendlyName><serviceList><service><serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType><controlURL>/media/control</controlURL></service></serviceList></device></root>";
    @Test public void descriptionKeepsReceiverNameAndTransportAddress()throws Exception{DlnaOutput.Receiver receiver=DlnaOutput.description(new URL("http://192.168.1.22:1400/device.xml"),XML);assertEquals("Living room TV",receiver.name);assertEquals("http://192.168.1.22:1400/media/control",receiver.control.toString());}
    @Test public void descriptionCannotRedirectControlToAnotherMachine()throws Exception{try{DlnaOutput.description(new URL("http://192.168.1.22/device.xml"),XML.replace("/media/control","http://192.168.1.23/control"));fail("Changed receiver must be rejected");}catch(java.io.IOException expected){}}
    @Test public void externalEntitiesAreNeverResolved()throws Exception{try{DlnaOutput.description(new URL("http://192.168.1.22/device.xml"),"<!DOCTYPE root [<!ENTITY steal SYSTEM 'file:///private'>]>"+XML);fail("DTD must be rejected before parsing");}catch(java.io.IOException expected){}}
    @Test public void receiverFailureDoesNotStopTheOtherSpeakerFromStarting()throws Exception{
        String service="urn:schemas-upnp-org:service:AVTransport:1";
        DlnaOutput.Receiver offline=new DlnaOutput.Receiver("Kitchen",service,new URL("http://192.168.1.22/control"));
        DlnaOutput.Receiver online=new DlnaOutput.Receiver("Living room",service,new URL("http://192.168.1.23/control"));
        String stream="http://192.168.1.10/live/example.mp3";
        java.util.Map<DlnaOutput.Receiver,String> targets=new java.util.LinkedHashMap<>();
        targets.put(offline,stream);
        targets.put(online,stream+"-other");
        java.util.List<DlnaOutput.Result> result=DlnaOutput.playGroup(targets,
                (receiver,url)->{
                    assertEquals(targets.get(receiver),url);
                    if(receiver==offline)throw new java.io.IOException("Receiver is offline");
                });
        assertEquals(2,result.size());
        assertSame(offline,result.get(0).receiver());
        assertEquals("Receiver is offline",result.get(0).error());
        assertSame(online,result.get(1).receiver());
        assertNull(result.get(1).error());
    }
}
