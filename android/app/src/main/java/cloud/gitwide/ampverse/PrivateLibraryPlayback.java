package cloud.gitwide.ampverse;
import android.net.Uri;
import androidx.media3.common.*;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;
/** Private credentials stay in this process, never in MediaItems, URLs, or persisted queues. */
final class PrivateLibraryPlayback {
 static final class Binding {
  final String base,password,server,library;final List<MediaItem> items;final long created=android.os.SystemClock.elapsedRealtime();
  Binding(String base,String password,String server,String library,List<MediaItem> items){this.base=base;this.password=password;this.server=server;this.library=library;this.items=items;}
 }
 private static final Map<String,Binding> bindings=new LinkedHashMap<>();
 private static final Set<String> prepared=new HashSet<>();
 static synchronized Binding binding(MediaItem item){if(item==null||!item.mediaId.startsWith("amp-private:"))return null;return bindings.get(token(item));}
 static JSONObject reference(MediaItem item)throws Exception{
  Binding binding=binding(item);if(binding==null||item.localConfiguration==null)return null;
  boolean owned=false;for(MediaItem known:binding.items)if(known.mediaId.equals(item.mediaId)&&known.localConfiguration!=null&&known.localConfiguration.uri.equals(item.localConfiguration.uri)){owned=true;break;}
  if(!owned)throw new IllegalStateException("This song does not match its streaming session.");
  Uri uri=item.localConfiguration.uri;String path=CastLibraryModel.catalogPath(uri.getQueryParameter("path"));
  if(!binding.library.equals(uri.getQueryParameter("library_id")))throw new IllegalStateException("This song belongs to a different server library.");
  return new JSONObject().put("library_id",binding.library).put("relative_path",path).put("track_key",PlaylistSyncModel.trackKey(path));
 }
 static String token(MediaItem item){return owns(item)?item.mediaId.substring(12).split(":",2)[0]:"";}
 static Set<String> activeTokens()throws Exception{
  java.util.concurrent.Callable<Set<String>> read=()->{Set<String> active=new HashSet<>();Player player=PlaybackService.player();if(player!=null)for(int n=0;n<player.getMediaItemCount();n++)active.add(token(player.getMediaItemAt(n)));DjEngine dj=PlaybackService.existingDj();if(dj!=null)dj.usedPrivateTokens(active);return active;};
  if(android.os.Looper.myLooper()==android.os.Looper.getMainLooper())return read.call();
  FutureTask<Set<String>> task=new FutureTask<>(read);new android.os.Handler(android.os.Looper.getMainLooper()).post(task);try{return task.get(3,TimeUnit.SECONDS);}catch(Exception error){task.cancel(false);throw new java.io.IOException("Playback is busy. Try opening the playlist again.",error);}
 }
 static boolean owns(MediaItem item){return item!=null&&item.mediaId.startsWith("amp-private:");}
 static JSONObject prepareSaved(android.content.Context context,JSONObject args)throws Exception{
  CastClient client=new CastClient(args.getString("base"),args.getString("password"));JSONObject status=client.connect();
  String server=args.getString("server_id"),library=args.getString("library_id"),id=args.getString("playlist_id");
  if(!server.equals(status.optString("server_id"))||!library.equals(status.optString("library_id")))throw new IllegalStateException("Selected server/library changed");
  JSONObject collection=client.get("/api/sync/v1/playlists");
  if(!server.equals(collection.optString("server_id"))||!library.equals(collection.optString("library_id")))throw new IllegalStateException("Selected playlist authority changed");
  JSONObject envelope=null;JSONArray documents=collection.getJSONArray("documents");if(documents.length()>1000)throw new IllegalStateException("Server returned too many playlists");
  for(int n=0;n<documents.length();n++){JSONObject candidate=documents.getJSONObject(n);if(id.equals(candidate.optString("document_id"))){if(envelope!=null)throw new IllegalStateException("Server returned duplicate playlist identities");envelope=candidate;}}
  if(envelope==null||!args.getString("revision").equals(envelope.optString("revision")))throw new IllegalStateException("Playlist changed. Refresh playlists and select it again.");
  boolean detailed=status.optJSONObject("capabilities")!=null&&"playback_v2".equals(status.getJSONObject("capabilities").optString("playlist_preparation"));
  JSONObject data=client.get("/api/player/playlist?library_id="+Uri.encode(library)+"&playlist_id="+Uri.encode(id)+(detailed?"&preparation=playback_v2":""));
  if(detailed&&!"playback_v2".equals(data.optString("preparation_format")))throw new IllegalStateException("Server did not provide the requested DJ preparation");CastLibraryModel.Snapshot snapshot=CastLibraryModel.savedSnapshot(library,envelope,data);
  if(snapshot.paths.length()==0)throw new IllegalStateException("This playlist has no available songs. Its saved references were kept.");
  JSONObject input=new JSONObject(args.toString()).put("tracks",snapshot.paths).put("titles",snapshot.titles).put("preparations",snapshot.preparations),document=envelope.getJSONObject("document"),rules=new JSONObject().put("smart",snapshot.smart).put("name",document.getString("name"));
  for(String key:new String[]{"style","energy","recent_repeat","fallback","filters"})if(document.has(key))rules.put(key,document.get(key));
  JSONArray saved=PhonePlaylists.read(context);for(int n=0;n<saved.length();n++){JSONObject row=saved.getJSONObject(n),known=row.optJSONObject("_sync_envelope");if(known==null||!id.equals(known.optString("document_id")))continue;JSONObject state=PlaylistSync.stateFor(context,row);if(server.equals(state.optString("server_id"))&&library.equals(state.optString("library_id"))){rules.put("id",row.getString("id")).put("_sync_binding",row.getString("_sync_binding")).put("_sync_envelope",known);break;}}
  return prepare(input).put("rules",rules).put("unavailable",snapshot.unavailable);
 }
 static JSONObject prepare(JSONObject args)throws Exception {
  String password=args.getString("password");
  CastClient c=new CastClient(args.getString("base"),password);JSONObject status=c.connect();
  CastLibraryModel.requireAccess(status,password);
  String server=args.getString("server_id"),library=args.getString("library_id");
  if(!server.equals(status.optString("server_id"))||!library.equals(status.optString("library_id")))throw new IllegalStateException("Selected server/library changed");
  JSONObject capabilities=status.optJSONObject("capabilities");if(capabilities==null||!"library_path_v1".equals(capabilities.optString("private_audio")))throw new IllegalStateException("Update the selected server for private library streaming");
  JSONObject playback=null;
  if(capabilities.optInt("loudness_target",0)>=1){JSONObject reply=c.get("/api/library/playback");if(!library.equals(reply.optString("library_id")))throw new IllegalStateException("Playback settings belong to another library");playback=reply.getJSONObject("playback");}
  args.put("playback",new JSONObject().put("version",1).put("target_lufs",PlaybackLoudness.config(playback)));
  JSONArray paths=args.getJSONArray("tracks");CastLibraryModel.play(library,paths,false);
  String token=UUID.randomUUID().toString();List<MediaItem> items=new ArrayList<>();
  for(int i=0;i<paths.length();i++){String path=paths.getString(i);Uri uri=Uri.parse(c.base).buildUpon().path("/api/player/audio").appendQueryParameter("library_id",library).appendQueryParameter("path",path).build();items.add(new MediaItem.Builder().setMediaId("amp-private:"+token+":"+PlaylistSyncModel.trackKey(path)).setUri(uri).setMediaMetadata(metadata(args,path)).build());}
  String first=items.get(0).localConfiguration.uri.toString();
  try(okhttp3.Response check=PrivateLibraryHttp.create(c.base,password,server,library,first).newCall(new okhttp3.Request.Builder().url(first).head().build()).execute()){
   if(check.code()!=200&&check.code()!=206)throw new java.io.IOException("First saved reference is unavailable; phone playback was kept");
  }
  Set<String> active=activeTokens();
  synchronized(PrivateLibraryPlayback.class){while(bindings.size()>=16||items.size()+bindings.values().stream().mapToInt(value->value.items.size()).sum()>40000){String unused=null;for(Map.Entry<String,Binding> entry:bindings.entrySet())if(!active.contains(entry.getKey())&&android.os.SystemClock.elapsedRealtime()-entry.getValue().created>60000){unused=entry.getKey();break;}if(unused==null)throw new java.io.IOException("All playlist sessions are in use. Close an unused preview and try again shortly.");bindings.remove(unused);prepared.remove(unused);}bindings.put(token,new Binding(c.base,password,server,library,items));prepared.add(token);}
  return new JSONObject().put("token",token).put("count",items.size());
 }
 static MediaMetadata metadata(JSONObject args,String path)throws JSONException{
  JSONObject titles=args.optJSONObject("titles"),preparations=args.optJSONObject("preparations");
  MediaMetadata.Builder metadata=new MediaMetadata.Builder().setTitle(titles==null?path.substring(path.lastIndexOf('/')+1):titles.optString(path,path));
  JSONObject prep=preparations==null?null:preparations.optJSONObject(path);android.os.Bundle extras=new android.os.Bundle();extras.putString("amp-private-cue-identity","server:"+args.optString("server_id")+":"+args.optString("library_id")+":"+path);if(prep!=null)extras.putString("amp-preparation",prep.toString());extras.putDouble(PlaybackLoudness.EXTRA,PlaybackLoudness.config(args.optJSONObject("playback")));metadata.setExtras(extras);return metadata.build();
 }
 static synchronized void discard(String token){bindings.remove(token);prepared.remove(token);}
 static synchronized boolean discardPrepared(String token){if(!prepared.remove(token))return false;bindings.remove(token);return true;}
 static synchronized List<MediaItem> take(String token){Binding b=bindings.get(token);if(b==null||!prepared.remove(token)||android.os.SystemClock.elapsedRealtime()-b.created>60000)throw new IllegalStateException("Reopen the selected server song before playing");return b.items;}
}
