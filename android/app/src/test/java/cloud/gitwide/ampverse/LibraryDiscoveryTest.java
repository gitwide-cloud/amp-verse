package cloud.gitwide.ampverse;
import org.json.*;
import org.junit.Test;
import java.util.*;
import static org.junit.Assert.*;
public class LibraryDiscoveryTest {
 static JSONObject status(String server,String library)throws Exception{return new JSONObject().put("server_id",server).put("library_id",library).put("host_label","OFFICECOMP").put("password_required",false).put("capabilities",new JSONObject().put("player_track_refs","library_path_v1").put("playlist_snapshot","library_path_v1"));}
 private LibraryDiscovery.Host host(String base,String server,String library)throws Exception{return LibraryDiscovery.fromStatus(base,status(server,library));}
 @Test public void libraryCapabilityDoesNotNeedStationRunningOrCastFields()throws Exception{LibraryDiscovery.Host host=host("http://192.168.1.1:8787","s","l");assertEquals("OFFICECOMP",host.name);assertFalse(host.passwordRequired);try{LibraryDiscovery.fromStatus(host.base,new JSONObject().put("server_id","s").put("library_id","l"));fail();}catch(java.io.IOException expected){}}
 @Test public void pairedProbeNeverDiscoversOrSubstitutesAnotherAuthority()throws Exception{
  List<String> visited=new ArrayList<>();String selected="http://192.168.1.1:8787";
  LibraryDiscovery.Host found=LibraryDiscovery.paired(selected,"s","l",base->{visited.add(base);return host(base,"s","l");});assertEquals(selected,found.base);assertEquals(Arrays.asList(selected),visited);
  try{LibraryDiscovery.paired(selected,"s","l",base->{visited.add(base);return host(base,"other","l");});fail("Retargeted pairing");}catch(java.io.IOException expected){assertTrue(expected.getMessage().contains("no other server"));}assertEquals(Arrays.asList(selected,selected),visited);
 }
 @Test public void initialAutomaticChoiceIsOnlyOneLogicalOpenLibrary()throws Exception{
  LibraryDiscovery.Host one=host("a","s","l"),same=host("b","t","l"),other=host("c","u","other");assertSame(one,LibraryDiscovery.automatic(Arrays.asList(one)));assertSame(one,LibraryDiscovery.automatic(Arrays.asList(same,one)));assertEquals(1,LibraryDiscovery.collections(Arrays.asList(same,one)).size());assertNull(LibraryDiscovery.automatic(Arrays.asList(one,other)));assertNull(LibraryDiscovery.automatic(Collections.emptyList()));
  LibraryDiscovery.Host protectedHost=LibraryDiscovery.fromStatus("d",status("p","l").put("password_required",true));assertNull(LibraryDiscovery.automatic(Arrays.asList(protectedHost)));
 }
}
