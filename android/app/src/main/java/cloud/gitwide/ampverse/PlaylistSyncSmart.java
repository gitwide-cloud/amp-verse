package cloud.gitwide.ampverse;

import org.json.*;
import java.util.*;
import java.util.function.BiPredicate;

/** Phone source memberships are explicit snapshots, never a server-wide fallback. */
final class PlaylistSyncSmart {
 static final class Group {
  final String descriptor,name;final List<String> phones;
  Group(String d,String n,Collection<String> p){descriptor=d;name=n;phones=new ArrayList<>(new LinkedHashSet<>(p));}
 }
 static final class Inventory {
  final Map<String,List<Group>> groups=new LinkedHashMap<>();final Set<String> review=new HashSet<>();

 }
 static Inventory build(JSONArray local,List<String> all,Map<String,String> folders,BiPredicate<String,JSONObject> matches)throws JSONException{
  if(local.length()>1000||all.size()>20000)throw new JSONException("Phone source membership limit reached");
  Map<String,JSONObject> lists=new LinkedHashMap<>();for(int n=0;n<local.length();n++){JSONObject list=local.getJSONObject(n);lists.put(list.getString("id"),list);}
  Inventory inventory=new Inventory();Resolver resolver=new Resolver(lists,new LinkedHashSet<>(all),folders,matches);
  for(JSONObject list:lists.values())if(list.optBoolean("smart"))try{inventory.groups.put(list.getString("id"),resolver.groups(list,new LinkedHashSet<>()));}catch(Exception unsupported){inventory.review.add(list.getString("id"));}
  return inventory;
 }
 private static final class Resolver {
  final Map<String,JSONObject> lists;final Set<String> all;final Map<String,String> folders;final BiPredicate<String,JSONObject> matches;final Map<String,List<String>> resolved=new HashMap<>();
  Resolver(Map<String,JSONObject> l,Set<String>a,Map<String,String>f,BiPredicate<String,JSONObject>m){lists=l;all=a;folders=f;matches=m;}
  List<String> selected(JSONArray values){List<String> out=new ArrayList<>();if(values!=null)for(int n=0;n<values.length();n++)if(all.contains(values.optString(n)))out.add(values.optString(n));return out;}
  String sourceLabel(JSONObject list,String fallback){
   return "public".equals(list.optString("visibility","public"))?list.optString("name",fallback):fallback;
  }
  List<String> members(String id,Set<String> visiting)throws JSONException{
   if(visiting.contains(id))throw new JSONException("Phone playlist source cycle");
   if(resolved.containsKey(id))return resolved.get(id);JSONObject list=lists.get(id);if(list==null)throw new JSONException("Phone source playlist is unavailable");
   if(!list.optBoolean("smart"))return selected(list.optJSONArray("songs"));
   if (list.has("curated_tracks")) return selected(list.optJSONArray("curated_tracks"));
   LinkedHashSet<String> values=new LinkedHashSet<>();for(Group group:groups(list,visiting))values.addAll(group.phones);
   values.removeIf(phone->!matches.test(phone,list));List<String> result=new ArrayList<>(values);resolved.put(id,result);return result;
  }
  List<Group> groups(JSONObject list,Set<String> ancestors)throws JSONException{
   String id=list.getString("id");if(ancestors.contains(id))throw new JSONException("Phone playlist source cycle");Set<String> visiting=new LinkedHashSet<>(ancestors);visiting.add(id);
   if (list.has("curated_tracks"))
    return List.of(new Group("curated:" + id, sourceLabel(list, "Phone playlist"), selected(list.optJSONArray("curated_tracks"))));
   JSONArray sources=list.optJSONArray("sources");if(sources==null){sources=new JSONArray();if(!list.optString("source").isEmpty())sources.put(list.optString("source"));}
   if(sources.length()>128)throw new JSONException("Too many phone playlist sources");
   LinkedHashMap<String,Group> result=new LinkedHashMap<>();
   for(int n=0;n<sources.length();n++){
    String source=sources.getString(n);Group group;
    if(source.equals("all"))group=new Group("all","All phone music",all);
    else if(source.equals("selection"))group=new Group("selection:"+id,sourceLabel(list,"Phone playlist")+" selection",selected(list.optJSONArray("songs")));
    else if(source.startsWith("folder:")){
     String folder=source.substring(7).replace('\\','/');List<String> selected=new ArrayList<>();for(String phone:all){String path=folders.getOrDefault(phone,"");if(path.equals(folder)||path.startsWith(folder.endsWith("/")?folder:folder+"/"))selected.add(phone);}
     String label=folder.substring(folder.lastIndexOf('/')+1);group=new Group("folder:"+folder,label.isEmpty()?"Phone folder":label,selected);
    }else{JSONObject child=lists.get(source);if(child==null)throw new JSONException("Phone source playlist is unavailable");group=new Group((child.optBoolean("smart")?"smart-playlist:":"normal-playlist:")+source,sourceLabel(child,"Phone playlist"),members(source,visiting));}
    result.put(group.descriptor,group);
   }
   return new ArrayList<>(result.values());
  }
 }
 private static String name(String raw){String value="[Phone source] "+raw;while(value.getBytes(java.nio.charset.StandardCharsets.UTF_8).length>190)value=value.substring(0,value.offsetByCodePoints(value.length(),-1));return value;}
 private static JSONObject reference(JSONObject state,String key)throws JSONException{
  JSONObject known=state.getJSONObject("catalog").getJSONObject(key);if(!state.getString("library_id").equals(known.optString("library_id"))||!key.equals(PlaylistSyncModel.trackKey(known.getString("relative_path"))))throw new JSONException("Phone source content identity changed");
  return new JSONObject().put("library_id",state.getString("library_id")).put("track_key",key).put("relative_path",known.getString("relative_path"));
 }
 static PlaylistSyncAuto.Result queue(JSONObject state,JSONArray local,String owner,Inventory inventory)throws JSONException{
  JSONObject music=state.optJSONObject("phone_music_refs");if(music==null)music=new JSONObject();int queued=0,pending=0,review=0;Set<String> helpers=new HashSet<>();
  JSONObject histories=state.optJSONObject("phone_smart_sources");if(histories==null){histories=new JSONObject();state.put("phone_smart_sources",histories);}
  for(int n=0;n<local.length();n++){
   JSONObject list=local.getJSONObject(n);if(!list.optBoolean("smart")||list.optBoolean("_initial_curation"))continue;String id=list.getString("id");
   if(list.has("visibility")&&!state.optBoolean("playlist_visibility")){pending++;continue;}
   if(inventory.review.contains(id)||!inventory.groups.containsKey(id)){review++;continue;}
   if(queued>=16){pending++;continue;}List<Group> groups=inventory.groups.get(id);JSONObject selected=new JSONObject();boolean complete=true;
   LinkedHashSet<String> needed=new LinkedHashSet<>();for(Group group:groups)needed.addAll(group.phones);
   JSONArray additional=PlaylistSyncDraft.required(list,true);for(int i=0;i<additional.length();i++)needed.add(additional.getString(i));
   for(String phone:needed){String track=music.optString(phone);if(track.isEmpty()||!state.getJSONObject("catalog").has(track)){complete=false;break;}selected.put(phone,track);}
   if(!complete){pending++;continue;}
   try{
    JSONArray wireSources=new JSONArray(),history=new JSONArray();
    for(Group group:groups){
     LinkedHashSet<String> unique=new LinkedHashSet<>();for(String phone:group.phones)unique.add(selected.getString(phone));JSONArray keys=new JSONArray(),refs=new JSONArray();for(String key:unique){keys.put(key);refs.put(reference(state,key));}
     boolean normalSource=group.descriptor.startsWith("normal-playlist:");
     String helperId=PlaylistSyncAuto.id(state,owner,normalSource?group.descriptor.substring("normal-playlist:".length()):"@phone-source:"+group.descriptor);
     JSONObject helper=new JSONObject().put("document_id","normal_"+helperId).put("kind","normal").put("document_version",1).put("new_document",true).put("revision",JSONObject.NULL).put("document",new JSONObject().put("version",1).put("name",name(group.name)).put("companion_available",false).put("tracks",refs));
     if(state.optBoolean("playlist_visibility"))helper.put("creation_visibility","private");
     helper.getJSONObject("document").put("phone_sync",PhonePlaylistProjection.tag("source",owner,helperId));
     JSONObject sourceHistory=new JSONObject().put("source",group.descriptor).put("phone_songs",new JSONArray(group.phones)).put("server_document_id",helper.getString("document_id"));
     if(!normalSource&&helpers.add(group.descriptor)){int result=PlaylistSyncAuto.copy(state,"@source/"+group.descriptor,helper,helper.getJSONObject("document"),sourceHistory);if(result<0){complete=false;break;}queued+=result;}
     wireSources.put(new JSONObject().put("name",name(group.name)).put("songs",keys));history.put(sourceHistory);
    }
    if(!complete){pending++;continue;}
    JSONObject draft=PlaylistSyncModel.copy(list).put("songs",new JSONArray());
    JSONObject envelope=PlaylistSyncDraft.prepare(draft,state,selected,false,PlaylistSyncAuto.id(state,owner,id));
    JSONObject document=envelope.getJSONObject("document");document.put("phone_sync",PhonePlaylistProjection.tag("playlist",owner,id));document.put("restrict_allowed",true).put("folders",new JSONArray()).put("restrict_folders",false).put("playlist_sources",wireSources);
    int result=PlaylistSyncAuto.copy(state,"@smart/"+id,envelope,document,list);if(result<0){review++;continue;}queued+=result;histories.put(id,new JSONObject().put("local_rules",PlaylistSyncModel.copy(list)).put("membership",history));
   }catch(JSONException unsupported){review++;}
  }
  return new PlaylistSyncAuto.Result(queued,pending,review);
 }
}
