package cloud.gitwide.ampverse;
import org.json.*;
import java.util.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class PlaylistSyncSmartTest {
 @Test public void privateSourcesWaitForSupportAndDoNotExposeTheirNames()throws Exception{
  JSONObject state=state(),child=smart("hidden","all").put("visibility","private");
  JSONObject parent=smart("shared","hidden").put("visibility","public");
  JSONArray local=new JSONArray().put(child).put(parent);
  PlaylistSyncSmart.Inventory inventory=PlaylistSyncSmart.build(local,Arrays.asList("a","b"),Collections.emptyMap(),(id,rules)->true);
  assertEquals(2,PlaylistSyncAuto.queue(state,local,"owner",inventory).pending);
  assertEquals(0,state.getJSONObject("documents").length());
  state.put("playlist_visibility",true);
  assertEquals(0,PlaylistSyncAuto.queue(state,local,"owner",inventory).pending);
  JSONObject shared=document(state,"smart","Phone shared");
  assertFalse(shared.toString().contains("Phone hidden"));
  assertEquals(new HashSet<>(Arrays.asList(key("a"),key("b"))),members(shared));
  JSONObject entries=state.getJSONObject("documents");
  int helpers=0;
  for(Iterator<String> ids=entries.keys();ids.hasNext();){
   JSONObject desired=entries.getJSONObject(ids.next()).getJSONObject("desired");
   JSONObject marker=PhonePlaylistProjection.marker(desired.getJSONObject("document"));
   if(marker!=null&&marker.getString("kind").equals("source")){
    helpers++;
    assertEquals("private",desired.getString("creation_visibility"));
   }
  }
  assertEquals(2,helpers);
 }
 private static String key(String id)throws Exception{return PlaylistSyncModel.trackKey("AMP Imports/"+id+".wav");}
 private static JSONObject state()throws Exception{
  JSONObject state=PlaylistSyncModel.state("server","library","device"),refs=new JSONObject();
  for(String id:new String[]{"a","b","foreign"}){String key=key(id);state.getJSONObject("catalog").put(key,new JSONObject().put("track_key",key).put("library_id","library").put("relative_path","AMP Imports/"+id+".wav"));if(!id.equals("foreign"))refs.put(id,key);}
  state.put("phone_music_refs",refs);return state;
 }
 private static JSONObject smart(String id,String source)throws Exception{return new JSONObject().put("id",id).put("name","Phone "+id).put("smart",true).put("songs",new JSONArray()).put("sources",new JSONArray().put(source)).put("style","Steady").put("excluded",new JSONArray()).put("preferred",new JSONArray());}
 private static JSONObject document(JSONObject state,String kind,String name)throws Exception{
  Iterator<String> ids=state.getJSONObject("documents").keys();while(ids.hasNext()){JSONObject entry=state.getJSONObject("documents").getJSONObject(ids.next());JSONObject env=entry.optJSONObject("desired");if(env==null)env=entry.optJSONObject("current");if(env!=null&&kind.equals(env.optString("kind"))&&name.equals(env.getJSONObject("document").optString("name")))return env.getJSONObject("document");}throw new AssertionError("Missing "+name);
 }
 private static Set<String> members(JSONObject doc)throws Exception{Set<String> ids=new HashSet<>();JSONArray groups=doc.getJSONArray("playlist_sources");for(int n=0;n<groups.length();n++){JSONArray songs=groups.getJSONObject(n).getJSONArray("songs");for(int j=0;j<songs.length();j++)ids.add(songs.getString(j));}return ids;}
 @Test public void phoneAllNeverWidensToUnrelatedServerSongsAndKeepsRules()throws Exception{
  JSONObject state=state(),list=smart("all","all").put("genres",new JSONArray().put("Rock")).put("excluded",new JSONArray().put("a")).put("preferred",new JSONArray().put("b")).put("recognition_song","b").put("energy",.5).put("energy_progression",new JSONObject().put("target",.75).put("transitions",4).put("hold",true));
  JSONArray local=new JSONArray().put(list);PlaylistSyncSmart.Inventory inventory=PlaylistSyncSmart.build(local,Arrays.asList("a","b"),Collections.emptyMap(),(id,rules)->true);
  PlaylistSyncAuto.Result result=PlaylistSyncAuto.queue(state,local,"owner",inventory);assertEquals(0,result.pending);assertEquals(0,result.smart);
  JSONObject doc=document(state,"smart","Phone all");assertTrue(doc.getBoolean("restrict_allowed"));assertEquals(0,doc.getJSONArray("allowed").length());assertEquals(0,doc.getJSONArray("folders").length());
  assertEquals(new HashSet<>(Arrays.asList(key("a"),key("b"))),members(doc));assertFalse(members(doc).contains(key("foreign")));assertEquals("Rock",doc.getJSONArray("genres").getString(0));assertEquals(key("a"),doc.getJSONArray("excluded").getString(0));assertEquals(key("b"),doc.getJSONArray("preferred").getString(0));assertEquals(key("b"),doc.getString("recognition_song"));assertEquals(5.5,doc.getDouble("target_energy"),.0001);assertEquals(7.75,doc.getJSONObject("energy_progression").getDouble("target"),.0001);
  assertNotNull(document(state,"normal","[Phone source] All phone music"));
  assertEquals(0,PlaylistSyncAuto.queue(state,local,"owner",inventory).queued);
 }
 @Test public void folderBoundaryAndNormalSourcePreserveEligibilityAndRepeatedNormalOrder()throws Exception{
  JSONObject state=state(),normal=new JSONObject().put("id","ordered").put("name","Ordered").put("songs",new JSONArray().put("a").put("b").put("a"));
  JSONObject folder=smart("folder","folder:Music/Rock"),ordered=smart("ordered-smart","ordered");JSONArray local=new JSONArray().put(normal).put(folder).put(ordered);
  Map<String,String> folders=new HashMap<>();folders.put("a","Music/Rock/Live");folders.put("b","Music/Rockabilly");
  PlaylistSyncSmart.Inventory inventory=PlaylistSyncSmart.build(local,Arrays.asList("a","b"),folders,(id,rules)->true);PlaylistSyncAuto.queue(state,local,"owner",inventory);
  assertEquals(Collections.singleton(key("a")),members(document(state,"smart","Phone folder")));assertEquals(new HashSet<>(Arrays.asList(key("a"),key("b"))),members(document(state,"smart","Phone ordered-smart")));
  JSONArray refs=document(state,"normal","Ordered").getJSONArray("tracks");assertEquals(3,refs.length());assertTrue(PlaylistSyncModel.equal(refs.get(0),refs.get(2)));
 }
 @Test public void recursiveSmartSourceUsesChildEligibilityAndRefreshesMembership()throws Exception{
  JSONObject state=state(),child=smart("child","all").put("genres",new JSONArray().put("Rock")),parent=smart("parent","child");JSONArray local=new JSONArray().put(child).put(parent);
  PlaylistSyncSmart.Inventory first=PlaylistSyncSmart.build(local,Arrays.asList("a","b"),Collections.emptyMap(),(id,rules)->!rules.optString("id").equals("child")||id.equals("a"));PlaylistSyncAuto.queue(state,local,"owner",first);
  assertEquals(Collections.singleton(key("a")),members(document(state,"smart","Phone parent")));assertEquals("Rock",document(state,"smart","Phone child").getJSONArray("genres").getString(0));
  PlaylistSyncSmart.Inventory changed=PlaylistSyncSmart.build(local,Arrays.asList("a","b"),Collections.emptyMap(),(id,rules)->true);assertTrue(PlaylistSyncAuto.queue(state,local,"owner",changed).queued>0);
  assertEquals(new HashSet<>(Arrays.asList(key("a"),key("b"))),members(document(state,"smart","Phone parent")));
 }
 @Test public void missingMappingsStayPendingAndCyclesCannotBecomeServerAll()throws Exception{
  JSONObject state=state();state.getJSONObject("phone_music_refs").remove("b");JSONArray local=new JSONArray().put(smart("all","all"));PlaylistSyncSmart.Inventory inventory=PlaylistSyncSmart.build(local,Arrays.asList("a","b"),Collections.emptyMap(),(id,rules)->true);
  PlaylistSyncAuto.Result result=PlaylistSyncAuto.queue(state,local,"owner",inventory);assertEquals(1,result.pending);assertEquals(0,state.getJSONObject("documents").length());
  JSONObject cycleState=state();JSONArray cyclic=new JSONArray().put(smart("one","two")).put(smart("two","one"));inventory=PlaylistSyncSmart.build(cyclic,Arrays.asList("a","b"),Collections.emptyMap(),(id,rules)->true);result=PlaylistSyncAuto.queue(cycleState,cyclic,"owner",inventory);assertEquals(2,result.smart);assertEquals(0,cycleState.getJSONObject("documents").length());
 }
 @Test public void curatedMembershipUsesServerKeysAndIgnoresNewCatalogMatches() throws Exception {
  JSONObject state=state();
  JSONObject list=smart("saved","all").put("curated_tracks",new JSONArray().put("a"));
  JSONArray local=new JSONArray().put(list);
  PlaylistSyncSmart.Inventory inventory=PlaylistSyncSmart.build(local,List.of("a","b"),Map.of(),(id,rules)->true);
  assertEquals(0,PlaylistSyncAuto.queue(state,local,"owner",inventory).pending);
  JSONObject first=document(state,"smart","Phone saved");
  assertEquals(key("a"),first.getJSONArray("curated_tracks").getString(0));
  assertEquals(Set.of(key("a")),members(first));
  assertEquals(1,first.getJSONArray("allowed").length());

  list.put("curated_tracks", new JSONArray().put("a").put("b"));
  inventory=PlaylistSyncSmart.build(local,List.of("a","b"),Map.of(),(id,rules)->true);
  assertTrue(PlaylistSyncAuto.queue(state,local,"owner",inventory).queued>0);
  JSONObject reviewed=document(state,"smart","Phone saved");
  assertEquals(2,reviewed.getJSONArray("curated_tracks").length());
  assertEquals(Set.of(key("a"),key("b")),members(reviewed));
 }
}
