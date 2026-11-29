package cloud.gitwide.ampverse;
import org.json.*;
import org.junit.Test;
import java.util.*;
import static org.junit.Assert.*;
public class LibraryDiscoveryTest {
 static JSONObject status(String server,String library)throws Exception{return new JSONObject().put("server_id",server).put("library_id",library).put("host_label","OFFICECOMP").put("password_required",false).put("capabilities",new JSONObject().put("player_track_refs","library_path_v1").put("playlist_snapshot","library_path_v1"));}
 private LibraryDiscovery.Host host(String base,String server,String library)throws Exception{return LibraryDiscovery.fromStatus(base,status(server,library));}
 @Test public void libraryCapabilityDoesNotNeedStationRunningOrCastFields()throws Exception{LibraryDiscovery.Host host=host("http://192.168.1.1:8787","s","l");assertEquals("OFFICECOMP",host.name);assertFalse(host.passwordRequired);try{LibraryDiscovery.fromStatus(host.base,new JSONObject().put("server_id","s").put("library_id","l"));fail();}catch(java.io.IOException expected){}}
 @Test public void reconnectFindsSameServerAndLibraryAtNewAddressWithoutChangingAuthority()throws Exception{
  String old="http://192.168.1.1:8787",moved="http://192.168.1.2:8787";List<String> visited=new ArrayList<>();
  LibraryDiscovery.Host found=LibraryDiscovery.reconnect(old,"s","l",base->{visited.add(base);return host(base,base.equals(old)?"other":"s","l");},()->Arrays.asList(new CastDiscovery.Server("Other",old,"other/station"),new CastDiscovery.Server("Moved",moved,"s/new-station")));
  assertEquals(moved,found.base);assertEquals(Arrays.asList(old,moved),visited);
 }
 @Test public void changedLibraryOrUnrelatedServerCannotReplacePairing()throws Exception{
  try{LibraryDiscovery.reconnect("old","s","l",base->host(base,"s","different-library"),()->Arrays.asList(new CastDiscovery.Server("Wrong","new","s/station")));fail("Retargeted pairing");}catch(java.io.IOException expected){assertTrue(expected.getMessage().contains("no other server"));}
 }
 @Test public void initialAutomaticChoiceIsOnlyOneLogicalOpenLibrary()throws Exception{
  LibraryDiscovery.Host one=host("a","s","l"),same=host("b","t","l"),other=host("c","u","other");assertSame(one,LibraryDiscovery.automatic(Arrays.asList(one)));assertSame(one,LibraryDiscovery.automatic(Arrays.asList(same,one)));assertEquals(1,LibraryDiscovery.collections(Arrays.asList(same,one)).size());assertNull(LibraryDiscovery.automatic(Arrays.asList(one,other)));assertNull(LibraryDiscovery.automatic(Collections.emptyList()));
  LibraryDiscovery.Host protectedHost=LibraryDiscovery.fromStatus("d",status("p","l").put("password_required",true));assertNull(LibraryDiscovery.automatic(Arrays.asList(protectedHost)));
 }
}
